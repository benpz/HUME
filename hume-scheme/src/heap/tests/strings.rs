//! String width, length and storage.

use super::*;

/// The width a string is stored at.
fn width(heap: &Heap, string: StringHandle) -> &'static str {
    heap.string(string).storage_width()
}

/// Asserts that `live_bytes` is the string's slot and its storage's
/// capacity, and that the string reads as `text`.
fn assert_string_exact(heap: &Heap, string: StringHandle, text: &str) {
    assert_eq!(heap.string(string).to_str(), text);
    assert_eq!(
        heap.string(string).char_count(),
        text.chars().count(),
        "{text}"
    );
    assert_eq!(heap.string(string).is_ascii(), text.is_ascii(), "{text}");
    assert_eq!(
        heap.live_bytes,
        mem::size_of::<Slot<Text>>() + heap.strings.get(string.0).capacity_bytes(),
        "{text}"
    );
}

#[test]
fn new_strings_start_at_the_narrowest_width() {
    let mut heap = Heap::default();
    for (text, expected) in [
        ("", "ascii"),
        ("abc", "ascii"),
        ("a\u{7F}", "ascii"),
        ("a\u{80}", "bmp"),
        ("aλ€", "bmp"),
        ("a\u{FFFF}", "bmp"),
        ("a\u{10000}", "wide"),
        ("λ\u{1F700}", "wide"),
    ] {
        let string = heap.alloc_string(text.to_owned());
        assert_eq!(width(&heap, string), expected, "{text:?}");
        assert_eq!(heap.string(string).to_str(), text);
        let built = heap.alloc_text(Text::from_chars(heap.spare(), text.chars()));
        assert_eq!(width(&heap, built), expected, "{text:?} from characters");
        assert_eq!(heap.string(built).to_str(), text);
        let storage = heap.strings.get(built.0).capacity_bytes();
        let unit = match expected {
            "ascii" => 1,
            "bmp" => 2,
            _ => 4,
        };
        assert_eq!(
            storage,
            sized(text.chars().count() * unit),
            "{text:?} has the storage of its size class"
        );
    }
}

#[test]
fn string_writes_keep_length_ascii_and_live_bytes_exact() {
    let mut heap = Heap::default();
    let string = heap.alloc_string("abc".to_owned());
    assert_string_exact(&heap, string, "abc");
    let written = writable(&heap, string);

    heap.string_put(written.handle(), 1, 'λ')
        .expect("a string that is no constant takes a character below its end");
    assert_string_exact(&heap, string, "aλc");
    assert_eq!(width(&heap, string), "bmp");
    heap.string_put(written.handle(), 1, '\u{1F700}')
        .expect("a string that is no constant takes a character below its end");
    assert_string_exact(&heap, string, "a\u{1F700}c");
    assert_eq!(width(&heap, string), "wide");
    heap.string_put(written.handle(), 1, 'a')
        .expect("a string that is no constant takes a character below its end");
    assert_string_exact(&heap, string, "aac");
    assert_eq!(width(&heap, string), "wide", "a string never narrows");
    heap.string_fill(written, 0..3, 'x');
    assert_string_exact(&heap, string, "xxx");
    heap.string_put(written.handle(), 1, 'y')
        .expect("a string that is no constant takes a character below its end");
    heap.string_put(written.handle(), 2, 'z')
        .expect("a string that is no constant takes a character below its end");
    assert_string_exact(&heap, string, "xyz");

    for c in "λ€\u{1F700}d".chars() {
        heap.string_push(writable(&heap, string), c);
    }
    assert_string_exact(&heap, string, "xyzλ€\u{1F700}d");
    heap.string_shrink(writable(&heap, string));
    assert_string_exact(&heap, string, "xyzλ€\u{1F700}d");
    assert_eq!(heap.strings.get(string.0).capacity_bytes(), 7 * 4);

    heap.collect([]);
    assert_eq!(heap.live_bytes, 0);
}

