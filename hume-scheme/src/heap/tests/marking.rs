//! What a collection marks, reclaims and reuses.

use super::*;

#[test]
fn collect_keeps_rooted_objects_at_their_handles() {
    const UNROOTED_BEFORE: i64 = 3;
    const UNROOTED_AFTER: i64 = 2;
    const FREED: i64 = UNROOTED_BEFORE + UNROOTED_AFTER;
    let mut heap = Heap::default();
    for n in 0..UNROOTED_BEFORE {
        heap.alloc_pair(Value::Fixnum(n), Value::EmptyList);
        fixnum_vector(&mut heap, &[n]);
    }
    let elements = fixnum_vector(&mut heap, &[7, 8]);
    let pair = heap.alloc_pair(Value::Vector(elements), Value::Fixnum(9));
    let _root = heap.root(Value::Pair(pair));
    for n in 0..UNROOTED_AFTER {
        heap.alloc_pair(Value::Fixnum(n), Value::EmptyList);
        fixnum_vector(&mut heap, &[n]);
    }

    heap.collect([]);
    for n in 100..100 + FREED {
        heap.alloc_pair(Value::Fixnum(n), Value::Fixnum(n));
        fixnum_vector(&mut heap, &[n, n]);
    }

    assert_eq!(as_vector(heap.car(pair)), elements);
    assert_eq!(as_fixnum(heap.cdr(pair)), 9);
    assert_eq!(fixnums(&heap, elements), [7, 8]);
    let census = heap.census();
    assert_eq!(census.pairs.live, 1 + FREED as usize);
    assert_eq!(census.vectors.live, 1 + FREED as usize);
}

#[test]
fn swept_pair_slots_are_reused_before_the_arena_grows() {
    const N: i64 = 8;
    let mut heap = Heap::default();
    for n in 0..N {
        heap.alloc_pair(Value::Fixnum(n), Value::EmptyList);
    }
    // The pair above them keeps their slots in the arena.
    let top = heap.alloc_pair(Value::Fixnum(N), Value::EmptyList);
    let _top = heap.root(Value::Pair(top));
    heap.collect([]);
    let slots = heap.census().pairs.slots;

    for n in 0..N {
        heap.alloc_pair(Value::Fixnum(n), Value::EmptyList);
    }
    assert_eq!(heap.census().pairs.slots, slots);
    heap.alloc_pair(Value::Fixnum(N), Value::EmptyList);
    assert_eq!(heap.census().pairs.slots, slots + 1);
}

#[test]
fn swept_vector_slots_are_reused_before_the_arena_grows() {
    const N: i64 = 8;
    let mut heap = Heap::default();
    for n in 0..N {
        fixnum_vector(&mut heap, &[n]);
    }
    // The vector above them keeps their slots in the arena.
    let top = fixnum_vector(&mut heap, &[N]);
    let _top = heap.root(Value::Vector(top));
    heap.collect([]);
    let slots = heap.census().vectors.slots;

    for n in 0..N {
        fixnum_vector(&mut heap, &[n]);
    }
    assert_eq!(heap.census().vectors.slots, slots);
    fixnum_vector(&mut heap, &[N]);
    assert_eq!(heap.census().vectors.slots, slots + 1);
}

