//! When a collection runs and how much storage it keeps.

use super::*;

#[test]
fn needs_collection_follows_the_floor_whatever_the_live_size() {
    assert!(!Heap::default().needs_collection());
    for (allocated, needed) in [(COLLECTION_FLOOR - 1, false), (COLLECTION_FLOOR, true)] {
        let mut heap = Heap::default();
        string_of_bytes(&mut heap, allocated);
        assert_eq!(heap.needs_collection(), needed, "{allocated} bytes");
    }

    const LIVE: usize = 4 * COLLECTION_FLOOR;
    for (since, needed) in [(COLLECTION_FLOOR - 1, false), (COLLECTION_FLOOR, true)] {
        let mut heap = Heap::default();
        let live = string_of_bytes(&mut heap, LIVE);
        let _root = heap.root(Value::String(live));
        string_of_bytes(&mut heap, 100);
        heap.collect([]);
        assert_eq!(heap.kept(), LIVE);
        assert!(!heap.needs_collection());

        string_of_bytes(&mut heap, since);
        assert_eq!(heap.live_bytes - heap.kept(), since);
        assert_eq!(heap.needs_collection(), needed, "{since} bytes since");
    }
}

/// A full collection visits every slot, free or not, so after a spike the
/// bytes young collections keep before the next one grow with the slots it
/// will sweep.
#[test]
fn a_full_collection_waits_in_proportion_to_the_slots_it_sweeps() {
    const SPIKE: usize = 2_000_000;
    let mut heap = Heap::default();
    for _ in 1..SPIKE {
        heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    }
    // The last pair keeps every slot below it in the arena.
    let top = heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    let _top = heap.root(Value::Pair(top));
    heap.collect([]);
    assert_eq!(heap.live_bytes, Heap::PAIR_BYTES);
    let swept_bytes = SPIKE * Heap::PAIR_BYTES;
    assert!(swept_bytes / 8 > COLLECTION_FLOOR);

    let mut chunks = Vec::new();
    let young = loop {
        let chunk = string_of_bytes(&mut heap, COLLECTION_FLOOR / 4);
        chunks.push(heap.root(Value::String(chunk)));
        match heap.due() {
            None => {}
            Some(Collection::Young) => heap.collect_as(Collection::Young, []),
            Some(Collection::Full) => break heap.kept() - Heap::PAIR_BYTES,
        }
    };
    assert!(
        young >= swept_bytes / 8,
        "{young} bytes kept by young collections before a sweep of {swept_bytes}"
    );
}

#[test]
fn a_spike_released_by_a_collection_leaves_its_tail_free() {
    const SPIKE: usize = 1_000_000;
    const KEPT: usize = 10;
    const COLLECTIONS: usize = 20;
    let mut heap = Heap::default();
    for _ in 1..SPIKE {
        heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    }
    let top = heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    let top = heap.root(Value::Pair(top));
    heap.collect([]);
    // Allocated once the spike is swept, these take its lowest slots.
    let kept: Vec<Rooted> = (0..KEPT)
        .map(|_| {
            let pair = heap.alloc_pair(Value::Fixnum(1), Value::EmptyList);
            heap.root(Value::Pair(pair))
        })
        .collect();
    drop(top);
    heap.collect([]);
    assert_eq!(heap.census().pairs.slots, KEPT);
    // The storage goes back once collections that find few slots have
    // decayed the arena's high-water mark.
    let given_back = (0..COLLECTIONS).any(|_| {
        heap.collect([]);
        heap.pairs.slots.capacity() < SPIKE / 4
    });
    assert!(given_back, "{} slots kept", heap.pairs.slots.capacity());
    drop(kept);
}

/// A collection keeps the storage an arena may need before the next one, so
/// a heap whose size swings between collections does not regrow it.
#[test]
fn an_arena_keeps_the_storage_the_next_collection_allows() {
    const SPIKE: usize = 1_000_000;
    let mut heap = Heap::default();
    let first = heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    let _first = heap.root(Value::Pair(first));
    for _ in 1..SPIKE {
        heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    }
    heap.collect([]);
    let capacity = heap.pairs.slots.capacity();
    while !heap.needs_collection() {
        heap.alloc_pair(Value::Fixnum(0), Value::EmptyList);
    }
    assert_eq!(heap.pairs.slots.capacity(), capacity);
}

/// A released slot that regrows starts above every generation it held, so
/// a handle to any object it held still panics.
#[test]
#[should_panic(expected = "swept slot")]
fn a_released_slot_regrows_above_every_generation_it_held() {
    let mut heap = Heap::default();
    let first = swept_pair(&mut heap);
    swept_pair(&mut heap);
    let fresh = heap.alloc_pair(Value::Fixnum(3), Value::Fixnum(4));
    assert_ne!(first, fresh);
    let _ = heap.car(first);
}

#[test]
fn trailing_free_locations_are_released() {
    let mut heap = Heap::default();
    let before = heap.locations().slots();
    for n in 0..100 {
        let name = heap.intern(&format!("x{n}"));
        heap.locations_mut().mint(name);
    }
    heap.collect([]);
    assert_eq!(heap.locations().slots(), before);
}

#[test]
fn collect_marks_the_roots_passed_in() {
    let mut heap = Heap::default();
    let object = singleton(&mut heap, Value::Fixnum(1));
    singleton(&mut heap, Value::Fixnum(2));

    heap.collect([HeapRef::from(object)]);
    assert_eq!(heap.census().pairs.live, 1);
    assert_eq!(as_fixnum(heap.car(object)), 1);
}
