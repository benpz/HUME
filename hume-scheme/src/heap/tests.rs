use std::iter;

use super::*;
use crate::code::Arity;
use crate::code::{Instr, Reg};
use crate::comparators::Procedures;
use crate::globals::GlobalSlot;
use crate::interpreter::Interpreter;
use crate::lists;
use crate::probes::{self, Probe};
use crate::testing::{
    MILLION, as_fixnum, as_pair, as_vector, car_chain, cycle, eval, fixnums, form_unit, library,
    panic_message, singleton, top_level, vector_chain, writable,
};
use crate::value::eqv;

fn fixnum_vector(heap: &mut Heap, items: &[i64]) -> VectorHandle {
    heap.alloc_vector(items.iter().map(|&n| Value::Fixnum(n)).collect())
}

fn assert_pairwise_distinct<T: PartialEq + std::fmt::Debug>(handles: &[T]) {
    for (at, handle) in handles.iter().enumerate() {
        for other in &handles[at + 1..] {
            assert_ne!(handle, other);
        }
    }
}

#[test]
fn pair_fields_read_back_and_set_replaces_them() {
    let mut heap = Heap::default();
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    assert_eq!(as_fixnum(heap.car(pair)), 1);
    assert_eq!(as_fixnum(heap.cdr(pair)), 2);

    let written = writable(&heap, pair);
    heap.set_car(written, Value::Fixnum(3));
    heap.set_cdr(written, Value::Fixnum(4));
    assert_eq!(as_fixnum(heap.car(pair)), 3);
    assert_eq!(as_fixnum(heap.cdr(pair)), 4);
}

#[test]
fn vector_set_replaces_one_element() {
    let mut heap = Heap::default();
    let vector = fixnum_vector(&mut heap, &[10, 20, 30]);
    assert_eq!(fixnums(&heap, vector), [10, 20, 30]);

    heap.vector_set(writable(&heap, vector), 1, Value::Fixnum(99));
    assert_eq!(fixnums(&heap, vector), [10, 99, 30]);
}

#[test]
#[should_panic(expected = "index out of bounds")]
fn vector_set_past_the_end_panics() {
    let mut heap = Heap::default();
    let vector = fixnum_vector(&mut heap, &[10, 20, 30]);
    heap.vector_set(writable(&heap, vector), 3, Value::Fixnum(99));
}

/// Allocates a string whose slot and text together take `bytes`.
fn string_of_bytes(heap: &mut Heap, bytes: usize) -> StringHandle {
    heap.alloc_string(" ".repeat(bytes - mem::size_of::<Slot<Text>>()))
}

/// The bytes of a string's storage that holds `bytes` bytes of characters,
/// when the heap sized it.
fn sized(bytes: usize) -> usize {
    bytes.next_multiple_of(16)
}

fn swept_pair(heap: &mut Heap) -> PairHandle {
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    heap.collect([]);
    pair
}

/// A native of `heap` called `name` that takes no arguments.
fn native(heap: &mut Heap, name: &str) -> NativeHandle {
    let name = heap.intern(name);
    heap.alloc_library_native(name, Signature::Counts(Arity::Exactly(0)), 0)
}

/// A comparator whose four procedures are new strings, standing in for
/// procedures the heap does not call.
fn comparator(heap: &mut Heap, ordered: bool) -> ComparatorHandle {
    let [type_test, equality, ordering, hash] = ["type-test", "equality", "ordering", "hash"]
        .map(|name| Value::String(heap.alloc_string(name.to_owned())));
    let kind = ComparatorKind::Made(Procedures {
        type_test,
        equality,
        ordering,
        hash,
    });
    heap.alloc_comparator(kind, ordered, false)
}

/// The one code of a unit whose code takes no arguments and returns, with
/// `constants`.
fn code_with(constants: Vec<Value>) -> CodeRef {
    CodeRef {
        unit: form_unit(
            constants,
            vec![
                Instr::Unspecified { dst: Reg::new(0) },
                Instr::Return { src: Reg::new(0) },
            ],
            1,
            Vec::new(),
        ),
        index: CodeIndex::new(0),
    }
}

mod accounting;
mod freeze;
mod handles;
mod marking;
mod policy;
mod roots;
mod spare_storage;
mod strings;
mod young;