#[test]
fn repeated_collections_free_each_slot_once() {
    const N: i64 = 6;
    let mut heap = Heap::default();
    for n in 0..N {
        heap.alloc_pair(Value::Fixnum(n), Value::Fixnum(n));
        fixnum_vector(&mut heap, &[n]);
    }
    // The objects above them keep their slots in the arenas.
    let top_pair = heap.alloc_pair(Value::Fixnum(N), Value::Fixnum(N));
    let top_vector = fixnum_vector(&mut heap, &[N]);
    let _tops = [
        heap.root(Value::Pair(top_pair)),
        heap.root(Value::Vector(top_vector)),
    ];
    heap.collect([]);
    heap.census();
    heap.collect([]);
    let before = heap.census();

    let fresh = 100..=100 + N;
    let pairs: Vec<PairHandle> = fresh
        .clone()
        .map(|n| heap.alloc_pair(Value::Fixnum(n), Value::Fixnum(-n)))
        .collect();
    let vectors: Vec<VectorHandle> = fresh
        .clone()
        .map(|n| fixnum_vector(&mut heap, &[n]))
        .collect();

    assert_pairwise_distinct(&pairs);
    assert_pairwise_distinct(&vectors);
    for (n, &pair) in fresh.clone().zip(&pairs) {
        assert_eq!(as_fixnum(heap.car(pair)), n);
        assert_eq!(as_fixnum(heap.cdr(pair)), -n);
    }
    for (n, &vector) in fresh.zip(&vectors) {
        assert_eq!(fixnums(&heap, vector), [n]);
    }
    let after = heap.census();
    assert_eq!(after.pairs.slots, before.pairs.slots + 1);
    assert_eq!(after.vectors.slots, before.vectors.slots + 1);
}

#[test]
fn collect_reclaims_unreachable_data_and_cycles() {
    const UNREACHABLE_PAIRS: usize = 4;
    const UNREACHABLE_VECTORS: usize = 2;
    let mut heap = Heap::default();
    let kept = heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    let _root = heap.root(Value::Pair(kept));

    heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    heap.alloc_pair(Value::Fixnum(3), Value::EmptyList);
    cycle(&mut heap, &[Value::Fixnum(4)]);
    fixnum_vector(&mut heap, &[5]);
    let cycle_vector = heap.alloc_vector(vec![Value::Unspecified]);
    let cycle_pair = heap.alloc_pair(Value::Vector(cycle_vector), Value::EmptyList);
    heap.store_element(writable(&heap, cycle_vector), 0, Value::Pair(cycle_pair));
    let allocated = heap.census();

    heap.collect([]);
    let after = heap.census();
    assert_eq!(after.pairs.live, allocated.pairs.live - UNREACHABLE_PAIRS);
    assert_eq!(
        after.vectors.live,
        allocated.vectors.live - UNREACHABLE_VECTORS
    );
}

#[test]
fn strings_and_bytevectors_read_back() {
    let mut heap = Heap::default();
    let ascii = heap.alloc_string("abc".to_owned());
    let wide = heap.alloc_string("aλb".to_owned());
    let bytes = heap.alloc_bytevector(vec![0, 255, 7]);

    assert_eq!(heap.string(ascii).to_str(), "abc");
    assert_eq!(heap.string(wide).to_str(), "aλb");
    assert!(heap.string(ascii).is_ascii());
    assert!(!heap.string(wide).is_ascii());
    assert_eq!(heap.string(ascii).char_count(), 3);
    assert_eq!(heap.string(wide).char_count(), 3);
    assert_eq!(heap.bytevector(bytes), [0, 255, 7]);
}

#[test]
fn collect_keeps_rooted_strings_and_bytevectors_and_sweeps_the_rest() {
    let mut heap = Heap::default();
    let kept_string = heap.alloc_string("kept".to_owned());
    let kept_bytes = heap.alloc_bytevector(vec![1, 2, 3]);
    let list = lists::from_slice(
        &mut heap,
        &[Value::String(kept_string), Value::Bytevector(kept_bytes)],
    );
    let _root = heap.root(list);
    heap.alloc_string("dropped".to_owned());
    heap.alloc_bytevector(vec![9]);

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.strings.live, 1);
    assert_eq!(census.bytevectors.live, 1);
    assert_eq!(heap.string(kept_string).to_str(), "kept");
    assert_eq!(heap.bytevector(kept_bytes), [1, 2, 3]);
}

#[test]
fn natives_are_marked_from_roots_and_swept_otherwise() {
    let mut heap = Heap::default();
    let kept = native(&mut heap, "kept");
    native(&mut heap, "dropped");
    let _root = heap.root(Value::Native(kept));
    assert_eq!(heap.census().natives.live, 2);

    heap.collect([]);
    assert_eq!(heap.census().natives.live, 1);
    assert_eq!(
        heap.native(kept).name().map(|name| heap.symbol_name(name)),
        Some("kept")
    );
}

