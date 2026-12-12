//! Young collections and the old objects written to.

use super::*;

#[test]
fn a_write_to_an_old_object_notes_it_once() {
    let mut heap = Heap::default();
    let old = heap.cons(Value::Fixnum(1), Value::Fixnum(2));
    let old_string = heap.alloc_string("ab".to_owned());
    let _roots = [
        heap.root(Value::Pair(old)),
        heap.root(Value::String(old_string)),
    ];
    heap.collect([]);
    let young = heap.cons(Value::Fixnum(3), Value::Fixnum(4));

    heap.store_car(writable(&heap, young), Value::Fixnum(5));
    assert_eq!(heap.pairs.reclaim.written_list(), []);
    heap.store_car(writable(&heap, old), Value::Pair(young));
    heap.store_cdr(writable(&heap, old), Value::Pair(young));
    assert_eq!(heap.pairs.reclaim.written_list(), [old.0.index]);
    // A string holds no value, so a write to it has nothing to note.
    heap.string_push(writable(&heap, old_string), 'c');
    assert_eq!(heap.strings.reclaim.written_list(), []);

    heap.collect([]);
    assert_eq!(heap.pairs.reclaim.written_list(), []);
}

#[test]
fn spending_an_old_mapping_or_hashmap_notes_nothing() {
    let mut heap = Heap::default();
    let comparator = comparator(&mut heap, true);
    let mapping = heap.alloc_mapping(MappingSlot {
        comparator,
        root: None,
        spent: false,
    });
    let hashmap = heap.alloc_hashmap_slot(HashedSlot {
        comparator,
        root: None,
        spent: false,
    });
    let _roots = [
        heap.root(Value::Mapping(mapping)),
        heap.root(Value::Hashmap(hashmap)),
    ];
    heap.collect([]);

    heap.spend_mapping(mapping);
    heap.spend_hashmap(hashmap);
    assert!(heap.mapping(mapping).spent);
    assert!(heap.hashmap(hashmap).spent);
    assert_eq!(heap.mappings.reclaim.written_list(), []);
    assert_eq!(heap.hashed.reclaim.written_list(), []);
}

#[test]
fn a_young_object_a_patch_or_a_shared_promise_stores_survives_a_young_collection() {
    let mut heap = Heap::default();
    let unit = form_unit(
        Vec::new(),
        vec![Instr::Return { src: Reg::new(0) }],
        1,
        Vec::new(),
    );
    let closure = heap.alloc_closure(
        CodeRef {
            unit,
            index: CodeIndex::new(0),
        },
        Box::new([Variable::Unassigned]),
    );
    let promise = heap.alloc_promise(PromiseState::Forced(Value::Fixnum(0)));
    let _roots = [
        heap.root(Value::Closure(closure)),
        heap.root(Value::Promise(promise)),
    ];
    heap.collect([]);

    let patched = heap.cons(Value::Fixnum(1), Value::EmptyList);
    heap.patch_capture(closure, CaptureIndex::new(0), Value::Pair(patched));
    let shared = heap.cons(Value::Fixnum(2), Value::EmptyList);
    let forced = heap.alloc_promise(PromiseState::Forced(Value::Pair(shared)));
    heap.promise_update(promise, forced);
    heap.collect_as(Collection::Young, []);

    // A swept pair would panic on its read.
    let Variable::Value(Value::Pair(captured)) = heap.closure(closure).captures[0] else {
        panic!("the capture holds the pair");
    };
    assert_eq!(as_fixnum(heap.car(captured)), 1);
    let PromiseState::Forced(Value::Pair(value)) = heap.promise_state(promise) else {
        panic!("the promise holds the pair");
    };
    assert_eq!(as_fixnum(heap.car(value)), 2);
}
