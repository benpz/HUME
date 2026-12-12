//! `quasiquote`: rebuilding a template around its unquoted parts, level by
//! level.

use super::*;

/// R7RS §4.2.8: "(quasiquote ⟨qq template⟩)": "If no commas appear within
/// the ⟨qq template⟩, the result of evaluating `⟨qq template⟩ is equivalent
/// to the result of evaluating '⟨qq template⟩. If a comma appears within
/// the ⟨qq template⟩, however, the expression following the comma is
/// evaluated (“unquoted”) and its result is inserted into the structure",
/// and after a comma at-sign "the elements of the list are inserted in
/// place of the comma at-sign expression sequence". "Substitutions are made
/// only for unquoted components appearing at the same nesting level as the
/// outermost quasiquote. The nesting level increases by one inside each
/// successive quasiquotation, and decreases by one inside each
/// unquotation." "Portions that do not need to be rebuilt are always
/// literal." So the template is rebuilt from the standard environment's
/// `cons`, `append` and `list->vector`, whatever the form's environment
/// binds those names to, around `(quote ⟨part⟩)` for each largest part that
/// holds no substitution, where ⟨part⟩ is the template's own data.
pub(super) fn quasiquote(
    expander: &mut Expander<'_>,
    site: &Site,
    operands: ProperRest,
) -> Result<Stx, Error> {
    let heap = &*expander.heap;
    let rebuilt = operands
        .split_first(heap)
        .filter(|(_, rest)| rest.is_empty())
        .and_then(|(template, _)| rebuild(expander, template));
    rebuilt.ok_or_else(|| expander.malformed(site))
}

/// A keyword of a quasiquote template.
#[derive(Clone, Copy)]
enum Quasi {
    Quasiquote,
    Unquote,
    UnquoteSplicing,
}

/// Each keyword of a quasiquote template, with its name.
const QUASI: [(Symbol, Quasi); 3] = [
    (Symbol::QUASIQUOTE, Quasi::Quasiquote),
    (Symbol::UNQUOTE, Quasi::Unquote),
    (Symbol::UNQUOTE_SPLICING, Quasi::UnquoteSplicing),
];

/// How a part of a quasiquote template is made.
enum Part {
    /// As the template's own data.
    Literal,
    /// By evaluating this expression.
    Built(Stx),
    /// By inserting the elements of the list this expression evaluates to,
    /// for an element of a list or a vector.
    Spliced(Stx),
}

/// What is left to do to rebuild a quasiquote template.
enum Step {
    /// Rebuild `template` at nesting `level`. An `element` of a list or a
    /// vector may be a splice.
    Visit {
        template: Stx,
        level: usize,
        element: bool,
    },
    /// Rebuild `(⟨keyword⟩ ⟨argument⟩)`, whose `keyword` denotes `quasi`.
    Keyword {
        quasi: Quasi,
        keyword: Stx,
        argument: Stx,
        level: usize,
        element: bool,
    },
    /// Rebuild `(⟨keyword⟩ ⟨argument⟩)` from the last part, ⟨argument⟩'s.
    Wrap { keyword: Stx },
    /// Join the last parts, those of a sequence's elements and its tail.
    Join(Sequence),
    /// Take this list or vector off the open path.
    Leave(Option<HeapRef>),
}

/// The elements of a list or a vector template, and what follows them.
struct Sequence {
    /// In spine order, so those of a list an expansion built come before
    /// those of reader pairs.
    elements: Vec<Element>,
    /// The rest of a list, `()` for a vector.
    tail: Stx,
    vector: bool,
}