#[test]
fn ascii_writes_into_an_ascii_string_keep_its_storage() {
    let mut heap = Heap::default();
    let string = heap.alloc_string("abcdef".to_owned());
    let ascii_source = heap.alloc_string("xyz".to_owned());
    let bmp_held_ascii = heap.alloc_string("λ".to_owned());
    heap.string_put(bmp_held_ascii, 0, 'w')
        .expect("a string that is no constant takes a character below its end");
    let written = writable(&heap, string);
    let assert_ascii = |heap: &Heap, expected: &str| {
        assert_eq!(heap.string(string).to_str(), expected);
        assert_eq!(width(heap, string), "ascii", "{expected}");
        assert_eq!(heap.strings.get(string.0).capacity_bytes(), 6, "{expected}");
    };

    heap.string_put(written.handle(), 1, 'q')
        .expect("a string that is no constant takes a character below its end");
    assert_ascii(&heap, "aqcdef");
    heap.string_fill(written, 2..5, 'r');
    assert_ascii(&heap, "aqrrrf");
    heap.string_fill(written, 3..3, 's');
    assert_ascii(&heap, "aqrrrf");
    heap.string_copy(written, 3, ascii_source, 0..3);
    assert_ascii(&heap, "aqrxyz");
    heap.string_copy(written, 0, bmp_held_ascii, 0..1);
    assert_ascii(&heap, "wqrxyz");
}

#[test]
fn string_push_widens_and_appends() {
    let mut heap = Heap::default();
    let string = heap.alloc_string(String::new());
    for (c, expected_width, expected) in [
        ('a', "ascii", "a"),
        ('λ', "bmp", "aλ"),
        ('b', "bmp", "aλb"),
        ('\u{1F700}', "wide", "aλb\u{1F700}"),
        ('c', "wide", "aλb\u{1F700}c"),
    ] {
        heap.string_push(writable(&heap, string), c);
        assert_eq!(width(&heap, string), expected_width, "{c:?}");
        assert_string_exact(&heap, string, expected);
    }
}

#[test]
fn string_reverse_keeps_the_width_and_the_storage() {
    for (text, expected_width, expected) in [
        ("", "ascii", ""),
        ("abc", "ascii", "cba"),
        ("aλb", "bmp", "bλa"),
        ("a\u{1F700}bc", "wide", "cb\u{1F700}a"),
    ] {
        let mut heap = Heap::default();
        let string = heap.alloc_string(text.to_owned());
        let before = heap.string_spare_bytes(string);
        heap.string_reverse(writable(&heap, string));
        assert_eq!(width(&heap, string), expected_width, "{text:?}");
        assert_string_exact(&heap, string, expected);
        assert_eq!(heap.string_spare_bytes(string), before, "{text:?}");
    }
}

#[test]
fn a_string_widens_once_per_width() {
    let mut heap = Heap::default();
    let n = 100;
    let string = heap.alloc_string("a".repeat(n));
    let string = writable(&heap, string);
    let widened = |heap: &mut Heap, at: usize, c: char| {
        let before = probes::taken(Probe::Widen);
        heap.string_put(string.handle(), at, c)
            .expect("a string that is no constant takes a character below its end");
        probes::taken(Probe::Widen) - before
    };
    assert_eq!(widened(&mut heap, 0, 'b'), 0, "ASCII into ASCII");
    assert_eq!(widened(&mut heap, 1, 'λ'), n, "ASCII to BMP");
    assert_eq!(widened(&mut heap, 2, 'λ'), 0, "BMP into BMP");
    assert_eq!(widened(&mut heap, 3, 'a'), 0, "ASCII into BMP");
    assert_eq!(widened(&mut heap, 4, '\u{1F700}'), n, "BMP to wide");
    assert_eq!(widened(&mut heap, 5, 'λ'), 0, "BMP into wide");
    assert_eq!(widened(&mut heap, 1, 'a'), 0, "ASCII into wide");
    let narrow = heap.alloc_string("a".repeat(n));
    let before = probes::taken(Probe::Widen);
    heap.string_put(narrow, 0, '\u{1F700}')
        .expect("a string that is no constant takes a character below its end");
    assert_eq!(
        probes::taken(Probe::Widen) - before,
        n,
        "ASCII to wide at once"
    );
}