#[test]
fn a_rooted_parameter_keeps_its_value_and_converter_and_an_unreachable_one_is_swept() {
    let mut heap = Heap::default();
    let value = heap.alloc_string("value".to_owned());
    let converter = native(&mut heap, "converter");
    let kept = heap.alloc_parameter(Value::String(value), Some(Value::Native(converter)));
    let dropped = heap.alloc_string("dropped".to_owned());
    heap.alloc_parameter(Value::String(dropped), None);
    let _root = heap.root(Value::Native(kept));
    assert_eq!(heap.census().natives.live, 3);

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.natives.live, 2);
    assert_eq!(census.strings.live, 1);
    assert!(heap.native(kept).name().is_none());
    let NativeCode::Carried(Carried::Parameter {
        value: kept_value,
        converter: Some(Value::Native(kept_converter)),
    }) = *heap.native(kept)
    else {
        panic!("the parameter keeps its value and converter");
    };
    assert!(matches!(kept_value, Value::String(string) if string == value));
    assert_eq!(heap.string(value).to_str(), "value");
    assert_eq!(kept_converter, converter);
}

#[test]
#[should_panic(expected = "swept slot")]
fn a_swept_native_panics() {
    let mut heap = Heap::default();
    let dropped = native(&mut heap, "dropped");
    heap.collect([]);
    heap.native(dropped);
}

#[test]
fn collect_keeps_a_rooted_list_and_the_vectors_it_reaches() {
    let mut heap = Heap::default();
    let nested = fixnum_vector(&mut heap, &[30]);
    let elements = [
        fixnum_vector(&mut heap, &[10]),
        fixnum_vector(&mut heap, &[20, 21]),
        heap.alloc_vector(vec![Value::Vector(nested)]),
    ];
    let list = lists::from_slice(&mut heap, &elements.map(Value::Vector));
    let _root = heap.root(list);
    heap.alloc_pair(Value::Fixnum(99), Value::EmptyList);
    fixnum_vector(&mut heap, &[99]);

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.pairs.live, elements.len());
    assert_eq!(census.vectors.live, elements.len() + 1);

    let mut read = Vec::new();
    let mut cursor = list;
    while let Value::Pair(pair) = cursor {
        read.push(as_vector(heap.car(pair)));
        cursor = heap.cdr(pair);
    }
    assert!(matches!(cursor, Value::EmptyList));
    assert_eq!(read, elements);
    assert_eq!(fixnums(&heap, elements[0]), [10]);
    assert_eq!(fixnums(&heap, elements[1]), [20, 21]);
    let [inner] = heap.vector(elements[2]) else {
        panic!("expected one element");
    };
    assert_eq!(as_vector(*inner), nested);
    assert_eq!(fixnums(&heap, nested), [30]);
}

#[test]
fn rooted_cycles_survive_repeated_collections() {
    let mut heap = Heap::default();
    let ring = [0, 1, 2].map(|n| heap.alloc_pair(Value::Fixnum(n), Value::EmptyList));
    for (at, &pair) in ring.iter().enumerate() {
        heap.store_cdr(
            writable(&heap, pair),
            Value::Pair(ring[(at + 1) % ring.len()]),
        );
    }
    let _ring_root = heap.root(Value::Pair(ring[0]));
    let vector = heap.alloc_vector(vec![Value::Unspecified, Value::Fixnum(7)]);
    let pair = heap.alloc_pair(Value::Vector(vector), Value::Fixnum(8));
    heap.store_element(writable(&heap, vector), 0, Value::Pair(pair));
    let _cycle_root = heap.root(Value::Pair(pair));

    heap.collect([]);
    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.pairs.live, ring.len() + 1);
    assert_eq!(census.vectors.live, 1);

    let mut cursor = ring[0];
    for (n, &member) in (0..).zip(&ring) {
        assert_eq!(cursor, member);
        assert_eq!(as_fixnum(heap.car(cursor)), n);
        cursor = as_pair(heap.cdr(cursor));
    }
    assert_eq!(cursor, ring[0]);
    assert_eq!(as_vector(heap.car(pair)), vector);
    assert_eq!(as_fixnum(heap.cdr(pair)), 8);
    let [first, second] = heap.vector(vector) else {
        panic!("expected two elements");
    };
    assert_eq!(as_pair(*first), pair);
    assert_eq!(as_fixnum(*second), 7);
}

