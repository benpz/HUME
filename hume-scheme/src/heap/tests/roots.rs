//! Rooting values and the heap each object belongs to.

use super::*;

#[test]
fn rooted_reads_its_value_through_the_root_table() {
    let mut heap = Heap::default();
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    let root = heap.root(Value::Pair(pair));
    assert_eq!(as_pair(heap.rooted(&root)), pair);

    heap.collect([]);
    assert_eq!(as_pair(heap.rooted(&root)), pair);
    let clone = root.clone();
    assert_eq!(as_pair(heap.rooted(&clone)), pair);
}

#[test]
#[should_panic(expected = "another heap")]
fn rooted_from_another_heap_panics() {
    let mut first = Heap::default();
    let mut second = Heap::default();
    let pair = first.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    let foreign = first.root(Value::Pair(pair));
    let pair = second.alloc_pair(Value::Fixnum(2), Value::EmptyList);
    let _own = second.root(Value::Pair(pair));
    let _ = second.rooted(&foreign);
}

#[test]
fn a_value_no_heap_owns_is_rooted_without_an_entry() {
    let mut heap = Heap::default();
    let other = Heap::default();
    for value in [
        Value::Fixnum(1),
        Value::Flonum(0.5),
        Value::Char('λ'),
        Value::Bool(false),
        Value::EmptyList,
        Value::Unspecified,
        Value::Eof,
    ] {
        let root = heap.root(value);
        assert_eq!(root_entries(&heap), 0, "{value:?}");
        assert!(eqv(other.rooted(&root), value), "{value:?}");
    }
    let symbol = heap.intern("s");
    let _root = heap.root(Value::Symbol(symbol));
    assert_eq!(root_entries(&heap), 1);
}

#[test]
fn a_heap_takes_the_symbols_of_its_own_table_alone() {
    let foreign = Heap::default().intern("s");
    let writes: [fn(&mut Heap, Value); 7] = [
        |heap, value| drop(heap.root(value)),
        |heap, value| {
            heap.alloc_pair(value, Value::EmptyList);
        },
        |heap, value| {
            heap.alloc_pair(Value::EmptyList, value);
        },
        |heap, value| {
            let pair = heap.alloc_pair(Value::EmptyList, Value::EmptyList);
            heap.set_car(writable(heap, pair), value);
        },
        |heap, value| {
            let pair = heap.alloc_pair(Value::EmptyList, Value::EmptyList);
            heap.set_cdr(writable(heap, pair), value);
        },
        |heap, value| {
            heap.alloc_vector(vec![Value::Fixnum(1), value]);
        },
        |heap, value| {
            let vector = heap.alloc_vector(vec![Value::Fixnum(1)]);
            heap.vector_set(writable(heap, vector), 0, value);
        },
    ];
    for (at, write) in writes.into_iter().enumerate() {
        for named_by in [Value::Symbol, Value::Keyword] {
            let mut heap = Heap::default();
            assert_eq!(
                panic_message(|| write(&mut heap, named_by(foreign))),
                "symbol given to a heap whose symbol table did not intern it",
                "write {at}"
            );
            let own = named_by(heap.intern("s"));
            write(&mut heap, own);
            write(&mut heap, named_by(Symbol::QUOTE));
        }
    }
}

#[test]
fn a_heap_takes_the_objects_of_its_own_alone() {
    let mut other = Heap::default();
    let foreign = Value::Pair(other.alloc_pair(Value::Fixnum(1), Value::EmptyList));
    let writes: [fn(&mut Heap, Value); 6] = [
        |heap, value| {
            heap.alloc_pair(value, Value::EmptyList);
        },
        |heap, value| {
            heap.alloc_pair(Value::EmptyList, value);
        },
        |heap, value| {
            let pair = heap.alloc_pair(Value::EmptyList, Value::EmptyList);
            heap.set_car(writable(heap, pair), value);
        },
        |heap, value| {
            let pair = heap.alloc_pair(Value::EmptyList, Value::EmptyList);
            heap.set_cdr(writable(heap, pair), value);
        },
        |heap, value| {
            heap.alloc_vector(vec![Value::Fixnum(1), value]);
        },
        |heap, value| {
            let vector = heap.alloc_vector(vec![Value::Fixnum(1)]);
            heap.vector_set(writable(heap, vector), 0, value);
        },
    ];
    for (at, write) in writes.into_iter().enumerate() {
        let mut heap = Heap::default();
        assert_eq!(
            panic_message(|| write(&mut heap, foreign)),
            "access through a handle from another heap",
            "write {at}"
        );
        let own = Value::Pair(heap.alloc_pair(Value::Fixnum(1), Value::EmptyList));
        write(&mut heap, own);
    }
}

#[test]
#[should_panic(expected = "from another heap")]
fn rooting_an_object_of_another_heap_panics() {
    let mut first = Heap::default();
    let pair = first.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    let _ = Heap::default().root(Value::Pair(pair));
}

#[test]
#[should_panic(expected = "swept slot")]
fn rooting_a_swept_object_panics() {
    let mut heap = Heap::default();
    let kept = heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    let _kept = heap.root(Value::Pair(kept));
    let swept = heap.alloc_pair(Value::Fixnum(2), Value::EmptyList);
    heap.collect([]);
    let _ = heap.root(Value::Pair(swept));
}

#[test]
fn freed_root_entries_are_reused() {
    let mut heap = Heap::default();
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    drop(heap.root(Value::Pair(pair)));
    heap.collect([]);
    heap.census();
    let entries = root_entries(&heap);

    let pair = heap.alloc_pair(Value::Fixnum(2), Value::EmptyList);
    let _root = heap.root(Value::Pair(pair));
    assert_eq!(root_entries(&heap), entries);
}

/// How many entries the root table holds, live or free.
fn root_entries(heap: &Heap) -> usize {
    heap.roots.borrow().entries.len()
}

#[test]
fn dropping_a_root_frees_its_entry_without_a_collection() {
    let mut heap = Heap::default();
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    for _ in 0..1_000 {
        drop(heap.root(Value::Pair(pair)));
    }
    assert_eq!(root_entries(&heap), 1);
}

#[test]
fn root_is_released_when_its_last_clone_drops() {
    let mut heap = Heap::default();
    let tail = heap.alloc_pair(Value::Fixnum(3), Value::EmptyList);
    let b = heap.root(Value::Pair(tail));
    let middle = heap.alloc_pair(Value::Fixnum(2), Value::Pair(tail));
    let head = heap.alloc_pair(Value::Fixnum(1), Value::Pair(middle));
    let a = heap.root(Value::Pair(head));
    let a_clone = a.clone();
    let before = heap.census();

    drop(a);
    heap.collect([]);
    assert_eq!(heap.census().pairs.live, before.pairs.live);

    drop(a_clone);
    heap.collect([]);
    assert_eq!(heap.census().pairs.live, before.pairs.live - 2);
    assert_eq!(as_pair(heap.rooted(&b)), tail);
    assert_eq!(as_fixnum(heap.car(tail)), 3);
}
