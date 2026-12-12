//! SRFI 89 extended formals: parsing a `lambda*` or `define*` formals list
//! and the lambda it expands to.

use super::*;

/// A `lambda` with extended formals, over the slots its call binds.
pub(in crate::compiler::expander) struct ExtendedLambda {
    pub(in crate::compiler::expander) formals: ExtendedFormals,
    /// The variable each slot binds, in slot order.
    pub(in crate::compiler::expander) parameters: Vec<Identifier>,
    /// The `let*` that binds the formals' variables no slot binds, from the
    /// first with a default on, and whose body is the lambda's; `None` when
    /// each slot binds its formal's variable.
    pub(in crate::compiler::expander) scope: Option<Stx>,
}

/// A formal of extended formals, other than the rest parameter.
struct Formal {
    variable: Identifier,
    default: Option<Stx>,
    kind: FormalKind,
}

impl Formal {
    fn is_named(&self) -> bool {
        matches!(self.kind, FormalKind::Named(_))
    }
}

/// What a formal is, with its index among the formals of that kind.
#[derive(Clone, Copy)]
enum FormalKind {
    Required(usize),
    Optional(usize),
    Named(usize),
}

/// SRFI 89's extended formals, `formals`, of the `lambda` at `site`, whose
/// body is `body`. They are positional formals "⟨variable⟩" or
/// "(⟨variable⟩ ⟨expression⟩)", then named formals "#:name ⟨variable⟩" or
/// "#:name (⟨variable⟩ ⟨expression⟩)", or the two sections the other way
/// round, then an optional ". ⟨variable⟩". "All the variables and keywords
/// [...] must be distinct", and each default is evaluated "in an
/// environment where all the previous formal parameters have been bound",
/// so the variables from the first with a default on are bound by the
/// `let*` around the body, each optional one to its default when the call
/// did not supply it. A call binds the sections in the order the formals
/// write them, so an optional positional parameter before a named section
/// takes the next argument even when it is a keyword object.
pub(in crate::compiler::expander) fn extended_lambda(
    expander: &mut Expander<'_>,
    site: &Site,
    formals: &Stx,
    body: &Stx,
) -> Result<ExtendedLambda, Error> {
    let Some((extended, parsed, rest)) = extended_formals(expander.heap, formals) else {
        return Err(expander.malformed(site));
    };
    distinct(
        expander,
        site,
        parsed.iter().map(|formal| &formal.variable).chain(&rest),
    )?;
    let mut slots: Vec<Option<Identifier>> = vec![None; extended.slots()];
    let mut bindings = Vec::new();
    for formal in parsed {
        let (value, supplied) = match formal.kind {
            FormalKind::Required(index) => (extended.required_slot(index), None),
            FormalKind::Optional(index) => {
                let slots = extended.optional_slots(index);
                (slots.value, Some(slots.supplied))
            }
            FormalKind::Named(index) => {
                let slots = extended.named_slots(index);
                (slots.value, Some(slots.supplied))
            }
        };
        let flag = supplied.map(|slot| {
            let flag = fresh(expander, formal.variable.clone());
            slots[slot] = Some(flag.clone());
            flag
        });
        // Before the first default no binding has been made, and the slot
        // binds the variable itself.
        if bindings.is_empty() && formal.default.is_none() {
            slots[value] = Some(formal.variable);
            continue;
        }
        let raw = fresh(expander, formal.variable.clone());
        slots[value] = Some(raw.clone());
        let init = match formal.default {
            Some(default) => {
                let flag = flag.expect("a parameter with a default has a supplied flag");
                Stx::proper(vec![
                    keyword(Symbol::IF),
                    Stx::Identifier(flag),
                    Stx::Identifier(raw),
                    default,
                ])
            }
            None => Stx::Identifier(raw),
        };
        bindings.push(Stx::proper(vec![Stx::Identifier(formal.variable), init]));
    }
    if let (Some(variable), Some(slot)) = (rest, extended.rest_slot()) {
        slots[slot] = Some(if bindings.is_empty() {
            variable
        } else {
            let raw = fresh(expander, variable.clone());
            bindings.push(Stx::proper(vec![
                Stx::Identifier(variable),
                Stx::Identifier(raw.clone()),
            ]));
            raw
        });
    }
    let parameters = slots
        .into_iter()
        .map(|slot| slot.expect("every slot binds a variable"))
        .collect();
    let scope = (!bindings.is_empty()).then(|| {
        Stx::list(
            vec![keyword(Symbol::LET_STAR), Stx::proper(bindings)],
            body.clone(),
        )
    });
    Ok(ExtendedLambda {
        formals: extended,
        parameters,
        scope,
    })
}

/// What the extended formals `formals` are: their layout, each formal but
/// the rest parameter in order, and the rest parameter. `None` when they
/// are malformed.
fn extended_formals(
    heap: &Heap,
    formals: &Stx,
) -> Option<(ExtendedFormals, Vec<Formal>, Option<Identifier>)> {
    let mut spine = formals.spine(heap);
    let mut parsed = Vec::new();
    let (mut required, mut optional) = (0, 0);
    let mut named = Vec::new();
    while let Some(element) = spine.next() {
        let (name, entry) = match element.stx {
            Stx::Datum(Value::Keyword(name)) => (Some(name), spine.next()?.stx),
            stx => (None, stx),
        };
        let (variable, default) = match entry.identifier() {
            Some(variable) => (variable.clone(), None),
            None => {
                let (variable, default) = entry.binding(heap)?;
                (variable, Some(default))
            }
        };
        let kind = match (name, &default) {
            (Some(name), _) => {
                named.push(NamedFormal {
                    name,
                    required: default.is_none(),
                });
                FormalKind::Named(named.len() - 1)
            }
            // A required positional after an optional one is out of order.
            (None, None) if optional > 0 => return None,
            (None, None) => {
                required += 1;
                FormalKind::Required(required - 1)
            }
            (None, Some(_)) => {
                optional += 1;
                FormalKind::Optional(optional - 1)
            }
        };
        parsed.push(Formal {
            variable,
            default,
            kind,
        });
    }
    let rest = spine.acyclic_rest()?;
    let rest = if rest.is_empty_list() {
        None
    } else {
        Some(rest.identifier()?.clone())
    };
    let sections = 1 + parsed
        .windows(2)
        .filter(|pair| pair[0].is_named() != pair[1].is_named())
        .count();
    let mut names = FxHashSet::default();
    let distinct_names = named.iter().all(|formal| names.insert(formal.name));
    let extended = ExtendedFormals::new(
        required,
        optional,
        named,
        parsed.first().is_some_and(Formal::is_named),
        rest.is_some(),
    );
    (sections <= 2 && distinct_names).then_some((extended, parsed, rest))
}