/// The expression that rebuilds `template`, `None` when it is not a
/// ⟨qq template⟩. §4.2.8: "It is an error if any of the identifiers
/// quasiquote, unquote, or unquote-splicing appear in positions within a
/// ⟨qq template⟩ otherwise than as described above", and §7.1.3's grammar
/// has a ⟨splicing unquotation⟩ only as an element of a list or a vector.
/// A circular template is none either. The walk keeps its pending work on
/// a stack, so a template of any depth is rebuilt in constant Rust stack.
fn rebuild(expander: &Expander<'_>, template: Stx) -> Option<Stx> {
    let mut rebuild = Rebuild {
        expander,
        open: OpenObjects::default(),
        steps: vec![Step::Visit {
            template: template.clone(),
            level: 0,
            element: false,
        }],
        parts: Vec::new(),
    };
    while let Some(step) = rebuild.steps.pop() {
        match step {
            Step::Visit {
                template,
                level,
                element,
            } => rebuild.visit(template, level, element)?,
            Step::Keyword {
                quasi,
                keyword,
                argument,
                level,
                element,
            } => rebuild.keyword(quasi, keyword, argument, level, element)?,
            Step::Wrap { keyword } => rebuild.wrap(keyword),
            Step::Join(sequence) => rebuild.join(&sequence),
            Step::Leave(object) => rebuild.open.leave(object),
        }
    }
    let [part] = <[Part; 1]>::try_from(rebuild.parts)
        .ok()
        .expect("a rebuild leaves the template's part");
    match part {
        Part::Literal => Some(quoted(template)),
        Part::Built(expression) => Some(expression),
        Part::Spliced(_) => unreachable!("the template is not an element"),
    }
}

/// A quasiquote template's rebuild in progress.
struct Rebuild<'e, 'a> {
    expander: &'e Expander<'a>,
    /// The lists and vectors of the templates being rebuilt that the walk
    /// has open.
    open: OpenObjects,
    steps: Vec<Step>,
    /// The parts rebuilt so far, in template order.
    parts: Vec<Part>,
}

impl Rebuild<'_, '_> {
    /// Rebuilds `template` at nesting `level`, an `element` of a list or a
    /// vector when it holds, or queues the steps that do. `None` when it is
    /// not a ⟨qq template⟩ at that place.
    fn visit(&mut self, template: Stx, level: usize, element: bool) -> Option<()> {
        let expander = self.expander;
        let heap = &*expander.heap;
        if let Some(elements) = template.elements(heap) {
            let entered = self.open.open(&template)?;
            let elements = elements
                .into_iter()
                .map(|stx| Element { stx, holder: None })
                .collect();
            let empty = Stx::of(Value::EmptyList);
            let tail = Step::Visit {
                template: empty.clone(),
                level,
                element: false,
            };
            let sequence = Sequence {
                elements,
                tail: empty,
                vector: true,
            };
            self.sequence(sequence, level, entered, tail);
            return Some(());
        }
        if template.car(heap).is_none() {
            if expander.denoted(&template, &QUASI).is_some() {
                return None;
            }
            self.parts.push(Part::Literal);
            return Some(());
        }
        let entered = self.open.open(&template)?;
        let mut elements = Vec::new();
        let mut spine = template.spine(heap);
        let mut remainder = None;
        for next in spine.by_ref() {
            if let Some(quasi) = expander.denoted(&next.stx, &QUASI) {
                remainder = Some((quasi, next));
                break;
            }
            elements.push(next);
        }
        let (tail, tail_step) = match remainder {
            // `(⟨element⟩ ... ⟨keyword⟩ ⟨argument⟩)` is
            // `(⟨element⟩ ... . (⟨keyword⟩ ⟨argument⟩))`.
            Some((quasi, keyword)) => {
                let argument = spine.next()?;
                if spine.next().is_some() || !spine.rest().is_empty_list() {
                    return None;
                }
                let tail = keyword.holder.map_or_else(
                    || Stx::proper(vec![keyword.stx.clone(), argument.stx.clone()]),
                    |pair| Stx::of(Value::Pair(pair)),
                );
                let step = Step::Keyword {
                    quasi,
                    keyword: keyword.stx,
                    argument: argument.stx,
                    level,
                    element: element && elements.is_empty(),
                };
                (tail, step)
            }
            None => {
                let rest = spine.acyclic_rest()?;
                let step = Step::Visit {
                    template: rest.clone(),
                    level,
                    element: false,
                };
                (rest, step)
            }
        };
        if elements.is_empty() {
            self.steps.push(Step::Leave(entered));
            self.steps.push(tail_step);
        } else {
            let sequence = Sequence {
                elements,
                tail,
                vector: false,
            };
            self.sequence(sequence, level, entered, tail_step);
        }
        Some(())
    }

