//! Spare storage a dead object leaves for the next one.

use super::*;

#[test]
fn a_dead_strings_storage_serves_the_next_string_of_its_size() {
    for collection in [Collection::Young, Collection::Full] {
        for (dead, next) in [
            ("twenty characters...", "seventeen of them"),
            ("λλλλλλλλλλ", "€€€€€€€€€€€€€€€€"),
            (
                "\u{1F700}\u{1F701}\u{1F702}\u{1F703}\u{1F704}",
                "\u{1F705}\u{1F706}\u{1F707}\u{1F708}\u{1F709}\u{1F70A}\u{1F70B}\u{1F70C}",
            ),
        ] {
            let mut heap = Heap::default();
            let first = heap.alloc_str(dead);
            let storage = heap.strings.get(first.0).capacity_bytes();
            assert_eq!(storage, 32, "{dead}");
            assert_eq!(heap.spare_storage_bytes(), 0);

            heap.collect_as(collection, []);
            assert_eq!(heap.live_bytes, 0, "spare storage is no live byte");
            assert_eq!(heap.spare_storage_bytes(), 32, "{dead}");

            let second = heap.alloc_str(next);
            assert_eq!(heap.spare_storage_bytes(), 0, "{next}");
            assert_eq!(heap.string(second).to_str(), next);
            assert_eq!(heap.live_bytes, mem::size_of::<Slot<Text>>() + 32);
        }
    }
}

#[test]
fn spare_storage_serves_only_its_width_and_its_size() {
    let mut heap = Heap::default();
    heap.alloc_str("twenty characters...");
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 32);

    let _roots = [
        "λλλλλλλλλλ",
        "a string of more than thirty-two characters",
        "sixteen or fewer",
    ]
    .map(|text| {
        let string = heap.alloc_str(text);
        assert_eq!(heap.spare_storage_bytes(), 32, "{text}");
        assert_eq!(heap.string(string).to_str(), text);
        heap.root(Value::String(string))
    });

    let taker = heap.alloc_str("thirty-two characters, the most.");
    assert_eq!(heap.spare_storage_bytes(), 0);
    assert_eq!(
        heap.string(taker).to_str(),
        "thirty-two characters, the most."
    );
}

#[test]
fn storage_a_caller_handed_over_serves_a_string_it_holds() {
    let mut heap = Heap::default();
    heap.alloc_string("twenty characters...".to_owned());
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 20);

    let string = heap.alloc_str("sixteen or fewer");
    assert_eq!(heap.spare_storage_bytes(), 0);
    assert_eq!(heap.string(string).to_str(), "sixteen or fewer");
    assert_eq!(heap.live_bytes, mem::size_of::<Slot<Text>>() + 20);
}

#[test]
fn a_collection_drops_the_spare_storage_the_one_before_left() {
    for collection in [Collection::Young, Collection::Full] {
        let mut heap = Heap::default();
        heap.alloc_str("twenty characters...");
        heap.collect_as(Collection::Young, []);
        assert_eq!(heap.spare_storage_bytes(), 32);
        heap.collect_as(collection, []);
        assert_eq!(heap.spare_storage_bytes(), 0);
    }
}

#[test]
fn spare_storage_stays_within_the_collection_floor() {
    const STORAGE: usize = 4 << 10;
    let mut heap = Heap::default();
    let text = "a".repeat(STORAGE);
    let strings = COLLECTION_FLOOR / STORAGE + 100;
    for _ in 0..strings {
        heap.alloc_str(&text);
    }
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.live_bytes, 0);
    let kept = COLLECTION_FLOOR / (mem::size_of::<String>() + STORAGE);
    assert_eq!(heap.spare_storage_bytes(), kept * STORAGE);
}

#[test]
fn spare_storage_of_small_payloads_stays_within_the_collection_floor() {
    // What one kept bytevector takes: its list entry and its allocation.
    const KEPT: usize = mem::size_of::<Box<[u8]>>() + 16;
    let mut heap = Heap::default();
    for _ in 0..COLLECTION_FLOOR / KEPT + 100 {
        heap.alloc_bytevector(vec![7]);
    }
    heap.collect_as(Collection::Full, []);
    assert_eq!(heap.live_bytes, 0);
    assert_eq!(heap.spare_storage_bytes(), COLLECTION_FLOOR / KEPT);
}