#[test]
fn collect_marks_a_million_pair_list() {
    let mut heap = Heap::default();
    let list = lists::from_slice(&mut heap, &vec![Value::Fixnum(0); MILLION]);
    let _root = heap.root(list);

    heap.collect([]);
    assert_eq!(heap.census().pairs.live, MILLION);
    assert_eq!(heap.stats.mark_peak, 1);
}

#[test]
fn collect_marks_a_million_pair_car_chain() {
    let mut heap = Heap::default();
    let chain = car_chain(&mut heap, MILLION);
    let _root = heap.root(chain);

    heap.collect([]);
    assert_eq!(heap.census().pairs.live, MILLION);
    assert_eq!(heap.stats.mark_peak, 1);
}

#[test]
fn collect_marks_a_million_vector_chain() {
    let mut heap = Heap::default();
    let chain = vector_chain(&mut heap, MILLION);
    let _root = heap.root(chain);

    heap.collect([]);
    assert_eq!(heap.census().vectors.live, MILLION);
    assert_eq!(heap.stats.mark_peak, 1);
}

/// The longest the marking worklist gets while a collection keeps a rooted
/// chain of `length` records, each the one field of the record before it.
fn record_chain_mark_peak(length: usize) -> usize {
    let mut heap = Heap::default();
    let name = heap.intern("link");
    let record_type = heap.alloc_record_type(name);
    let chain = (0..length).fold(Value::EmptyList, |next, _| {
        Value::Record(heap.alloc_record(record_type, Box::new([next])))
    });
    let _root = heap.root(chain);

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.records.live, length);
    assert_eq!(census.record_types.live, 1);
    heap.stats.mark_peak
}

/// An error object whose message is a new string of `message` and whose
/// irritants are a new list of `irritants`.
fn error_object(heap: &mut Heap, message: &str, irritants: &[Value]) -> ErrorObjectHandle {
    let message = Value::String(heap.alloc_string(message.to_owned()));
    let irritants = lists::from_slice(heap, irritants);
    heap.alloc_error_object(ErrorKind::Other, message, irritants)
}

#[test]
fn a_rooted_error_object_keeps_its_fields_and_an_unreachable_one_is_swept() {
    let mut heap = Heap::default();
    let element = heap.alloc_string("element".to_owned());
    let kept = error_object(
        &mut heap,
        "kept",
        &[Value::Fixnum(1), Value::String(element)],
    );
    error_object(&mut heap, "dropped", &[Value::Fixnum(2)]);
    let _root = heap.root(Value::ErrorObject(kept));

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.error_objects.live, 1);
    assert_eq!(census.strings.live, 2);
    assert_eq!(census.pairs.live, 2);
    let kept = heap.error_object(kept);
    let Value::String(message) = kept.message else {
        panic!("the message is {:?}", kept.message);
    };
    assert_eq!(heap.string(message).to_str(), "kept");
    let first = as_pair(kept.irritants);
    assert_eq!(as_fixnum(heap.car(first)), 1);
    let second = as_pair(heap.cdr(first));
    assert!(matches!(heap.car(second), Value::String(string) if string == element));
    assert_eq!(heap.string(element).to_str(), "element");
    assert!(matches!(heap.cdr(second), Value::EmptyList));
}

