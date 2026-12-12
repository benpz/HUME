//! Datum labels: the `#n=` objects a datum defines and the `#n#`
//! references that name them.

use super::*;

/// The labels in scope in the outermost datum being read.
#[derive(Default)]
pub(super) struct Labels {
    /// Each open label's name and its entry.
    pub(super) names: FxHashMap<Rc<str>, usize>,
    /// The labels in the order they opened.
    pub(super) entries: Vec<Opened>,
}

/// A label opened in the datum being read.
pub(super) struct Opened {
    /// Its digits, with leading zeros stripped.
    name: Rc<str>,
    state: Entry,
}

/// What a label stands for.
pub(super) enum Entry {
    /// The label's datum is still open. `patches` are the slots that refer
    /// to it.
    Pending {
        patches: Vec<Location>,
    },
    Defined(Value),
}

/// A slot of a heap object.
#[derive(Clone, Copy)]
pub(super) enum Location {
    Car(Writable<PairHandle>),
    Cdr(Writable<PairHandle>),
    Element(Writable<VectorHandle>, usize),
}

/// Allocates the objects of a read. Each one's span is recorded when the
/// reader records spans, and each slot filled from an [`Item`] that is a
/// hole is registered with the labels.
#[derive(Default)]
pub(super) struct Objects {
    /// The spans of the objects the read in progress allocated, when the
    /// reader records them.
    pub(super) spans: Option<SpanTable>,
    pub(super) labels: Labels,
}

impl Objects {
    /// The objects of a reader that records spans.
    pub(super) fn recording() -> Self {
        Self {
            spans: Some(SpanTable::default()),
            labels: Labels::default(),
        }
    }

    pub(super) fn record(&mut self, object: impl Into<HeapRef>, span: Range<usize>) {
        if let Some(spans) = &mut self.spans {
            spans.record(object, span);
        }
    }

    pub(super) fn pair(
        &mut self,
        heap: &mut Heap,
        car: Item,
        cdr: Item,
        span: Range<usize>,
    ) -> PairHandle {
        let pair = heap.fresh_pair(car.stored_value(), cdr.stored_value());
        self.record(pair.handle(), span);
        self.labels.register(car, Location::Car(pair));
        self.labels.register(cdr, Location::Cdr(pair));
        pair.handle()
    }

    pub(super) fn vector(
        &mut self,
        heap: &mut Heap,
        elements: &[Datum],
        span: Range<usize>,
    ) -> VectorHandle {
        let values = elements.iter().map(|element| element.item.stored_value());
        let vector = heap.fresh_vector(values.collect());
        self.record(vector.handle(), span);
        for (index, element) in elements.iter().enumerate() {
            self.labels
                .register(element.item, Location::Element(vector, index));
        }
        vector.handle()
    }

    pub(super) fn bytevector(
        &mut self,
        heap: &mut Heap,
        bytes: Vec<u8>,
        span: Range<usize>,
    ) -> BytevectorHandle {
        let bytevector = heap.alloc_bytevector(bytes);
        self.record(bytevector, span);
        bytevector
    }
}

impl Labels {
    /// Opens the label `name`, whose `#` is at `start`, and returns its entry.
    pub(super) fn open(&mut self, name: &str, start: usize) -> Result<usize, ReadError> {
        let entry = self.entries.len();
        let name: Rc<str> = Rc::from(name);
        match self.names.entry(Rc::clone(&name)) {
            hash_map::Entry::Occupied(_) => Err(ReadErrorKind::DuplicateLabel.at(start)),
            hash_map::Entry::Vacant(vacant) => {
                vacant.insert(entry);
                self.entries.push(Opened {
                    name,
                    state: Entry::Pending {
                        patches: Vec::new(),
                    },
                });
                Ok(entry)
            }
        }
    }

    /// What the reference `#name#` at `start` reads as.
    pub(super) fn reference(&self, name: &str, start: usize) -> Result<Item, ReadError> {
        let &entry = self
            .names
            .get(name)
            .ok_or(ReadErrorKind::UndefinedLabel.at(start))?;
        Ok(match self.entries[entry].state {
            Entry::Defined(value) => Item::Value(value),
            Entry::Pending { .. } => Item::Hole {
                entry,
                offset: start,
            },
        })
    }

    /// Records that the slot at `location` holds `item`, so that a hole's
    /// slot is written when its label is defined.
    fn register(&mut self, item: Item, location: Location) {
        if let Item::Hole { entry, .. } = item {
            self.patches(entry).push(location);
        }
    }

    /// Makes the label of entry `entry` another name for the open label of
    /// entry `target`.
    pub(super) fn alias(&mut self, entry: usize, target: usize) {
        let moved = mem::take(self.patches(entry));
        self.patches(target).extend(moved);
        let name = Rc::clone(&self.entries[entry].name);
        self.names.insert(name, target);
    }

    /// Defines the label of entry `entry` as `value` and returns the slots
    /// that refer to it.
    pub(super) fn define(&mut self, entry: usize, value: Value) -> Vec<Location> {
        match mem::replace(&mut self.entries[entry].state, Entry::Defined(value)) {
            Entry::Pending { patches } => patches,
            Entry::Defined(_) => unreachable!("only a label's own frame defines it"),
        }
    }

    fn patches(&mut self, entry: usize) -> &mut Vec<Location> {
        match &mut self.entries[entry].state {
            Entry::Pending { patches } => patches,
            Entry::Defined(_) => unreachable!("a hole names an open label"),
        }
    }

    /// Closes the scope of every label opened since there were `mark`
    /// entries. Every name maps to an entry opened under that name, aliases
    /// included, so removing those names leaves the labels opened before.
    pub(super) fn close_scope(&mut self, mark: usize) {
        for opened in self.entries.drain(mark..) {
            self.names.remove(&opened.name);
        }
    }
}
