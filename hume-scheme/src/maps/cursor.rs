//! Walking a collection's entries in order: the cursor over a tree or a
//! trie, and the progress a walk that calls procedures keeps.

use super::*;

/// A walk of a collection's entries, in the order it reads in or, for a
/// mapping, in reverse: the tree's cursor or the trie's. It is the one place
/// that turns an entry of either structure into its key, its value and, for
/// a hashed collection, its stored hash. It stays valid while the
/// collection is held.
pub(crate) enum Cursor {
    Ordered(tree::Cursor),
    Hashed(trie::Cursor),
}

/// What a cursor reads of the entry it is at: the key, the value and, for a
/// hashed collection, the stored hash.
pub(crate) type Read = (Value, Value, Option<u32>);

impl Cursor {
    /// A cursor at the first entry of `collection` in `direction`, which is
    /// forward for a hashed collection.
    pub(crate) fn new(heap: &Heap, collection: Collection, direction: Direction) -> Self {
        match collection {
            Collection::Ordered(mapping) => Self::Ordered(tree::Cursor::new(
                heap,
                heap.mapping(mapping).root,
                direction,
            )),
            Collection::Trie(trie) => {
                debug_assert!(
                    direction == Direction::Forward,
                    "a trie reads in hash order"
                );
                Self::Hashed(trie::Cursor::new(heap, trie.slot(heap).root))
            }
        }
    }

    /// The entry the cursor is at, or `None` past the last.
    pub(crate) fn entry(&self, heap: &Heap) -> Option<Read> {
        match self {
            Self::Ordered(cursor) => cursor.entry(heap).map(|(key, value)| (key, value, None)),
            Self::Hashed(cursor) => cursor
                .entry(heap)
                .map(|(hash, entry)| (entry.key, entry.value, Some(hash))),
        }
    }

    pub(crate) fn step(&mut self, heap: &Heap) {
        match self {
            Self::Ordered(cursor) => cursor.step(heap),
            Self::Hashed(cursor) => cursor.step(heap),
        }
    }
}

/// A walk's progress through a collection: its cursor, how many entries it
/// has passed, and how many occurrences of the entry it is at it has taken,
/// for a walk that takes a bag's element once per occurrence.
pub(crate) struct Progress {
    cursor: Cursor,
    passed: usize,
    seen: usize,
}

impl Progress {
    pub(crate) fn new(heap: &Heap, collection: Collection, direction: Direction) -> Self {
        Self {
            cursor: Cursor::new(heap, collection, direction),
            passed: 0,
            seen: 0,
        }
    }

    /// The entry the walk is at, or `None` past the last.
    pub(crate) fn entry(&self, heap: &Heap) -> Option<Read> {
        self.cursor.entry(heap)
    }

    /// How many entries the walk has passed: the place of the entry it is
    /// at in the order it walks in.
    pub(crate) fn passed(&self) -> usize {
        self.passed
    }

    /// Steps past the occurrence the walk is at: to the next occurrence of
    /// a bag's element when `per_occurrence` and the entry has one left,
    /// and else to the next entry.
    pub(crate) fn step(&mut self, heap: &Heap, per_occurrence: bool) {
        let again = per_occurrence
            && self
                .entry(heap)
                .is_some_and(|(_, count, _)| self.seen + 1 < Kind::Bag.occurrences(count));
        if again {
            self.seen += 1;
        } else {
            self.seen = 0;
            self.passed += 1;
            self.cursor.step(heap);
        }
    }
}

/// A cursor read with the heap it walks: the borrowing traversal of a
/// collection's entries.
pub(crate) struct Entries<'h> {
    pub(super) heap: &'h Heap,
    pub(super) cursor: Cursor,
}

impl Iterator for Entries<'_> {
    type Item = Read;

    fn next(&mut self) -> Option<Read> {
        let read = self.cursor.entry(self.heap)?;
        self.cursor.step(self.heap);
        Some(read)
    }
}