    /// Queues the rebuild of the elements of `sequence` at `level`, in
    /// order, then `tail`, which rebuilds what follows them, then their
    /// join and the leave of `entered`.
    fn sequence(&mut self, sequence: Sequence, level: usize, entered: Option<HeapRef>, tail: Step) {
        let visits: Vec<Step> = sequence
            .elements
            .iter()
            .rev()
            .map(|element| Step::Visit {
                template: element.stx.clone(),
                level,
                element: true,
            })
            .collect();
        self.steps.push(Step::Leave(entered));
        self.steps.push(Step::Join(sequence));
        self.steps.push(tail);
        self.steps.extend(visits);
    }

    /// Rebuilds `(⟨keyword⟩ ⟨argument⟩)`, whose `keyword` denotes `quasi`,
    /// at nesting `level`, or queues the steps that do. `None` for a splice
    /// that is not an `element`.
    fn keyword(
        &mut self,
        quasi: Quasi,
        keyword: Stx,
        argument: Stx,
        level: usize,
        element: bool,
    ) -> Option<()> {
        let inner = match (quasi, level) {
            (Quasi::UnquoteSplicing, _) if !element => return None,
            (Quasi::UnquoteSplicing, 0) => {
                self.parts.push(Part::Spliced(argument));
                return Some(());
            }
            (Quasi::Unquote, 0) => {
                self.parts.push(Part::Built(argument));
                return Some(());
            }
            (Quasi::Quasiquote, _) => level + 1,
            (Quasi::Unquote | Quasi::UnquoteSplicing, _) => level - 1,
        };
        self.steps.push(Step::Wrap { keyword });
        self.steps.push(Step::Visit {
            template: argument,
            level: inner,
            element: false,
        });
        Some(())
    }

    /// Replaces the last part, an argument's, with that of
    /// `(⟨keyword⟩ ⟨argument⟩)`.
    fn wrap(&mut self, keyword: Stx) {
        let argument = self.parts.pop().expect("the argument was rebuilt");
        self.parts.push(match argument {
            Part::Literal => Part::Literal,
            Part::Built(argument) => Part::Built(call(
                Symbol::CONS,
                quoted(keyword),
                call(Symbol::CONS, argument, quoted(Stx::of(Value::EmptyList))),
            )),
            Part::Spliced(_) => unreachable!("an argument is not an element"),
        });
    }

    /// Replaces the parts of the elements of `sequence` and of its tail,
    /// the last ones, with the sequence's. The elements are joined from the
    /// last, so the longest literal suffix is quoted as one datum.
    fn join(&mut self, sequence: &Sequence) {
        enum Rest {
            /// The suffix from this element on.
            Literal(usize),
            Built(Stx),
        }
        let count = sequence.elements.len();
        let tail = self.parts.pop().expect("the tail was rebuilt");
        let elements = self.parts.split_off(self.parts.len() - count);
        let mut rest = match tail {
            Part::Literal => Rest::Literal(count),
            Part::Built(tail) => Rest::Built(tail),
            Part::Spliced(_) => unreachable!("a tail is not an element"),
        };
        for (index, part) in elements.into_iter().enumerate().rev() {
            rest = match (part, rest) {
                (Part::Literal, Rest::Literal(_)) => Rest::Literal(index),
                (part, rest) => {
                    let rest = match rest {
                        Rest::Literal(from) => {
                            quoted(stx::suffix(&sequence.elements[from..], &sequence.tail))
                        }
                        Rest::Built(rest) => rest,
                    };
                    Rest::Built(match part {
                        Part::Literal => call(
                            Symbol::CONS,
                            quoted(sequence.elements[index].stx.clone()),
                            rest,
                        ),
                        Part::Built(element) => call(Symbol::CONS, element, rest),
                        Part::Spliced(elements) => call(Symbol::APPEND, elements, rest),
                    })
                }
            };
        }
        self.parts.push(match rest {
            Rest::Literal(_) => Part::Literal,
            Rest::Built(elements) if sequence.vector => {
                Part::Built(Stx::proper(vec![keyword(Symbol::LIST_TO_VECTOR), elements]))
            }
            Rest::Built(elements) => Part::Built(elements),
        });
    }
}
