//! Applying edits to a buffer: recording a revision for each, grouping
//! them into one undo step, and walking the transactions undo and redo replay.

use super::*;

impl Buffer {
    /// Record a revision, remapping `saved_revision` if `undo-levels`
    /// trimming just promoted it into the new root, and invalidating
    /// `saved_revision` if trimming instead overwrote the root's state out
    /// from under it.
    ///
    /// A revision ID that gets merely evicted (not promoted) needs no
    /// handling: `RevisionId`s are never reused, so `is_dirty()`'s equality
    /// check against a stale `saved_revision` correctly stays `true`
    /// forever. Promotion is the one case that needs explicit handling,
    /// since the promoted node's state is still reachable: it's now what
    /// the root represents. But promotion also *overwrites* the root's
    /// previous state, so a `saved_revision` that pointed at `History::ROOT`
    /// (the buffer was opened, never saved since) no longer names the saved
    /// state at all. It must become `None`, not silently keep pointing at
    /// ROOT's new (different) content.
    pub(super) fn record_revision(
        &mut self,
        owner: Option<PaneId>,
        forward: ChangeSet,
        pre_text: &BufferText,
        pre_sels: SelectionSet,
        post_sels: SelectionSet,
    ) {
        if let Some(promoted) = self.history.record(
            owner,
            forward,
            pre_text,
            pre_sels,
            post_sels,
            self.clock.wall_now(),
        ) {
            if self.saved_revision == Some(promoted) {
                self.saved_revision = Some(History::ROOT);
            } else if self.saved_revision == Some(History::ROOT) {
                self.saved_revision = None;
            }
        }
    }

    /// `cmd`'s edit of `state`, which must be an edit of this buffer's text.
    ///
    /// # Panics
    /// Panics if `cmd` returns an edit of another text: its changeset and
    /// selections would be installed against the wrong one.
    fn run_edit(&self, state: EditState, cmd: impl FnOnce(EditState) -> Edited) -> Edited {
        let edited = cmd(state);
        assert_eq!(
            edited.base(),
            self.text.version(),
            "an edit of another text was applied to this buffer"
        );
        edited
    }

    /// Apply an edit and record it in the undo history.
    ///
    /// Takes `sels` (the acting pane's current selections) by value and returns
    /// the post-edit selections; `install` carries every stored position, the
    /// syntax tree and the change log through the edit's `ChangeSet`.
    /// For a `target` with no pane, an edit no pane owns, `sels` is only what
    /// the revision records, and every pane's stored selections are carried.
    pub(crate) fn apply_edit(
        &mut self,
        target: BufferTarget,
        stores: &mut PositionStores<'_>,
        sels: SelectionSet,
        cmd: impl FnOnce(EditState) -> Edited,
    ) -> Applied {
        let pre_sels = sels.clone();
        let pre = EditState::bind(self.text.clone(), sels);
        let (post, cs) = self.run_edit(pre, cmd).into_parts();

        // An identity `cs` moved no bytes: recording it would litter the undo
        // tree with a no-op revision, and a new text generation would fire
        // `on-text-changed` for a mutation that never happened.
        if cs.is_identity() {
            return Applied::Unchanged(post.into_selections());
        }

        let pre_text = self.text.clone();
        let (post_text, post_sels) = post.into_parts();
        self.install(target, stores, post_text, Change::Edit(&cs));
        self.record_revision(target.pane(), cs, &pre_text, pre_sels, post_sels.clone());
        Applied::Changed(post_sels)
    }

    /// Apply an edit that belongs to the open edit group, without recording
    /// a history revision: the caller composes the returned `ChangeSet` into
    /// the group.
    pub(in crate::editor) fn apply_edit_grouped(
        &mut self,
        id: BufferId,
        stores: &mut PositionStores<'_>,
        acting: PaneId,
        sels: SelectionSet,
        cmd: impl FnOnce(EditState) -> Edited,
    ) -> (SelectionSet, ChangeSet) {
        let (post, cs) = self
            .run_edit(EditState::bind(self.text.clone(), sels), cmd)
            .into_parts();
        let (new_text, new_sels) = post.into_parts();

        // An identity `cs` moved no bytes, but a new text generation would
        // fire `on-text-changed` for one.
        if cs.is_identity() {
            return (new_sels, cs);
        }
        self.install(
            BufferTarget::with_pane(id, acting),
            stores,
            new_text,
            Change::Edit(&cs),
        );
        (new_sels, cs)
    }

