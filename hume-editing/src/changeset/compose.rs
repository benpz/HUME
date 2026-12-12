//! Composing two changes into one.

use super::*;

/// How many chars does this operation "consume" from its input side?
///
/// - `Retain(n)` and `Delete(n)` consume `n` chars from the old doc.
/// - `Insert` consumes `n` chars from the intermediate doc (its char length).
fn op_consuming_len(op: &Operation) -> usize {
    match op {
        Operation::Retain(n) | Operation::Delete(n) => *n,
        Operation::Insert(s) => s.chars().count(),
    }
}

/// Consume `n` chars from `op` and return the remainder (or the next op
/// from the iterator if `op` is fully consumed).
///
/// For `Retain(k)` and `Delete(k)`: if `k > n`, return the same variant
/// with `k - n`; otherwise fetch the next op.
///
/// For `Insert(s)`: if `s` has more than `n` chars, return `Insert` with
/// the remaining chars (after skipping the first `n`); otherwise fetch next.
fn advance_op(
    op: Operation,
    n: usize,
    iter: &mut impl Iterator<Item = Operation>,
) -> Option<Operation> {
    let remainder = match op {
        Operation::Retain(k) if k > n => Some(Operation::Retain(k - n)),
        Operation::Delete(k) if k > n => Some(Operation::Delete(k - n)),
        Operation::Insert(mut s) => {
            // `nth` stops at the boundary instead of counting the whole
            // string, and `s` is owned, so the tail is taken in place, with no
            // second scan and no fresh allocation for the remainder.
            match s.char_indices().nth(n) {
                Some((byte_idx, _)) => {
                    s.drain(..byte_idx);
                    Some(Operation::Insert(s))
                }
                None => None,
            }
        }
        _ => None, // fully consumed
    };
    remainder.or_else(|| iter.next())
}

