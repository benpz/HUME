//! Rooting a value so a collection keeps it, and the table the roots live in.

use super::*;

/// Keeps a value, and everything it reaches, alive across collections until
/// the last clone of this holder drops. Read the value with [`Heap::rooted`]
/// on the heap that made it.
#[derive(Clone)]
pub struct Rooted(Held);

/// What a [`Rooted`] holds its value by.
#[derive(Clone)]
enum Held {
    /// A number, a character, a boolean, the empty list, the unspecified
    /// value or the end-of-file object: a value no heap owns, which no
    /// collection frees, so it takes no root table entry.
    Unowned(Value),
    Entry(Rc<RootToken>),
}

/// The root table entry a [`Rooted`] and its clones share.
struct RootToken {
    /// The value the entry holds. Neither changes while the token lives.
    value: Value,
    index: u32,
    table: Rc<RefCell<RootTable>>,
}

impl Drop for RootToken {
    fn drop(&mut self) {
        let table = &mut *self.table.borrow_mut();
        table.entries[self.index as usize] = None;
        table.free.push(self.index);
    }
}

/// The values live [`Rooted`] holders hold. No heap method drops a holder
/// while it borrows the table.
#[derive(Default)]
pub(super) struct RootTable {
    /// `None` for an entry no holder holds.
    pub(super) entries: Vec<Option<Value>>,
    pub(super) free: Vec<u32>,
}

impl Heap {
    /// Roots `value` until the last clone of the returned holder drops.
    /// Panics if `value` is an object of another heap or one a collection
    /// has swept, or a symbol of another symbol table.
    ///
    /// A shared borrow suffices: the root table is the only state this
    /// changes, it sits behind its own `RefCell`, and no heap method holds
    /// a borrow of it past its own return.
    #[inline]
    pub fn root(&self, value: Value) -> Rooted {
        match value {
            Value::Fixnum(_)
            | Value::Flonum(_)
            | Value::Char(_)
            | Value::Bool(_)
            | Value::EmptyList
            | Value::Unspecified
            | Value::Eof => Rooted(Held::Unowned(value)),
            _ => self.root_entry(value),
        }
    }

    /// Roots `value` in an entry of the root table.
    fn root_entry(&self, value: Value) -> Rooted {
        self.admit(value);
        // Reading the slot is what panics for a foreign or swept object;
        // left in the table, it would panic in the next collection instead.
        if let Some(object) = HeapRef::of(value) {
            let _ = self.is_immutable(object);
        }
        let table = &mut *self.roots.borrow_mut();
        let index = match table.free.pop() {
            Some(index) => {
                table.entries[index as usize] = Some(value);
                index
            }
            None => {
                let index = u32::try_from(table.entries.len())
                    .expect("a root table holds at most u32::MAX entries");
                table.entries.push(Some(value));
                index
            }
        };
        Rooted(Held::Entry(Rc::new(RootToken {
            value,
            index,
            table: Rc::clone(&self.roots),
        })))
    }

    /// The value `root` holds. Panics if another heap made `root` for a
    /// value that heap or its symbol table owns.
    pub fn rooted(&self, root: &Rooted) -> Value {
        match &root.0 {
            Held::Unowned(value) => *value,
            Held::Entry(token) => {
                self.assert_holds(root);
                token.value
            }
        }
    }

    /// Panics if another heap made `root` for a value that heap or its
    /// symbol table owns.
    pub(crate) fn assert_holds(&self, root: &Rooted) {
        if let Held::Entry(token) = &root.0 {
            assert!(
                Rc::ptr_eq(&token.table, &self.roots),
                "root read on another heap than the one that made it"
            );
        }
    }
}