#[test]
fn a_collection_that_frees_nothing_gives_the_lists_storage_back() {
    const VECTORS: usize = 1000;
    let mut heap = Heap::default();
    for _ in 0..VECTORS {
        fixnum_vector(&mut heap, &[1]);
    }
    heap.collect_as(Collection::Young, []);
    assert!(heap.spare.list_bytes() >= VECTORS * mem::size_of::<Box<[Value]>>());
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare.list_bytes(), 0);
}

#[test]
fn storage_past_the_largest_class_is_not_kept() {
    const STORAGE: usize = (4 << 10) + 17;
    let mut heap = Heap::default();
    let string = heap.alloc_str(&"a".repeat(STORAGE));
    assert_eq!(
        heap.strings.get(string.0).capacity_bytes(),
        STORAGE,
        "storage of its exact size"
    );
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 0);
}

#[test]
fn a_dead_vectors_storage_serves_the_next_elements_of_its_count() {
    const BYTES: usize = 3 * mem::size_of::<Value>();
    for collection in [Collection::Young, Collection::Full] {
        let mut heap = Heap::default();
        fixnum_vector(&mut heap, &[1, 2, 3]);
        heap.collect_as(collection, []);
        assert_eq!(heap.live_bytes, 0, "spare storage is no live byte");
        assert_eq!(heap.spare_storage_bytes(), BYTES);

        let longer = heap
            .spare()
            .repeated(Value::Fixnum(7), 4)
            .expect("four elements fit");
        assert_eq!(longer.len(), 4);
        assert_eq!(
            heap.spare_storage_bytes(),
            BYTES,
            "another count takes none"
        );

        let filled = heap
            .spare()
            .repeated(Value::Fixnum(7), 3)
            .expect("three elements fit");
        assert_eq!(heap.spare_storage_bytes(), 0);
        let vector = heap.vector_of(filled);
        assert_eq!(fixnums(&heap, vector), [7, 7, 7]);
        assert_eq!(
            heap.live_bytes,
            mem::size_of::<Slot<Box<[Value]>>>() + BYTES
        );
    }
}

#[test]
fn every_way_of_filling_spare_elements_replaces_each_of_them() {
    let source = [4, 5, 6].map(Value::Fixnum);
    type Fill = fn(&Spare, &[Value]) -> Box<[Value]>;
    let fills: [Fill; 3] = [
        |spare, source| spare.copied(source),
        |spare, source| spare.collected(source.iter().copied()),
        |spare, source| {
            spare
                .concatenated(
                    [&source[..1], &source[1..]]
                        .into_iter()
                        .map(Ok::<_, OutOfMemory>),
                )
                .expect("three elements fit")
        },
    ];
    for (way, fill) in fills.into_iter().enumerate() {
        let mut heap = Heap::default();
        fixnum_vector(&mut heap, &[1, 2, 3]);
        heap.collect_as(Collection::Young, []);
        let elements = fill(heap.spare(), &source);
        assert_eq!(heap.spare_storage_bytes(), 0, "way {way}");
        let vector = heap.vector_of(elements);
        assert_eq!(fixnums(&heap, vector), [4, 5, 6], "way {way}");
    }
}

#[test]
fn a_dead_records_fields_serve_a_vector_of_their_count() {
    let mut heap = Heap::default();
    let name = heap.intern("point");
    let record_type = heap.alloc_record_type(name);
    heap.alloc_record(record_type, Box::new([Value::Fixnum(1), Value::Fixnum(2)]));
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 2 * mem::size_of::<Value>());

    let elements = heap.spare().copied(&[3, 4].map(Value::Fixnum));
    assert_eq!(heap.spare_storage_bytes(), 0);
    let vector = heap.vector_of(elements);
    assert_eq!(fixnums(&heap, vector), [3, 4]);
}

#[test]
fn a_dead_bytevectors_storage_serves_the_next_bytes_of_its_count() {
    let mut heap = Heap::default();
    heap.alloc_bytevector(b"hello".to_vec());
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 5);

    let bytes = heap.spare().copied(b"world");
    assert_eq!(heap.spare_storage_bytes(), 0);
    let bytevector = heap.bytevector_of(bytes);
    assert_eq!(heap.bytevector(bytevector), b"world");
    assert_eq!(heap.live_bytes, mem::size_of::<Slot<Box<[u8]>>>() + 5);
}