#[test]
fn a_rooted_comparator_keeps_its_procedures_and_an_unreachable_one_is_swept() {
    for collection in [Collection::Full, Collection::Young] {
        let mut heap = Heap::default();
        let old = comparator(&mut heap, true);
        let _old = heap.root(Value::Comparator(old));
        heap.collect([]);
        let young = comparator(&mut heap, false);
        let _young = heap.root(Value::Comparator(young));
        comparator(&mut heap, false);
        assert_eq!(heap.census().comparators.live, 3);
        assert_eq!(heap.census().strings.live, 12);

        heap.collect_as(collection, []);
        let census = heap.census();
        assert_eq!(census.comparators.live, 2, "{collection:?}");
        assert_eq!(census.strings.live, 8, "{collection:?}");
        for (comparator, ordered) in [(old, true), (young, false)] {
            let slot = heap.comparator(comparator);
            assert_eq!(slot.ordered, ordered);
            let ComparatorKind::Made(procedures) = slot.kind else {
                panic!("a made comparator");
            };
            let texts = [
                procedures.type_test,
                procedures.equality,
                procedures.ordering,
                procedures.hash,
            ]
            .map(|value| {
                let Value::String(string) = value else {
                    panic!("a procedure stand-in is {value:?}");
                };
                heap.string(string).to_str().into_owned()
            });
            assert_eq!(texts, ["type-test", "equality", "ordering", "hash"]);
        }
    }
}

#[test]
fn a_promise_keeps_its_state_and_an_unreachable_one_is_swept() {
    let mut heap = Heap::default();
    let thunk = heap.alloc_string("thunk".to_owned());
    let value = heap.alloc_string("value".to_owned());
    let delayed = heap.alloc_promise(PromiseState::Delay(Value::String(thunk)));
    let forced = heap.alloc_promise(PromiseState::Forced(Value::String(value)));
    heap.alloc_promise(PromiseState::DelayForce(Value::Fixnum(1)));
    let _delayed = heap.root(Value::Promise(delayed));
    let _forced = heap.root(Value::Promise(forced));

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.promises.live, 2);
    assert_eq!(census.promise_states.live, 2);
    assert_eq!(census.strings.live, 2);
    assert!(matches!(
        heap.promise_state(delayed),
        PromiseState::Delay(Value::String(string)) if string == thunk
    ));
    assert!(matches!(
        heap.promise_state(forced),
        PromiseState::Forced(Value::String(string)) if string == value
    ));
}

#[test]
fn an_updated_promise_shares_its_state_with_the_promise_it_took_it_from() {
    let mut heap = Heap::default();
    let old = heap.alloc_promise(PromiseState::DelayForce(Value::Fixnum(1)));
    let new = heap.alloc_promise(PromiseState::Delay(Value::Fixnum(2)));
    heap.promise_update(old, new);
    assert!(matches!(
        heap.promise_state(old),
        PromiseState::Delay(Value::Fixnum(2))
    ));

    heap.set_promise_state(new, PromiseState::Forced(Value::Fixnum(3)));
    assert!(matches!(
        heap.promise_state(old),
        PromiseState::Forced(Value::Fixnum(3))
    ));

    let _new = heap.root(Value::Promise(new));
    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.promises.live, 1);
    assert_eq!(census.promise_states.live, 1);
    assert!(matches!(
        heap.promise_state(new),
        PromiseState::Forced(Value::Fixnum(3))
    ));
}

#[test]
fn a_rooted_record_type_survives_alone() {
    let mut heap = Heap::default();
    let name = heap.intern("<pare>");
    let record_type = heap.alloc_record_type(name);
    let root = heap.root(Value::RecordType(record_type));

    heap.collect([]);
    assert_eq!(heap.census().record_types.live, 1);
    assert_eq!(heap.record_type_name(record_type), name);

    drop(root);
    heap.collect([]);
    assert_eq!(heap.census().record_types.live, 0);
}

#[test]
fn collect_marks_a_million_record_chain() {
    assert_eq!(
        record_chain_mark_peak(MILLION),
        record_chain_mark_peak(1000)
    );
}

