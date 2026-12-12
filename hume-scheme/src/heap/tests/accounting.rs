//! The bytes the heap counts, and storage it refuses.

use super::*;

#[test]
fn variable_is_sixteen_bytes() {
    assert_eq!(mem::size_of::<Variable>(), 16);
}

#[test]
fn allocation_counts_slot_and_payload_bytes() {
    let mut heap = Heap::default();
    let mut counted = 0;
    // The bytes allocated since the last call.
    let mut added = |heap: &Heap| {
        let added = heap.live_bytes - counted;
        counted = heap.live_bytes;
        added
    };

    heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
    assert_eq!(added(&heap), mem::size_of::<Slot<PairSlot>>());
    heap.alloc_string("0123456789".to_owned());
    assert_eq!(added(&heap), mem::size_of::<Slot<Text>>() + 10);
    fixnum_vector(&mut heap, &[1, 2, 3]);
    assert_eq!(added(&heap), mem::size_of::<Slot<Box<[Value]>>>() + 3 * 16);
    heap.alloc_bytevector(vec![1, 2, 3, 4]);
    assert_eq!(added(&heap), mem::size_of::<Slot<Box<[u8]>>>() + 4);
    heap.alloc_closure(
        code_with(Vec::new()),
        Box::new([
            Variable::Value(Value::Fixnum(1)),
            Variable::Value(Value::Fixnum(2)),
        ]),
    );
    assert_eq!(added(&heap), mem::size_of::<Slot<ClosureSlot>>() + 2 * 16);
    heap.alloc_variable_box(Some(Value::Fixnum(1)));
    assert_eq!(added(&heap), mem::size_of::<Slot<Option<Value>>>());
    native(&mut heap, "f");
    assert_eq!(added(&heap), mem::size_of::<Slot<NativeCode>>());
    let name = heap.intern("t");
    let record_type = heap.alloc_record_type(name);
    assert_eq!(added(&heap), mem::size_of::<Slot<Symbol>>());
    heap.alloc_record(record_type, Box::new([Value::Fixnum(1), Value::Fixnum(2)]));
    assert_eq!(added(&heap), mem::size_of::<Slot<RecordSlot>>() + 2 * 16);
    let name = heap.intern("make");
    heap.alloc_native_slot(NativeCode::Record {
        name,
        procedure: RecordProcedure {
            record_type,
            op: RecordOp::Construct {
                fields: 2,
                arguments: Box::new([1, 0]),
            },
        },
    });
    assert_eq!(
        added(&heap),
        mem::size_of::<Slot<NativeCode>>() + 2 * mem::size_of::<usize>()
    );

    heap.collect([]);
    assert_eq!(heap.live_bytes, 0);
}

#[test]
fn repeat_and_pair_reservation_refuse_storage_they_cannot_have() {
    let spare = Spare::default();
    assert!(Text::repeat(&spare, 'a', 1 << 62).is_err());
    let text = Text::repeat(&spare, 'λ', 3).expect("three characters fit");
    assert_eq!(text.view().to_str(), "λλλ");
    assert_eq!(text.capacity_bytes(), sized(3 * 2));

    let mut heap = Heap::default();
    let before = heap.census();
    assert_eq!(heap.try_reserve_pairs(1 << 62), Err(OutOfMemory));
    assert_eq!(heap.census(), before);
    assert_eq!(heap.try_reserve_pairs(3), Ok(()));
    assert_eq!(heap.census(), before);
    assert_eq!(heap.live_bytes, 0);
}

#[test]
fn vector_copy_and_fill_keep_live_bytes() {
    let mut heap = Heap::default();
    let to = fixnum_vector(&mut heap, &[1, 2, 3, 4, 5]);
    let from = fixnum_vector(&mut heap, &[10, 20, 30]);
    let target = writable(&heap, to);
    let live_bytes = heap.live_bytes;

    heap.vector_copy(target, 1, from, 0..3);
    assert_eq!(fixnums(&heap, to), [1, 10, 20, 30, 5]);
    assert_eq!(fixnums(&heap, from), [10, 20, 30]);
    heap.vector_copy(target, 1, to, 0..3);
    assert_eq!(fixnums(&heap, to), [1, 1, 10, 20, 5]);
    heap.vector_copy(target, 0, to, 2..5);
    assert_eq!(fixnums(&heap, to), [10, 20, 5, 20, 5]);
    heap.vector_copy(target, 4, from, 1..1);
    assert_eq!(fixnums(&heap, to), [10, 20, 5, 20, 5]);
    assert_eq!(heap.live_bytes, live_bytes);

    heap.vector_fill(target, 1..3, Value::Fixnum(0));
    assert_eq!(fixnums(&heap, to), [10, 0, 0, 20, 5]);
    heap.vector_fill(target, 5..5, Value::Fixnum(7));
    assert_eq!(fixnums(&heap, to), [10, 0, 0, 20, 5]);
    assert_eq!(heap.live_bytes, live_bytes);
}

#[test]
fn bytevector_writes_keep_live_bytes() {
    let mut heap = Heap::default();
    let to = heap.alloc_bytevector(vec![1, 2, 3, 4, 5]);
    let from = heap.alloc_bytevector(vec![10, 20, 30]);
    let target = writable(&heap, to);
    let live_bytes = heap.live_bytes;

    heap.bytevector_put(target.handle(), 4, 255)
        .expect("a bytevector that is no constant takes a byte below its end");
    assert_eq!(heap.bytevector(to), [1, 2, 3, 4, 255]);
    heap.bytevector_copy(target, 1, from, 0..3);
    assert_eq!(heap.bytevector(to), [1, 10, 20, 30, 255]);
    assert_eq!(heap.bytevector(from), [10, 20, 30]);
    heap.bytevector_copy(target, 1, to, 0..3);
    assert_eq!(heap.bytevector(to), [1, 1, 10, 20, 255]);
    heap.bytevector_copy(target, 0, to, 2..5);
    assert_eq!(heap.bytevector(to), [10, 20, 255, 20, 255]);
    heap.bytevector_copy(target, 5, from, 1..1);
    assert_eq!(heap.bytevector(to), [10, 20, 255, 20, 255]);
    assert_eq!(heap.live_bytes, live_bytes);
}
