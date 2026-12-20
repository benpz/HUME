//! The buffers and panes a procedure acts on. A buffer argument resolves to
//! its open buffer ([`live_buffer`]) and the target of an edit or a request
//! to a buffer with the pane to act through, if it named one
//! ([`live_target`]). A host method that acts through a pane takes a
//! [`ShownHandle`] or a [`FocusedHandle`]; outside `cfg(test)` and the
//! `test-util` feature only [`shown_pane`] and [`focused_pane`] make one, so
//! a procedure reaches such a method only by resolving its pane value first.
//! `clippy.toml` bans reading a handle's raw pane anywhere but the host's
//! check that the pane still shows its buffer (and is focused).

use hume_core::{BufferId, BufferTarget, PaneRef};

use crate::host::BufferReads;

/// The shared "this bid names no open buffer" error: one wording for every
/// liveness check that raises on a closed buffer: each resolver here,
/// `LspTargetArg::Buffer`'s, and every buffer procedure whose host call
/// already does the liveness lookup (so a second `buffer_exists` check
/// would be redundant) but still needs this message. `arg` names the
/// argument that named the buffer.
pub(crate) fn not_live(arg: &str, bid: BufferId) -> String {
    format!("{arg}: invalid buffer id {bid:?}")
}

/// `bid`, if it is open: what a buffer argument resolves to. Every need
/// checks this first, so a closed buffer reads the same whatever the
/// procedure needs.
pub(crate) fn live_buffer(
    bid: BufferId,
    buffers: &mut dyn BufferReads,
    arg: &str,
) -> Result<BufferId, String> {
    if buffers.buffer_exists(bid) {
        Ok(bid)
    } else {
        Err(not_live(arg, bid))
    }
}

/// `target`, if its buffer is open: what the target of an edit or a request
/// resolves to.
pub(crate) fn live_target(
    target: BufferTarget,
    buffers: &mut dyn BufferReads,
    arg: &str,
) -> Result<BufferTarget, String> {
    live_buffer(target.buffer(), buffers, arg).map(|_| target)
}

/// A handle type for a pane a host method acts through, and the resolver
/// that makes one.
macro_rules! acting_handle {
    ($($(#[$handle_doc:meta])* $handle:ident via $resolve:ident),+ $(,)?) => {
        $(
            #[doc = concat!(
                "The [`", stringify!($handle), "`] of `handle`: ",
                "`Err` when its buffer is not open. `arg` names the argument in the error."
            )]
            pub(crate) fn $resolve(
                handle: PaneRef,
                buffers: &mut dyn BufferReads,
                arg: &str,
            ) -> Result<$handle, String> {
                live_buffer(handle.buffer(), buffers, arg).map(|_| $handle(handle))
            }

            $(#[$handle_doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub struct $handle(PaneRef);

            impl $handle {
                /// `handle` as a resolve would make it, for a test that
                /// calls a host method directly.
                #[cfg(any(test, feature = "test-util"))]
                pub fn for_test(handle: PaneRef) -> Self {
                    Self(handle)
                }

                pub fn handle(self) -> PaneRef {
                    self.0
                }
            }
        )+
    };
}

acting_handle! {
    /// A pane value from a shown-pane argument, whose buffer was open when
    /// it resolved. The host checks that its pane still shows that buffer
    /// before acting through it.
    ShownHandle via shown_pane,
    /// A pane value from a focused-pane argument, whose buffer was open when
    /// it resolved. The host checks that its pane still shows that buffer
    /// and is focused before acting through it.
    FocusedHandle via focused_pane,
}

impl ShownHandle {
    /// The buffer the pane value names. Reading it checks nothing of the
    /// pane, so a procedure may check its arguments against that buffer's
    /// text before the host checks the pane.
    pub(crate) fn buffer(self) -> BufferId {
        self.0.buffer()
    }
}