#[test]
fn collect_keeps_the_worklist_constant_on_a_list_of_vectors() {
    let mut heap = Heap::default();
    let vectors: Vec<Value> = (0..MILLION)
        .map(|_| Value::Vector(fixnum_vector(&mut heap, &[0])))
        .collect();
    let list = lists::from_slice(&mut heap, &vectors);
    let _root = heap.root(list);

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.pairs.live, MILLION);
    assert_eq!(census.vectors.live, MILLION);
    assert_eq!(heap.stats.mark_peak, 2);
}

#[test]
fn allocation_never_collects_unrooted_values() {
    const COUNT: i64 = 5_000;
    let mut heap = Heap::default();
    let objects: Vec<(i64, PairHandle, VectorHandle)> = (0..COUNT)
        .map(|n| {
            let pair = heap.alloc_pair(Value::Fixnum(n), Value::Fixnum(-n));
            (n, pair, fixnum_vector(&mut heap, &[n]))
        })
        .collect();

    for (n, pair, vector) in objects {
        assert_eq!(as_fixnum(heap.car(pair)), n);
        assert_eq!(as_fixnum(heap.cdr(pair)), -n);
        assert_eq!(fixnums(&heap, vector), [n]);
    }
}

#[test]
fn allocating_past_the_live_heap_keeps_every_object() {
    const COUNT: i64 = 1_000;
    let mut heap = Heap::default();
    let kept = heap.alloc_pair(Value::Fixnum(-1), Value::EmptyList);
    let _root = heap.root(Value::Pair(kept));
    heap.collect([]);

    let objects: Vec<(i64, PairHandle, VectorHandle)> = (0..COUNT)
        .map(|n| {
            let pair = heap.alloc_pair(Value::Fixnum(n), Value::EmptyList);
            (n, pair, fixnum_vector(&mut heap, &[n]))
        })
        .collect();

    let census = heap.census();
    assert_eq!(census.pairs.live, COUNT as usize + 1);
    assert_eq!(census.vectors.live, COUNT as usize);
    assert_eq!(as_fixnum(heap.car(kept)), -1);
    for (n, pair, vector) in objects {
        assert_eq!(as_fixnum(heap.car(pair)), n);
        assert_eq!(fixnums(&heap, vector), [n]);
    }
}

#[test]
fn closures_mark_their_captures_and_unit_constants() {
    let mut heap = Heap::default();
    let captured = singleton(&mut heap, Value::Fixnum(1));
    let boxed = singleton(&mut heap, Value::Fixnum(2));
    let constant = singleton(&mut heap, Value::Fixnum(3));
    let unreachable = singleton(&mut heap, Value::Fixnum(4));
    let variable_box = heap.alloc_variable_box(Some(Value::Pair(boxed)));
    let kept = heap.alloc_closure(
        code_with(vec![Value::Pair(constant)]),
        Box::new([
            Variable::Value(Value::Pair(captured)),
            Variable::Boxed(variable_box),
        ]),
    );
    let swept_variable_box = heap.alloc_variable_box(Some(Value::Pair(unreachable)));
    heap.alloc_closure(
        code_with(Vec::new()),
        Box::new([Variable::Boxed(swept_variable_box)]),
    );
    let _root = heap.root(Value::Closure(kept));

    heap.collect([]);
    let census = heap.census();
    assert_eq!(census.closures.live, 1);
    assert_eq!(census.boxes.live, 1);
    assert_eq!(census.pairs.live, 3);
    for (pair, n) in [(captured, 1), (boxed, 2), (constant, 3)] {
        assert_eq!(as_fixnum(heap.car(pair)), n);
    }
    assert!(
        matches!(heap.variable_box_value(variable_box), Some(Value::Pair(pair)) if pair == boxed)
    );
}