#[test]
fn elements_past_the_largest_class_are_not_kept() {
    let mut heap = Heap::default();
    fixnum_vector(&mut heap, &[0; 257]);
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.spare_storage_bytes(), 0);
}

#[test]
fn a_dead_closures_captures_serve_the_next_closure_of_their_count() {
    const BYTES: usize = 2 * mem::size_of::<Variable>();
    let mut heap = Heap::default();
    let unit = form_unit(
        Vec::new(),
        vec![Instr::Return { src: Reg::new(0) }],
        1,
        Vec::new(),
    );
    let code = CodeRef {
        unit,
        index: CodeIndex::new(0),
    };
    heap.alloc_closure(
        code.clone(),
        Box::new([Variable::Value(Value::Fixnum(1)), Variable::Unassigned]),
    );
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.live_bytes, 0);
    assert_eq!(heap.spare_storage_bytes(), BYTES);

    let captures = heap.spare().collected(
        [2, 3]
            .into_iter()
            .map(|n| Variable::Value(Value::Fixnum(n))),
    );
    assert_eq!(heap.spare_storage_bytes(), 0);
    let closure = heap.alloc_closure(code, captures);
    let held: Vec<i64> = heap
        .closure(closure)
        .captures
        .iter()
        .map(|variable| as_fixnum(variable.get(&heap)))
        .collect();
    assert_eq!(held, [2, 3]);
    assert_eq!(heap.live_bytes, Heap::CLOSURE_BYTES + BYTES);
}

#[test]
fn a_splice_replaces_a_range_of_the_elements() {
    let spare = Spare::default();
    assert_eq!(*spare.spliced(b"abcd", 1..2, b"xy"), *b"axycd");
    assert_eq!(*spare.spliced(b"abcd", 2..2, b"x"), *b"abxcd");
    assert_eq!(*spare.spliced(b"abcd", 4..4, b"x"), *b"abcdx");
    assert_eq!(*spare.spliced(b"abcd", 0..1, b""), *b"bcd");
    assert_eq!(*spare.spliced(b"abcd", 0..4, b""), *b"");
}

#[test]
fn a_dead_trie_nodes_children_serve_the_next_node_of_their_count() {
    const BYTES: usize = 2 * mem::size_of::<Child>();
    let single = |hash: u32| Child::Single {
        hash,
        entry: Entry {
            key: Value::Fixnum(i64::from(hash)),
            value: Value::Bool(true),
        },
    };
    let hashes = |children: &[Child]| -> Vec<u32> {
        children
            .iter()
            .map(|child| match child {
                Child::Single { hash, .. } => *hash,
                _ => panic!("a single entry"),
            })
            .collect()
    };
    let mut heap = Heap::default();
    heap.alloc_trie_node(TrieNode {
        count: 2,
        bitmap: 0b11,
        children: Box::new([single(0), single(1)]),
    });
    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.live_bytes, 0);
    assert_eq!(heap.spare_storage_bytes(), BYTES);

    let children = heap.spare().spliced(&[single(2)], 1..1, &[single(3)]);
    assert_eq!(heap.spare_storage_bytes(), 0);
    assert_eq!(hashes(&children), [2, 3]);
    let node = heap.alloc_trie_node(TrieNode {
        count: 2,
        bitmap: 0b1100,
        children,
    });
    assert_eq!(hashes(&heap.trie_node(node).children), [2, 3]);
    assert_eq!(heap.live_bytes, mem::size_of::<Slot<TrieNode>>() + BYTES);
}

#[test]
fn a_dead_error_objects_backtrace_storage_serves_the_next_backtrace_of_its_size() {
    let mut heap = Heap::default();
    let dead = heap.alloc_error_object(ErrorKind::Other, Value::Unspecified, Value::EmptyList);
    let mut raised = heap.backtrace_room(2);
    raised.push(crate::testing::at(Some(0..1)));
    heap.record_raise(dead, raised);
    let storage = 2 * mem::size_of::<Location>();
    assert_eq!(
        heap.live_bytes,
        mem::size_of::<Slot<ErrorObjectSlot>>() + storage
    );

    heap.collect_as(Collection::Young, []);
    assert_eq!(heap.live_bytes, 0);
    assert_eq!(heap.spare_storage_bytes(), storage);

    let next = heap.backtrace_room(2);
    assert_eq!(heap.spare_storage_bytes(), 0);
    assert!(next.is_empty(), "the dead object's entries are dropped");
    assert_eq!(next.capacity(), 2);
}
