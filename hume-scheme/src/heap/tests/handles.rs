//! Handles to swept, reused or foreign slots.

use super::*;

fn swept_vector(heap: &mut Heap) -> VectorHandle {
    let vector = fixnum_vector(heap, &[1, 2]);
    heap.collect([]);
    vector
}

/// As [`swept_pair`], through a handle checked writable before the sweep.
fn swept_writable_pair(heap: &mut Heap) -> Writable<PairHandle> {
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    let pair = writable(heap, pair);
    heap.collect([]);
    pair
}

/// As [`swept_vector`], through a handle checked writable before the sweep.
fn swept_writable_vector(heap: &mut Heap) -> Writable<VectorHandle> {
    let vector = fixnum_vector(heap, &[1, 2]);
    let vector = writable(heap, vector);
    heap.collect([]);
    vector
}

#[test]
#[should_panic(expected = "swept slot")]
fn car_of_a_swept_pair_panics() {
    let mut heap = Heap::default();
    let pair = swept_pair(&mut heap);
    let _ = heap.car(pair);
}

#[test]
#[should_panic(expected = "swept slot")]
fn cdr_of_a_swept_pair_panics() {
    let mut heap = Heap::default();
    let pair = swept_pair(&mut heap);
    let _ = heap.cdr(pair);
}

#[test]
#[should_panic(expected = "swept slot")]
fn set_car_of_a_swept_pair_panics() {
    let mut heap = Heap::default();
    let pair = swept_writable_pair(&mut heap);
    heap.set_car(pair, Value::Fixnum(3));
}

#[test]
#[should_panic(expected = "swept slot")]
fn set_cdr_of_a_swept_pair_panics() {
    let mut heap = Heap::default();
    let pair = swept_writable_pair(&mut heap);
    heap.set_cdr(pair, Value::Fixnum(3));
}

#[test]
#[should_panic(expected = "swept slot")]
fn reading_a_swept_vector_panics() {
    let mut heap = Heap::default();
    let vector = swept_vector(&mut heap);
    let _ = heap.vector(vector);
}

#[test]
#[should_panic(expected = "swept slot")]
fn writing_a_swept_vector_panics() {
    let mut heap = Heap::default();
    let vector = swept_writable_vector(&mut heap);
    heap.vector_set(vector, 0, Value::Fixnum(3));
}

#[test]
#[should_panic(expected = "swept slot")]
fn reading_a_stale_pair_handle_panics_after_its_slot_is_reused() {
    let mut heap = Heap::default();
    let stale = swept_pair(&mut heap);
    let fresh = heap.alloc_pair(Value::Fixnum(3), Value::Fixnum(4));
    assert_ne!(stale, fresh);
    let _ = heap.car(stale);
}

#[test]
#[should_panic(expected = "swept slot")]
fn writing_a_stale_pair_handle_panics_after_its_slot_is_reused() {
    let mut heap = Heap::default();
    let stale = swept_writable_pair(&mut heap);
    let fresh = heap.alloc_pair(Value::Fixnum(3), Value::Fixnum(4));
    assert_ne!(stale, writable(&heap, fresh));
    heap.set_car(stale, Value::Fixnum(5));
}

#[test]
#[should_panic(expected = "swept slot")]
fn reading_a_stale_vector_handle_panics_after_its_slot_is_reused() {
    let mut heap = Heap::default();
    let stale = swept_vector(&mut heap);
    let fresh = fixnum_vector(&mut heap, &[3, 4]);
    assert_ne!(stale, fresh);
    let _ = heap.vector(stale);
}

#[test]
#[should_panic(expected = "swept slot")]
fn writing_a_stale_vector_handle_panics_after_its_slot_is_reused() {
    let mut heap = Heap::default();
    let stale = swept_writable_vector(&mut heap);
    let fresh = fixnum_vector(&mut heap, &[3, 4]);
    assert_ne!(stale, writable(&heap, fresh));
    heap.vector_set(stale, 0, Value::Fixnum(5));
}

/// A heap whose first pair and first object sit in the same slots, with the
/// same generations, as those of every other new heap.
fn heap_with_one_of_each() -> Heap {
    let mut heap = Heap::default();
    heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    fixnum_vector(&mut heap, &[1]);
    heap
}

#[test]
#[should_panic(expected = "another heap")]
fn reading_a_pair_from_another_heap_panics() {
    let mut first = Heap::default();
    let pair = first.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    let _ = heap_with_one_of_each().car(pair);
}

#[test]
#[should_panic(expected = "another heap")]
fn writing_a_pair_from_another_heap_panics() {
    let mut first = Heap::default();
    let pair = first.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    heap_with_one_of_each().set_cdr(writable(&first, pair), Value::Fixnum(3));
}

#[test]
#[should_panic(expected = "another heap")]
fn reading_a_vector_from_another_heap_panics() {
    let mut first = Heap::default();
    let vector = fixnum_vector(&mut first, &[1]);
    let _ = heap_with_one_of_each().vector(vector);
}

#[test]
#[should_panic(expected = "another heap")]
fn writing_a_vector_from_another_heap_panics() {
    let mut first = Heap::default();
    let vector = fixnum_vector(&mut first, &[1]);
    heap_with_one_of_each().vector_set(writable(&first, vector), 0, Value::Fixnum(3));
}

#[test]
#[should_panic(expected = "another heap")]
fn reading_a_string_from_another_heap_panics() {
    let mut first = Heap::default();
    let string = first.alloc_string("a".to_owned());
    let _ = heap_with_one_of_each().string(string);
}

#[test]
#[should_panic(expected = "another heap")]
fn reading_a_bytevector_from_another_heap_panics() {
    let mut first = Heap::default();
    let bytevector = first.alloc_bytevector(vec![1]);
    let _ = heap_with_one_of_each().bytevector(bytevector);
}