#[test]
fn two_closures_of_one_unit_mark_its_constants_once() {
    let mut heap = Heap::default();
    let constant = singleton(&mut heap, Value::Fixnum(1));
    let shared = code_with(vec![Value::Pair(constant)]);
    let closures = [
        heap.alloc_closure(shared.clone(), Box::new([])),
        heap.alloc_closure(shared, Box::new([])),
        heap.alloc_closure(code_with(Vec::new()), Box::new([])),
    ];
    let _roots = closures.map(|closure| heap.root(Value::Closure(closure)));

    heap.collect([]);
    assert_eq!(heap.stats.units_marked, 2);
    assert_eq!(heap.census().closures.live, 3);
}

#[test]
fn set_variable_box_replaces_its_value() {
    let mut heap = Heap::default();
    let variable_box = heap.alloc_variable_box(Some(Value::Fixnum(1)));
    heap.set_variable_box(variable_box, Value::Fixnum(2));
    assert!(matches!(
        heap.variable_box_value(variable_box),
        Some(Value::Fixnum(2))
    ));
    assert_eq!(as_fixnum(Variable::Boxed(variable_box).get(&heap)), 2);
    assert_eq!(as_fixnum(Variable::Value(Value::Fixnum(3)).get(&heap)), 3);
}

#[test]
fn an_unassigned_variable_has_no_value_until_set() {
    let mut heap = Heap::default();
    let variable_box = heap.alloc_variable_box(None);
    assert!(Variable::Boxed(variable_box).assigned(&heap).is_none());
    assert!(Variable::Unassigned.assigned(&heap).is_none());
    assert!(HeapRef::of_variable(Variable::Unassigned).is_none());
    heap.set_variable_box(variable_box, Value::Fixnum(4));
    assert!(matches!(
        Variable::Boxed(variable_box).assigned(&heap),
        Some(Value::Fixnum(4))
    ));
}

#[test]
fn environments_are_swept_when_unreachable() {
    let mut heap = Heap::default();
    let kept = heap.alloc_environment(Environment::standard([]));
    heap.alloc_environment(Environment::standard([]));
    let _root = heap.root(Value::Environment(kept));
    heap.collect([]);
    assert_eq!(heap.census().environments.live, 1);
}

/// An environment of `heap` that binds `name` to a new location holding a
/// new pair, with that location.
fn environment_with_a_pair(heap: &mut Heap, name: Symbol) -> (EnvironmentHandle, GlobalSlot) {
    let slot = heap.locations_mut().mint(name);
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    heap.locations_mut().assign(slot, Value::Pair(pair));
    let environment = heap.alloc_environment(Environment::standard([(name, slot)]));
    (environment, slot)
}

#[test]
fn a_location_lives_while_an_environment_or_a_unit_names_it() {
    let mut heap = Heap::default();
    let name = heap.intern("x");
    let (locations, pairs) = (heap.locations().live(), heap.census().pairs.live);

    environment_with_a_pair(&mut heap, name);
    heap.collect([]);
    assert_eq!(heap.locations().live(), locations);
    assert_eq!(heap.census().pairs.live, pairs);

    let (environment, slot) = environment_with_a_pair(&mut heap, name);
    let root = heap.root(Value::Environment(environment));
    heap.collect([]);
    assert_eq!(heap.locations().live(), locations + 1);
    assert_eq!(heap.census().pairs.live, pairs + 1);

    let unit = form_unit(
        Vec::new(),
        vec![
            Instr::Global {
                dst: Reg::new(0),
                slot,
            },
            Instr::Return { src: Reg::new(0) },
        ],
        1,
        Vec::new(),
    );
    let closure = heap.alloc_form(unit);
    let held = heap.root(Value::Closure(closure));
    drop(root);
    heap.collect([]);
    assert_eq!(heap.census().environments.live, 0);
    assert_eq!(heap.locations().live(), locations + 1);
    assert_eq!(heap.census().pairs.live, pairs + 1);

    drop(held);
    heap.collect([]);
    assert_eq!(heap.locations().live(), locations);
    assert_eq!(heap.census().pairs.live, pairs);
}

