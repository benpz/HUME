//! Building a mapping from entries already in key order: admitting each
//! after the last, and the ending a run of them leaves.

use super::*;

/// What `mapping/ordered` and `alist->mapping/ordered` take their entries
/// from.
#[derive(Clone, Copy)]
pub(crate) enum Source {
    /// The arguments after the comparator, alternating keys and values.
    Arguments,
    /// The association list that is the second argument.
    Alist,
}

/// Which end of the key order an entry read takes.
#[derive(Clone, Copy)]
pub(crate) enum End {
    Min,
    Max,
}

/// What an ordered construction awaits an answer about, for the key at
/// `index`.
#[derive(Clone, Copy)]
pub(super) enum Append {
    /// Whether the key passes the comparator's type test.
    Admit(usize),
    /// Whether the key before it precedes it.
    Follow(usize),
}

/// What an ordered construction does once the last key above the slots is
/// checked.
#[derive(Clone, Copy)]
pub(super) enum Ending {
    /// It builds the mapping of every entry above the slots.
    Build,
    /// It answers with no value, for the stage that is appending one
    /// entry at a time to go on.
    Resume,
}

/// The pending entry of an ordered construction: what it awaits an answer
/// about, under which comparator, and how it ends.
#[derive(Clone, Copy)]
pub(crate) struct Appending {
    append: Append,
    comparator: ComparatorHandle,
    ending: Ending,
}

/// Asks whether the key at `index` passes the comparator's type test, or
/// ends when no key is left.
pub(super) fn admit(
    machine: &mut Machine<'_>,
    comparator: ComparatorHandle,
    ending: Ending,
    index: usize,
) -> Result<Next, Error> {
    if 2 * index == machine.held().len() {
        return Ok(match ending {
            Ending::Build => build(machine, comparator),
            Ending::Resume => Next::Answer(Answer::Values(0)),
        });
    }
    let appending = Appending {
        append: Append::Admit(index),
        comparator,
        ending,
    };
    let key = key(machine, index);
    comparators::ask_admission(machine, comparator, key, || Pending::Ordered(appending))
        .unwrap_or_else(|| appended(machine, appending, Answer::Truth(true)))
}

/// Resumes an ordered construction with `answer` to what `appending`
/// awaits.
pub(crate) fn appended(
    machine: &mut Machine<'_>,
    appending: Appending,
    answer: Answer,
) -> Result<Next, Error> {
    let Appending {
        append,
        comparator,
        ending,
    } = appending;
    match append {
        Append::Admit(index) => {
            let admitted = key(machine, index);
            comparators::admitted(machine.heap, comparator, admitted, answer)?;
            if index == 0 {
                return admit(machine, comparator, ending, 1);
            }
            machine.push_entry(Pending::Ordered(Appending {
                append: Append::Follow(index),
                comparator,
                ending,
            }));
            let previous = key(machine, index - 1);
            ask(machine, comparator, Question::Ordering(previous, admitted))
        }
        Append::Follow(index) => {
            if !holds(answer) {
                let (previous, followed) = (key(machine, index - 1), key(machine, index));
                return Err(Error::keys_out_of_order(previous, followed));
            }
            admit(machine, comparator, ending, index + 1)
        }
    }
}

/// Answers with the mapping of the entries above the slots, whose keys have
/// all been checked.
pub(super) fn build(machine: &mut Machine<'_>, comparator: ComparatorHandle) -> Next {
    let entries: Vec<(Value, Value)> = machine
        .held()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[key, value]| (key, value))
        .collect();
    let root = tree::build(machine.heap, &entries);
    let mapping = header(machine.heap, comparator, root);
    machine.give(mapping)
}