impl ChangeSet {
    /// Compose two sequential changesets into one.
    ///
    /// If `self` transforms document A→B and `other` transforms B→C, then
    /// `self.compose(other)` produces a single changeset transforming A→C.
    ///
    /// This is the standard OT compose algorithm: two pointers walk through
    /// `self.ops` and `other.ops` simultaneously, consuming matching amounts
    /// from each side. The key insight is:
    ///
    /// - **A's Delete** doesn't produce anything in B, so B never sees it.
    ///   It goes straight to the output.
    /// - **B's Insert** doesn't consume anything from B (it creates new text).
    ///   It goes straight to the output.
    /// - All other combinations consume from both sides in lockstep.
    ///
    /// # Panics
    /// Panics if `self.len_after != other.len_before`.
    #[must_use]
    pub fn compose(self, other: ChangeSet) -> ChangeSet {
        assert_eq!(
            self.len_after, other.len_before,
            "compose: self.len_after ({}) != other.len_before ({})",
            self.len_after, other.len_before,
        );

        let len_before = self.len_before;
        let len_after = other.len_after;

        // Upper bound: each loop iteration pushes at most one op and fully
        // consumes at least one op from one side (the lockstep arm advances
        // by `min`, the shorter of the two), and `push_merge` only ever
        // merges into an existing entry, never grows the vec on its own.
        let mut result: Vec<Operation> = Vec::with_capacity(self.ops.len() + other.ops.len());

        // We use partial-consumption iterators. Each "current" slot holds
        // the remainder of the operation being consumed. `into_iter()` moves
        // ops out of the vecs without cloning; `Operation` values are owned
        // directly in the cursor slots.
        let mut a_ops = self.ops.into_iter();
        let mut b_ops = other.ops.into_iter();
        let mut a_cur: Option<Operation> = a_ops.next();
        let mut b_cur: Option<Operation> = b_ops.next();

        // Each iteration moves `a_cur` and `b_cur` into a single match,
        // destructures them directly, and writes the results back. Ownership
        // flows through the match arms instead of being plucked out after a
        // separate borrow-only check.
        loop {
            match (a_cur, b_cur) {
                // ── Done ─────────────────────────────────────────────────────
                (None, None) => break,

                // ── A's Delete: emit and advance A only ──────────────────────
                //
                // A removed chars from the original doc. B never saw those
                // chars, so the delete goes straight to output regardless of
                // what B is currently doing. The catch-all `b` rebinds b_cur
                // unconsumed, which correctly handles `(Delete, None)` too
                // (trailing A-deletes after B is exhausted are valid).
                (Some(Operation::Delete(n)), b) => {
                    push_merge(&mut result, Operation::Delete(n));
                    a_cur = a_ops.next();
                    b_cur = b; // put back: B wasn't involved
                }

                // ── B's Insert: emit and advance B only ──────────────────────
                //
                // B added new text that didn't exist in A's output. It goes
                // straight to output regardless of what A is doing. The Delete
                // arm above has higher priority (it comes first in the match),
                // so this arm only fires when A is not a Delete.
                // The catch-all `a` handles `(None, Insert)` correctly too.
                (a, Some(Operation::Insert(s))) => {
                    push_merge(&mut result, Operation::Insert(s));
                    b_cur = b_ops.next();
                    a_cur = a; // put back: A wasn't involved
                }

                // ── Lockstep: both sides consume the intermediate doc ────────
                //
                // At this point we know: A is not Delete (caught above),
                // B is not Insert (caught above). Both are Some.
                // Consume `min` chars from each side, then advance both.
                (Some(a), Some(b)) => {
                    let a_len = op_consuming_len(&a);
                    let b_len = op_consuming_len(&b);
                    let min = a_len.min(b_len);

                    // Insert + Retain → Insert (first `min` chars)
                    //
                    // B retains A's insert, whole or in part: the retained
                    // text moves to the output instead of being copied, and
                    // a partly retained insert is split once at the `min`-th
                    // char, its tail left as A's remainder. An Insert session
                    // composes every keystroke into a group that retains the
                    // whole run typed so far, and every Backspace inside the
                    // run retains all of it but its last char.
                    if matches!(b, Operation::Retain(_))
                        && let Operation::Insert(mut s) = a
                    {
                        a_cur = if min == a_len {
                            a_ops.next()
                        } else {
                            let (end, _) = s
                                .char_indices()
                                .nth(min)
                                .expect("B retains fewer chars than A inserted");
                            Some(Operation::Insert(s.split_off(end)))
                        };
                        push_merge(&mut result, Operation::Insert(s));
                        b_cur = advance_op(b, min, &mut b_ops);
                        continue;
                    }

                    match (&a, &b) {
                        // Retain + Retain → Retain
                        (Operation::Retain(_), Operation::Retain(_)) => {
                            push_merge(&mut result, Operation::Retain(min));
                        }
                        // Retain + Delete → Delete
                        // (A retained chars that B then deletes.)
                        (Operation::Retain(_), Operation::Delete(_)) => {
                            push_merge(&mut result, Operation::Delete(min));
                        }
                        // Insert + Delete → cancel
                        // (A inserted text that B immediately deletes:
                        // the text never existed from the A→C perspective.)
                        (Operation::Insert(_), Operation::Delete(_)) => {
                            // No output: they cancel out.
                        }
                        // The outer arms above guarantee A ∈ {Retain, Insert}
                        // and B ∈ {Retain, Delete}, and Insert + Retain is
                        // handled before this match; this arm is unreachable
                        // in correct usage.
                        _ => unreachable!("compose: unexpected op pair ({a:?}, {b:?})"),
                    }

                    // Borrows from the inner match end here. Now advance both
                    // cursors by consuming the owned `a` and `b` values.
                    // `advance_op` returns the remainder of the op (if any),
                    // or pulls the next op from the iterator.
                    a_cur = advance_op(a, min, &mut a_ops);
                    b_cur = advance_op(b, min, &mut b_ops);
                }

                // ── Invariant violation ──────────────────────────────────────
                //
                // One side still has consuming ops (Retain or Delete for B,
                // Retain or Insert for A) while the other is exhausted.
                // This means self.len_after != other.len_before, which the
                // assert at the top of compose should have caught.
                (a, b) => {
                    panic!(
                        "compose: op sequences exhausted unevenly \
                         (a_cur={a:?}, b_cur={b:?})"
                    );
                }
            }
        }

        ChangeSet {
            ops: result,
            len_before,
            len_after,
        }
    }

    /// Fold a sequence of sequential changesets into one net transform, via
    /// balanced pairwise [`Self::compose`]: O(N log N) op-steps rather than
    /// a left fold's O(N²) (each step of a left fold composes the whole
    /// growing accumulator against the next entry, so the accumulator's own
    /// op count grows toward N over the fold, and `compose` allocates a
    /// fresh `Vec<Operation>` every time). A balanced fold instead halves the
    /// list each round, so no accumulator ever grows past twice the size of
    /// what it's being composed with. `None` for an empty input.
    ///
    /// Every adjacent boundary in `css` is checked exactly once, by
    /// whichever round's `compose` call first pairs those two neighbors,
    /// via `compose`'s own `assert_eq!(self.len_after, other.len_before)`.
    #[must_use]
    pub fn compose_all(css: impl IntoIterator<Item = ChangeSet>) -> Option<ChangeSet> {
        let mut css: Vec<ChangeSet> = css.into_iter().collect();
        while css.len() > 1 {
            let mut folded = Vec::with_capacity(css.len().div_ceil(2));
            let mut pairs = css.into_iter();
            while let Some(a) = pairs.next() {
                folded.push(match pairs.next() {
                    Some(b) => a.compose(b),
                    None => a,
                });
            }
            css = folded;
        }
        css.pop()
    }
}
