//! Opaque keys for the buffers and panes the editor owns, the pairing of a
//! buffer with the pane it was reached through, and the token naming an
//! object the editor keeps.

use std::sync::atomic::{AtomicU64, Ordering};

use slotmap::new_key_type;

new_key_type! {
    /// Opaque handle to a buffer.
    pub struct BufferId;
    /// Opaque handle to a pane.
    pub struct PaneId;
}

/// `N` distinct keys: `K::default()` is slotmap's null key, equal to every
/// other default, so a test needing distinct ids mints them here.
#[cfg(any(test, feature = "test-util"))]
pub fn fresh_ids<K: slotmap::Key, const N: usize>() -> [K; N] {
    let mut keys = slotmap::SlotMap::<K, ()>::with_key();
    std::array::from_fn(|_| keys.insert(()))
}

/// A pane paired with the buffer it showed when the value was made: what a
/// script's pane value names, and the pane a command or a pane-taking
/// builtin acts through.
///
/// Callers pair a pane only with a buffer it showed. Nothing here checks
/// that, and the pane may have closed or moved to another buffer since, so a
/// consumer that acts through the pane checks it on use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PaneRef {
    buffer: BufferId,
    pane: PaneId,
}

impl PaneRef {
    pub fn new(buffer: BufferId, pane: PaneId) -> Self {
        Self { buffer, pane }
    }

    pub fn buffer(self) -> BufferId {
        self.buffer
    }

    pub fn pane(self) -> PaneId {
        self.pane
    }
}

/// A buffer and the pane to act on it through, if one is known: the target
/// of a text edit or a request, which a script names by a buffer value or a
/// pane value.
///
/// `pane` is `None` for a buffer named with no pane. A change that takes a
/// target acts through the pane while it shows the buffer and through no
/// pane otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferTarget {
    buffer: BufferId,
    pane: Option<PaneId>,
}

impl BufferTarget {
    /// A buffer acted on through a specific pane.
    pub fn with_pane(buffer: BufferId, pane: PaneId) -> Self {
        Self {
            buffer,
            pane: Some(pane),
        }
    }

    /// A buffer with no pane to act through.
    pub fn buffer_only(buffer: BufferId) -> Self {
        Self { buffer, pane: None }
    }

    pub fn buffer(self) -> BufferId {
        self.buffer
    }

    pub fn pane(self) -> Option<PaneId> {
        self.pane
    }

    /// The pane to act through paired with the buffer, `None` for a buffer
    /// named with no pane.
    pub fn pane_ref(self) -> Option<PaneRef> {
        self.pane.map(|pane| PaneRef::new(self.buffer, pane))
    }
}

impl From<PaneRef> for BufferTarget {
    fn from(pane: PaneRef) -> Self {
        Self::with_pane(pane.buffer, pane.pane)
    }
}

/// Opaque handle for an object the editor keeps (an open widget, a tracked
/// position, a held write, a completion request and its answer), held by a
/// script or by a reply the editor awaits. It scopes every later call to the
/// instance that minted it: a late call naming an instance that is gone names
/// a token nothing holds, and reads as a no-op. A script holds it as an
/// integer.
///
/// Every kind mints from one process-wide counter, so no two minted tokens
/// are equal, and a token one kind minted never names another kind's live
/// object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HostToken(u64);

static NEXT: AtomicU64 = AtomicU64::new(1);

impl HostToken {
    /// Names nothing: what a `#f` token argument decodes to. [`Self::mint`]
    /// starts at `1`, so no minted token equals it.
    pub const NONE: Self = Self(0);

    /// A token no other call has returned.
    pub fn mint() -> Self {
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Wraps an integer a script handed back. Any value is safe to wrap: a
    /// forged one matches at most a live object of the kind it is handed to,
    /// never a different kind.
    pub fn from_script(raw: u64) -> Self {
        Self(raw)
    }

    /// The integer a script holds.
    pub fn raw(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests;
