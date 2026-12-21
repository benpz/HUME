//! Opaque script types for buffer and pane identity.
//!
//! A script names a buffer by a [`ScriptBuffer`] and a pane by a
//! [`ScriptPane`], which pairs the pane with the buffer it showed when the
//! value was made. They are two kinds of value: a buffer parameter decodes
//! either, taking a pane value as its buffer, and a pane parameter decodes
//! only a `ScriptPane`, so no call has to guess a pane for a buffer.
//! Plugins receive and pass these between builtins but cannot construct or
//! inspect them.
//!
//! Display uses the slotmap `as_ffi` u64 so that `(log! 'info "x" pane)`
//! prints something readable without revealing internal structure.

use hume_core::{BufferId, HostToken, PaneRef};
use hume_editing::text::{BufferText, TextVersion};
use slotmap::Key as _;

use hume_lsp::backend::ServerId;
use hume_rope::cluster::ClusterRange;
use hume_rope::offset::{CharOffset, ExclusiveRange};

use crate::host::{JobHandle, SupersedeKey, TimerHandle};
use hume_core::ServerName;

// ── Wrapper types ─────────────────────────────────────────────────────────────

/// The script surface of a value that compares by its `Eq`, hashes by its
/// `Hash` and prints as `$fmt`, with `$v` bound to the value: its opaque
/// value. `$kind` is what an argument decoder expects when it is refused
/// another value, such as `"a pane"`.
macro_rules! script_value {
    ($ty:ident as $kind:literal => |$v:ident| $fmt:expr) => {
        impl hume_scheme::Opaque for $ty {
            fn write(&self, out: &mut String) {
                let $v = self;
                out.push_str(&$fmt);
            }
        }

        impl $crate::scheme_host::decode::OpaqueKind for $ty {
            const KIND: &'static str = $kind;
        }
    };
}

pub(crate) use script_value;

/// A script's pane value; see this module's own doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ScriptPane(pub(crate) PaneRef);

/// A script's buffer value; see this module's own doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ScriptBuffer(pub(crate) BufferId);

script_value!(ScriptPane as "a pane" => |p| format!(
    "#<pane buffer={} pane={}>",
    p.0.buffer().data().as_ffi(),
    p.0.pane().data().as_ffi()
));

script_value!(ScriptBuffer as "a buffer" => |b| format!("#<buffer {}>", b.0.data().as_ffi()));

/// Opaque script value for one running language-server process. Equality
/// and hashing use `id` alone: a server that stops or restarts is a
/// different process with a different id, so a value kept across a restart
/// never names its successor.
#[derive(Debug, Clone)]
pub struct ServerRef {
    pub id: ServerId,
    pub name: ServerName,
}

impl PartialEq for ServerRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ServerRef {}

impl std::hash::Hash for ServerRef {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

script_value!(ServerRef as "a language server" => |s| format!("#<lsp-server {}>", s.name));

script_value!(TimerHandle as "a timer" => |h| format!("#<timer {}>", h.raw()));
script_value!(JobHandle as "a job" => |h| format!("#<job {}>", h.raw()));
script_value!(SupersedeKey as "a supersede key" => |k| format!("#<supersede-key {}>", k.raw())
);

/// The parsed text of a text formatter's call: the editor lends that call
/// the tree it parsed the text into, and this value names the loan. Once the
/// call returns it names nothing, so a value a plugin keeps reads no tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ParsedText(pub(crate) HostToken);

script_value!(ParsedText as "a parsed text" => |p| format!(
    "#<parsed-text {}>",
    p.0.raw()
));

/// `(buffer-generation buffer)`'s value: the generation of `buffer`'s text
/// when it was read. It names its buffer because generations are counted
/// per buffer, so the same number from two buffers names two unrelated
/// texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BufferGeneration {
    pub(crate) buffer: BufferId,
    pub(crate) generation: u64,
}

