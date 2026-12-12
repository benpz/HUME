//! Freezing literals and the immutable flag.

use super::*;

#[test]
fn freeze_marks_pairs_through_pairs_and_vectors() {
    let mut heap = Heap::default();
    let inner = singleton(&mut heap, Value::Fixnum(1));
    let vector = heap.alloc_vector(vec![Value::Pair(inner)]);
    let tail = singleton(&mut heap, Value::Vector(vector));
    let head = heap.alloc_pair(Value::Fixnum(0), Value::Pair(tail));
    let circular = as_pair(cycle(&mut heap, &[Value::Fixnum(2)]));
    let later = singleton(&mut heap, Value::Fixnum(3));
    assert!(
        ![inner, tail, head, circular, later]
            .map(|pair| heap.is_immutable(pair.into()))
            .contains(&true)
    );

    heap.freeze(Value::Pair(head));
    heap.freeze(Value::Pair(circular));
    let marked = [inner, tail, head, circular].map(|pair| heap.is_immutable(pair.into()));
    assert_eq!(marked, [true; 4]);
    assert!(!heap.is_immutable(later.into()));
    let after = singleton(&mut heap, Value::Fixnum(4));
    assert!(!heap.is_immutable(after.into()));
}

#[test]
fn freeze_marks_strings_and_bytevectors() {
    let mut heap = Heap::default();
    let string = heap.alloc_string("a".to_owned());
    let listed = heap.alloc_string("b".to_owned());
    let bytevector = heap.alloc_bytevector(vec![1]);
    let held = heap.alloc_bytevector(vec![2]);
    let list = singleton(&mut heap, Value::String(listed));
    let vector = heap.alloc_vector(vec![Value::Bytevector(held)]);
    let objects = [
        HeapRef::from(string),
        listed.into(),
        bytevector.into(),
        held.into(),
    ];
    assert_eq!(objects.map(|object| heap.is_immutable(object)), [false; 4]);

    for value in [
        Value::String(string),
        Value::Bytevector(bytevector),
        Value::Pair(list),
        Value::Vector(vector),
    ] {
        heap.freeze(value);
    }
    assert_eq!(objects.map(|object| heap.is_immutable(object)), [true; 4]);
}

#[test]
fn literal_strings_and_bytevectors_are_marked() {
    let mut interpreter = Interpreter::new();
    for source in ["\"abc\"", "'\"abc\"", "#u8(1 2)", "'#u8(1 2)"] {
        let value = eval(&mut interpreter, source);
        let object = HeapRef::of(value).expect("a string or bytevector is an object");
        assert!(interpreter.heap().is_immutable(object), "{source}");
    }
}

#[test]
fn a_reused_slot_starts_mutable() {
    let mut heap = Heap::default();
    let frozen = singleton(&mut heap, Value::Fixnum(1));
    heap.freeze(Value::Pair(frozen));
    assert!(heap.is_immutable(frozen.into()));
    let index = frozen.0.index;
    let slots = heap.census().pairs.slots;

    heap.collect([]);
    let reused = singleton(&mut heap, Value::Fixnum(2));
    assert_eq!(reused.0.index, index);
    assert_eq!(heap.census().pairs.slots, slots);
    assert!(!heap.is_immutable(reused.into()));
}

#[test]
fn the_immutable_flag_adds_no_bytes() {
    assert_eq!(Heap::PAIR_BYTES, 8 + 2 * mem::size_of::<Value>());
}

#[test]
fn freeze_enters_an_object_once() {
    let mut heap = Heap::default();
    let items = [Value::Fixnum(0); 1000];
    let list = lists::from_slice(&mut heap, &items);

    heap.freeze(list);
    assert_eq!(heap.stats.freeze_steps, 1000);
    heap.freeze(list);
    assert_eq!(heap.stats.freeze_steps, 1000);
}