#[test]
fn a_freed_location_slot_is_minted_again_unbound() {
    let mut heap = Heap::default();
    let name = heap.intern("x");
    let freed = heap.locations_mut().mint(name);
    heap.locations_mut().assign(freed, Value::Fixnum(1));
    // An environment that names a location above it keeps its slot in the
    // table.
    let name = heap.intern("top");
    let (environment, _) = environment_with_a_pair(&mut heap, name);
    let _environment = heap.root(Value::Environment(environment));
    heap.collect([]);
    let slots = heap.locations().slots();
    let name = heap.intern("y");
    let minted = heap.locations_mut().mint(name);
    assert_eq!(heap.locations().slots(), slots);
    assert_eq!(minted, freed);
    assert!(heap.locations().get(minted).is_none());
}

#[test]
fn a_freed_constant_location_slot_is_minted_again_not_constant() {
    let mut heap = Heap::default();
    let name = heap.intern("x");
    let freed = heap.locations_mut().constant(name, Value::Fixnum(1));
    assert!(heap.locations().is_constant(freed));
    // An environment that names a location above it keeps its slot in the
    // table.
    let name = heap.intern("top");
    let (environment, _) = environment_with_a_pair(&mut heap, name);
    let _environment = heap.root(Value::Environment(environment));
    heap.collect([]);
    let name = heap.intern("y");
    let minted = heap.locations_mut().mint(name);
    assert_eq!(minted, freed);
    assert!(!heap.locations().is_constant(minted));
}

#[test]
fn an_environment_keeps_the_environments_it_imports_from_alive() {
    let mut heap = Heap::default();
    let name = heap.intern("x");
    let census = heap.census();
    let locations = heap.locations().live();
    let pair = heap.alloc_pair(Value::Fixnum(1), Value::Fixnum(2));
    let slot = heap.locations_mut().bound(name, Value::Pair(pair));
    let exporter = Environment::provided([(name, slot)], []);
    let export = exporter.export(name, heap.locations()).expect("x is bound");
    let exporter = heap.alloc_environment(exporter);
    let mut importer = Environment::open();
    importer
        .import_all(exporter, [(name, export)])
        .expect("one import binds a name once");
    let importer = heap.alloc_environment(importer);
    let _importer = heap.root(Value::Environment(importer));
    heap.collect([]);
    assert_eq!(
        heap.census().environments.live,
        census.environments.live + 2
    );
    assert_eq!(heap.locations().live(), locations + 1);
    assert_eq!(heap.census().pairs.live, census.pairs.live + 1);
    assert_eq!(as_fixnum(heap.car(pair)), 1);
}

#[test]
fn imported_locations_are_marked_through_their_exporter() {
    let (mut heap, mut top) = top_level();
    let minted = heap.locations().live();
    let standard = heap.standard();
    let base = library(&mut heap, &mut top, "(scheme base)");
    let exporter = base.environment();
    let exports: Vec<_> = base
        .exports()
        .map(|(name, export)| (name, export.clone()))
        .collect();
    let mut attempts = Vec::new();
    for importers in [1, 20] {
        let roots: Vec<Rooted> = (0..importers)
            .map(|_| {
                let mut importer = Environment::open();
                importer
                    .import_all(exporter, exports.iter().cloned())
                    .expect("one library binds a name once");
                let importer = heap.alloc_environment(importer);
                heap.root(Value::Environment(importer))
            })
            .collect();
        heap.collect(top.roots().collect::<Vec<_>>());
        let marked = heap.locations().stats.mark_attempts;
        assert_eq!(marked, heap.locations().live(), "{importers} importers");
        attempts.push(marked);
        drop(roots);
    }
    assert_eq!(attempts[0], attempts[1]);

    heap.collect(top.roots().collect::<Vec<_>>());
    assert_eq!(heap.locations().live(), minted);
    let mut held = heap.environment(standard).locations().peekable();
    assert!(held.peek().is_some());
    assert!(held.all(|slot| heap.locations().get(slot).is_some()));
}
