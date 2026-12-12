//! Handles to heap objects: one newtype per object kind over the slot it
//! names, and the writable and freezable views of them.

use super::*;

/// An arena slot, the heap that holds it, and the generation its object was
/// allocated in.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SlotRef {
    pub(super) owner: Owner,
    pub(super) index: u32,
    pub(super) generation: u32,
}

/// Prints `..`, so a handle's number never leaves this module.
impl fmt::Debug for SlotRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("..")
    }
}

/// A pair in a [`Heap`]. Two handles are equal when they name the same pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairHandle(pub(super) SlotRef);

/// A vector in a [`Heap`]. Two handles are equal when they name the same
/// vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorHandle(pub(super) SlotRef);

/// A string in a [`Heap`]. Two handles are equal when they name the same
/// string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StringHandle(pub(super) SlotRef);

/// A bytevector in a [`Heap`]. Two handles are equal when they name the same
/// bytevector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BytevectorHandle(pub(super) SlotRef);

/// A native procedure in a [`Heap`]. Two handles are equal when they name
/// the same procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeHandle(pub(super) SlotRef);

/// A procedure a `lambda` or `case-lambda` evaluation made, in a [`Heap`].
/// Two handles are equal when they name the same procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosureHandle(pub(super) SlotRef);

/// A record a record-type constructor made, in a [`Heap`]. Two handles are
/// equal when they name the same record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHandle(pub(super) SlotRef);

/// A record type a `define-record-type` evaluation made, in a [`Heap`]. Two
/// handles are equal when they name the same type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordTypeHandle(pub(super) SlotRef);

/// An opaque value an embedder made with [`Heap::alloc_opaque`], in a
/// [`Heap`]. Two handles are equal when they name the same value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpaqueHandle(pub(super) SlotRef);

/// An error object, which `error` or the raise of an error made, in a
/// [`Heap`]. Two handles are equal when they name the same error object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorObjectHandle(pub(super) SlotRef);

/// A promise `delay`, `delay-force` or `make-promise` made, in a [`Heap`].
/// Two handles are equal when they name the same promise, whether or not
/// the two share a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromiseHandle(pub(super) SlotRef);

/// A comparator `make-comparator` or another SRFI 128 constructor made, in a
/// [`Heap`]. Two handles are equal when they name the same comparator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComparatorHandle(pub(super) SlotRef);

/// A mapping `mapping/ordered` or another SRFI 146 constructor made, in a
/// [`Heap`]. Two handles are equal when they name the same mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappingHandle(pub(super) SlotRef);

/// A hashmap `hashmap` or another SRFI 146 hash constructor made, in a
/// [`Heap`]. Two handles are equal when they name the same hashmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashmapHandle(pub(super) SlotRef);

/// A set `set` or another SRFI 113 set constructor made, in a [`Heap`]. Two
/// handles are equal when they name the same set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetHandle(pub(super) SlotRef);

/// A bag `bag` or another SRFI 113 bag constructor made, in a [`Heap`]. Two
/// handles are equal when they name the same bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BagHandle(pub(super) SlotRef);

/// An environment, in a [`Heap`]: what each top-level name means where
/// code is compiled in it. Two handles are equal when they name the same
/// environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvironmentHandle(pub(super) SlotRef);

/// A port, in a [`Heap`]: what the output and input procedures read and
/// write. Two handles are equal when they name the same port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortHandle(pub(super) SlotRef);

/// The state a promise names, in a [`Heap`]: a promise `force` finishes
/// takes the state of the promise it forced, so two promises may share one.
/// No value names a state, so only a promise reaches one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PromiseStateHandle(pub(super) SlotRef);

/// A node of the tree a mapping holds, in a [`Heap`]. No value names a
/// node, so only a mapping or another node reaches one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TreeNodeHandle(pub(super) SlotRef);

/// A node of the trie a hashed collection holds, in a [`Heap`]. No value
/// names a node, so only a collection or another node reaches one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrieNodeHandle(pub(super) SlotRef);

/// A SRFI 111 box, in a [`Heap`]: one location that holds one value. Two handles
/// are equal when they name the same box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxHandle(pub(super) SlotRef);

/// The one location of a variable that a closure captures and code
/// assigns, in a [`Heap`]. It shares the arena of [`BoxHandle`]'s boxes,
/// but no value names one, so only compiled code reaches it, and a variable's
/// box may be unassigned where a SRFI 111 box never is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VariableBoxHandle(pub(super) SlotRef);

/// The handle of a pair, vector, string or bytevector: a kind of object
/// [`Heap::freeze`] can make a literal constant, which [`Heap::writable`]
/// checks for. The crate does not export it, so no other
/// crate implements it.
pub trait Freezable: Copy {
    /// The object as a value.
    fn value(self) -> Value;
}

impl Freezable for PairHandle {
    fn value(self) -> Value {
        Value::Pair(self)
    }
}

impl Freezable for VectorHandle {
    fn value(self) -> Value {
        Value::Vector(self)
    }
}

impl Freezable for StringHandle {
    fn value(self) -> Value {
        Value::String(self)
    }
}

impl Freezable for BytevectorHandle {
    fn value(self) -> Value {
        Value::Bytevector(self)
    }
}

/// A handle whose object is no literal constant:
/// [`Heap::writable`] checked it, or a fresh allocation made it. It is the
/// only handle a write to an object's contents takes, so no such write skips
/// that check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writable<H>(pub(super) H);

impl<H: Copy> Writable<H> {
    /// The handle, to read through or to give a program.
    pub(crate) fn handle(self) -> H {
        self.0
    }
}