impl BufferGeneration {
    /// The generation number, or `Err` naming `arg` for a generation of a
    /// buffer other than `buffer`.
    pub(crate) fn for_buffer(self, buffer: BufferId, arg: &str) -> Result<u64, String> {
        if self.buffer == buffer {
            Ok(self.generation)
        } else {
            Err(format!("{arg}: a generation of another buffer"))
        }
    }
}

script_value!(BufferGeneration as "a buffer generation" => |g| format!(
    "#<buffer-generation buffer={} {}>",
    g.buffer.data().as_ffi(),
    g.generation
));

/// A document's URI in a request's params, filled in only when the request
/// is serialized: the URI the buffer's servers opened it under. A buffer
/// with no file has one too; no server takes a request for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocUri {
    buffer: BufferId,
}

impl DocUri {
    pub fn new(bid: BufferId) -> Self {
        Self { buffer: bid }
    }

    /// `Ok` when the URI names `bid`.
    pub fn check_names(&self, bid: BufferId) -> Result<(), String> {
        if self.buffer == bid {
            Ok(())
        } else {
            Err("document belongs to another buffer".to_string())
        }
    }
}

script_value!(DocUri as "a document URI" => |d| format!(
    "#<doc-uri buffer={}>",
    d.buffer.data().as_ffi()
));

/// A buffer position in a request's params, encoded as a wire `Position`
/// only when the request is serialized for a server, in that server's
/// position encoding. The offset is read only through [`Self::offset_in`],
/// against the buffer and text it was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocPos {
    buffer: BufferId,
    version: TextVersion,
    offset: CharOffset,
}

/// The [`DocPos`] counterpart for a wire `Range`: half-open `start..end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocRange {
    buffer: BufferId,
    version: TextVersion,
    start: CharOffset,
    end: CharOffset,
}

/// `Ok` when a value taken from `buffer` at `version` addresses `bid`'s
/// `text`.
fn check_taken_from(
    buffer: BufferId,
    version: TextVersion,
    bid: BufferId,
    text: &BufferText,
) -> Result<(), String> {
    if buffer != bid {
        Err("position belongs to another buffer".to_string())
    } else if version != text.version() {
        Err("position is from an earlier version of the buffer".to_string())
    } else {
        Ok(())
    }
}

impl DocPos {
    /// `offset` in `text`, the live text of `bid`.
    pub fn new(bid: BufferId, text: &BufferText, offset: CharOffset) -> Self {
        Self {
            buffer: bid,
            version: text.version(),
            offset,
        }
    }

    /// The offset, or `Err` unless `text`, the live text of `bid`, is the
    /// text it was taken from.
    pub fn offset_in(&self, bid: BufferId, text: &BufferText) -> Result<CharOffset, String> {
        check_taken_from(self.buffer, self.version, bid, text).map(|()| self.offset)
    }
}

impl DocRange {
    /// `range` in `text`, the live text of `bid`.
    pub fn new(bid: BufferId, text: &BufferText, range: ClusterRange) -> Self {
        let chars = range.chars();
        Self {
            buffer: bid,
            version: text.version(),
            start: chars.start,
            end: chars.end,
        }
    }

    /// The char range, or `Err` unless `text`, the live text of `bid`, is
    /// the text it was taken from.
    pub fn chars_in(
        &self,
        bid: BufferId,
        text: &BufferText,
    ) -> Result<ExclusiveRange<CharOffset>, String> {
        check_taken_from(self.buffer, self.version, bid, text)
            .map(|()| ExclusiveRange::new(self.start, self.end))
    }
}

script_value!(DocPos as "a document position" => |p| format!(
    "#<doc-pos buffer={} offset={}>",
    p.buffer.data().as_ffi(),
    p.offset.index()
));

script_value!(DocRange as "a document range" => |r| format!(
    "#<doc-range buffer={} {}..{}>",
    r.buffer.data().as_ffi(),
    r.start.index(),
    r.end.index()
));

#[cfg(test)]
mod tests;