    /// Re-paste from the paste-session snapshot, replacing the accumulated CS.
    ///
    /// Always starts from `snapshot`, the group's, so every cycle cleanly
    /// discards the previous paste output (including added lines).
    /// `to_snapshot` maps the live text back to `snapshot`'s, `None` while
    /// the group has no edits. The edit reaches the live text through a
    /// propagation CS, which `install` carries every stored position through.
    /// Returns the new selections and the CS from `snapshot`'s text, the
    /// group's new accumulated edits.
    pub(in crate::editor) fn apply_edit_regrouped(
        &mut self,
        id: BufferId,
        stores: &mut PositionStores<'_>,
        acting: PaneId,
        snapshot: EditState,
        to_snapshot: Option<ChangeSet>,
        cmd: impl FnOnce(EditState) -> Edited,
    ) -> (Applied, ChangeSet) {
        let (result, new_cs) = cmd(snapshot).into_parts();

        // With no edits the live text has the snapshot's content, so new_cs
        // is the propagation CS, and the propagation CS is the group's.
        let (propagation_cs, group_cs) = match to_snapshot {
            None => (new_cs, None),
            Some(to_snapshot) => (to_snapshot.compose(new_cs.clone()), Some(new_cs)),
        };

        // An identity `propagation_cs` relabels the live text without
        // changing it, so `install` retags the stores and nothing else sees
        // a change.
        let (post, cs) = Edited::rebase(result, &self.text, propagation_cs)
            .expect("the propagation changeset maps the live text")
            .into_parts();
        let (post_text, post_sels) = post.into_parts();
        if post_text.version() != self.text.version() {
            self.install(
                BufferTarget::with_pane(id, acting),
                stores,
                post_text,
                Change::Edit(&cs),
            );
        }
        let applied = Applied::of(post_sels, &cs);
        (applied, group_cs.unwrap_or(cs))
    }

    /// Open an edit group. Snapshots the current text with `base`, the
    /// selections the group's edits start from, so `commit_edit_group` can
    /// invert the composed CS and record one revision, which undoes to
    /// `undo`, the selections the command that opened the group was made
    /// from.
    ///
    /// Returns a fresh [`EditGroup`] rather than writing through a pointer.
    /// Whether a session may open is the caller's check
    /// (`edit_session::check_can_open`), not this one's.
    pub(in crate::editor) fn begin_edit_group(
        &self,
        base: SelectionSet,
        undo: SelectionSet,
    ) -> EditGroup {
        EditGroup {
            snapshot: EditState::bind(self.text.clone(), base),
            undo_sels: EditState::bind(self.text.clone(), undo).into_selections(),
            cs: None,
        }
    }

    /// Close the current edit group and record it as a single undo step.
    ///
    /// If no edits were applied since `begin_edit_group` (empty group), or the
    /// composed `ChangeSet` cancelled out to the identity transform (e.g. type
    /// a char, then backspace it), no revision is recorded. Takes `group` by
    /// value: the caller has already closed the session that held it.
    /// `owner` is the pane the session edited through.
    pub(in crate::editor) fn commit_edit_group(
        &mut self,
        group: EditGroup,
        post_sels: SelectionSet,
        owner: PaneId,
    ) {
        // An identity `cs` moved no bytes: recording it would put a no-op
        // revision on the undo stack, and undoing that revision would
        // still consume a step and move `current`. `undo_n`/`redo_n`
        // don't inspect the transaction they're walking, only whether a
        // parent/child link exists, so `u` would consume a step, change
        // no text, and print no exhaustion message either. See
        // `apply_transactions`'s doc for why its own identity guard is a
        // different one, protecting a different case.
        if group.edits().is_none() {
            return;
        }
        let cs = group.cs.expect("the group holds edits");
        let post_sels = EditState::bind(self.text.clone(), post_sels).into_selections();
        self.record_revision(
            Some(owner),
            cs,
            group.snapshot.text(),
            group.undo_sels,
            post_sels,
        );
    }

    /// Apply an ordered Transaction list (from `History::undo_n`/`redo_n`/
    /// `goto_revision`) as one composed transform: fold them together with
    /// `Transaction::compose_all` (sound because each Transaction
    /// in the list maps the state the previous one produced, see
    /// `History::goto_revision`'s doc) and apply the result once. Returns a
    /// [`HistoryWalkResult`]: the restored selections, the net ChangeSet,
    /// and how many steps `txns` held: short of the caller's requested
    /// count when the walk hit the root/leaf, so the caller can tell
    /// exhaustion apart from a full walk. `None` when `txns` is empty
    /// (nothing to do, already at the target).
    ///
    /// The landed text carries the version the landing selections were
    /// recorded for. A walk that undoes an insert and its own later delete
    /// nets to no text change: the text is relabeled at the same generation,
    /// so nothing that orders texts sees a mutation that never happened, and
    /// `install` runs only when the version moved. A different guard from
    /// `apply_edit`/`commit_edit_group`'s, not the same one: those two skip
    /// recording a revision at all, so a no-op edit never enters history;
    /// this walk's revision move already happened in
    /// `History::undo_n`/`redo_n`/`goto_revision` before this is even called.
    pub(super) fn apply_transactions(
        &mut self,
        id: BufferId,
        stores: &mut PositionStores<'_>,
        acting: PaneId,
        txns: Vec<Transaction>,
    ) -> HistoryWalkResult {
        let steps = txns.len();
        let txn = Transaction::compose_all(txns)?;
        let (landed, cs) = txn
            .apply(&self.text)
            .expect("composed history transaction failed: history is corrupt");
        let (new_text, new_sels) = landed.into_parts();
        if new_text.version() != self.text.version() {
            self.install(
                BufferTarget::with_pane(id, acting),
                stores,
                new_text,
                Change::Edit(&cs),
            );
        }
        Some((new_sels, cs, steps))
    }
}