#[test]
fn concatenation_refuses_a_length_past_usize() {
    let longest = [(); usize::MAX];
    assert_eq!(
        spare::summed_length([&longest[..], &longest[..]].into_iter().map(Ok)),
        Err(OutOfMemory)
    );
    let joined = Spare::default()
        .concatenated(
            [&[1u8, 2][..], &[], &[3]]
                .into_iter()
                .map(Ok::<_, OutOfMemory>),
        )
        .expect("three bytes fit");
    assert_eq!(*joined, [1, 2, 3]);
}

/// Why a concatenation of parts that may fail stops.
#[derive(Debug, Clone, PartialEq)]
enum Refusal {
    Part,
    Length,
}

impl From<OutOfMemory> for Refusal {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::Length
    }
}

#[test]
fn a_part_error_after_a_length_past_usize_is_the_one_raised() {
    let longest = [(); usize::MAX];
    let parts = [Ok(&longest[..]), Ok(&longest[..]), Err(Refusal::Part)];
    assert_eq!(spare::summed_length(parts.into_iter()), Err(Refusal::Part));
}

#[test]
fn text_concatenation_takes_the_narrowest_width_of_its_characters() {
    let mut heap = Heap::default();
    let ascii = heap.alloc_string("ab".to_owned());
    let bmp_held_ascii = heap.alloc_string("λ".to_owned());
    heap.string_put(bmp_held_ascii, 0, 'c')
        .expect("a string that is no constant takes a character below its end");
    let wide = heap.alloc_string("𝔸".to_owned());
    let parts = |handles: &[StringHandle]| -> Vec<StringText<'_>> {
        handles.iter().map(|&handle| heap.string(handle)).collect()
    };

    let narrow = Text::concat(
        heap.spare(),
        parts(&[ascii, bmp_held_ascii])
            .into_iter()
            .map(Ok::<_, OutOfMemory>),
    )
    .expect("three characters fit");
    assert_eq!(narrow.view().storage_width(), "ascii");
    assert_eq!(narrow.view().to_str(), "abc");
    assert_eq!(narrow.capacity_bytes(), sized(3));

    let widest = Text::concat(
        heap.spare(),
        parts(&[bmp_held_ascii, wide, ascii])
            .into_iter()
            .map(Ok::<_, OutOfMemory>),
    )
    .expect("four characters fit");
    assert_eq!(widest.view().storage_width(), "wide");
    assert_eq!(widest.view().to_str(), "c𝔸ab");
    assert_eq!(widest.capacity_bytes(), sized(4 * 4));

    assert_eq!(
        Text::concat(heap.spare(), iter::empty::<Result<_, OutOfMemory>>())
            .expect("no characters fit")
            .view()
            .to_str(),
        ""
    );
}

#[test]
fn string_copy_keeps_characters_and_live_bytes_exact() {
    let mut heap = Heap::default();
    let to = heap.alloc_string("abcde".to_owned());
    let from = heap.alloc_string("xλ\u{1F700}".to_owned());
    let target = writable(&heap, to);
    let mut assert_copy = |at, source, range, text: &str, expected_width| {
        heap.string_copy(target, at, source, range);
        assert_eq!(heap.string(to).to_str(), text);
        assert_eq!(width(&heap, to), expected_width, "{text}");
        assert_eq!(heap.string(from).to_str(), "xλ\u{1F700}", "{text}");
        assert_eq!(
            heap.live_bytes,
            2 * mem::size_of::<Slot<Text>>()
                + heap.strings.get(to.0).capacity_bytes()
                + heap.strings.get(from.0).capacity_bytes(),
            "{text}"
        );
    };

    assert_copy(3, from, 0..1, "abcxe", "ascii");
    assert_copy(0, to, 2..5, "cxexe", "ascii");
    assert_copy(1, to, 0..3, "ccxee", "ascii");
    assert_copy(0, from, 1..2, "λcxee", "bmp");
    assert_copy(1, to, 0..2, "λλcee", "bmp");
    assert_copy(4, from, 2..3, "λλce\u{1F700}", "wide");
    assert_copy(0, to, 2..5, "ce\u{1F700}e\u{1F700}", "wide");
    assert_copy(5, from, 1..1, "ce\u{1F700}e\u{1F700}", "wide");
}
