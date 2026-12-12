//! The abstract syntax tree the expander produces and the compiler emits
//! code from. Its fields are the expander's to keep consistent.

use std::slice;

use rustc_hash::FxHashMap;

use crate::code::{CaptureIndex, CodeIndex, ExtendedFormals, FormalsShape};
use crate::error::Span;
use crate::globals::GlobalSlot;
use crate::symbol::Symbol;
use crate::value::Value;

/// A node of an [`Ast`], by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct NodeId(pub(super) u32);

/// A lambda of an [`Ast`], by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct LambdaId(pub(super) u32);

impl LambdaId {
    /// The top-level form's.
    pub(crate) const TOP_LEVEL: Self = Self(0);

    /// The index of the lambda's code in its unit: every lambda has one,
    /// in order.
    pub(crate) fn code(self) -> CodeIndex {
        CodeIndex::new(self.0)
    }
}

/// A binding of an [`Ast`], by its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BindingId(pub(super) u32);

/// One expanded top-level form, whose variables are `B`s: [`Variable`]s
/// while the analyses after expansion run, then [`Binding`]s.
pub(crate) struct Ast<B = Binding> {
    /// Every node of the form.
    pub(super) nodes: Vec<Node>,
    /// The first is the top-level form itself, and each lambda comes after
    /// the lambda it is in.
    pub(super) lambdas: Vec<Lambda>,
    pub(super) bindings: Vec<B>,
    #[cfg(test)]
    pub(crate) stats: AstStats,
}

/// The work the analyses after expansion and emission did on a form,
/// which tests bound.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct AstStats {
    /// How many steps they took.
    pub(crate) steps: std::cell::Cell<usize>,
}

impl<B> Ast<B> {
    pub(crate) fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub(crate) fn lambda(&self, id: LambdaId) -> &Lambda {
        &self.lambdas[id.0 as usize]
    }

    pub(crate) fn binding(&self, id: BindingId) -> &B {
        &self.bindings[id.0 as usize]
    }

    /// Every lambda, in order.
    pub(crate) fn lambdas(&self) -> impl Iterator<Item = (LambdaId, &Lambda)> {
        (0..).map(LambdaId).zip(&self.lambdas)
    }

    /// The index of `binding` among the captures of `lambda`, if it is one.
    pub(crate) fn capture(&self, lambda: LambdaId, binding: BindingId) -> Option<CaptureIndex> {
        self.lambda(lambda)
            .captures
            .get(&binding)
            .map(|capture| capture.index)
    }

    /// The nodes whose code the code of `node` contains, in the order it
    /// runs them. A lambda's are its clauses' bodies, which run when it is
    /// called.
    pub(crate) fn children(&self, node: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        #[cfg(test)]
        self.step(1);
        // Up to three nodes, then the nodes of two lists, then the bodies of
        // a lambda's clauses.
        type Parts<'a> = (
            [Option<NodeId>; 3],
            &'a [NodeId],
            &'a [NodeId],
            &'a [ClauseAst],
        );
        let (singles, first, second, clauses): Parts<'_> = match &self.node(node).kind {
            NodeKind::Constant(_) | NodeKind::Variable(_) => ([None; 3], &[], &[], &[]),
            &NodeKind::If {
                test,
                consequent,
                alternate,
            } => ([Some(test), Some(consequent), alternate], &[], &[], &[]),
            NodeKind::Set { value, .. }
            | NodeKind::Define { value, .. }
            | NodeKind::DefineValues { value, .. } => ([Some(*value), None, None], &[], &[], &[]),
            &NodeKind::Lambda(lambda) => {
                let clauses = self.lambda(lambda).clauses.as_slice();
                ([None; 3], &[], &[], clauses)
            }
            NodeKind::Begin(children) => ([None; 3], children, &[], &[]),
            NodeKind::Call { operator, operands } => {
                ([Some(*operator), None, None], operands, &[], &[])
            }
            NodeKind::Scope { inits, body, .. } | NodeKind::Loop { inits, body, .. } => {
                ([None; 3], inits, body, &[])
            }
            NodeKind::Jump { operands, .. } => ([None; 3], operands, &[], &[]),
        };
        singles
            .into_iter()
            .flatten()
            .chain(first.iter().copied())
            .chain(second.iter().copied())
            .chain(
                clauses
                    .iter()
                    .flat_map(|clause| clause.body.iter().copied()),
            )
    }

    /// Counts `count` steps of an analysis.
    #[cfg(test)]
    pub(crate) fn step(&self, count: usize) {
        self.stats.steps.set(self.stats.steps.get() + count);
    }

    /// The local variable `node` reads or assigns, when it is a reference
    /// or a `set!` of one.
    pub(crate) fn names(&self, node: NodeId) -> Option<BindingId> {
        match self.node(node).kind {
            NodeKind::Variable(VarRef::Local(binding))
            | NodeKind::Set {
                target: VarRef::Local(binding),
                ..
            } => Some(binding),
            NodeKind::Constant(_)
            | NodeKind::Variable(VarRef::Global(_))
            | NodeKind::If { .. }
            | NodeKind::Set {
                target: VarRef::Global(_),
                ..
            }
            | NodeKind::Define { .. }
            | NodeKind::DefineValues { .. }
            | NodeKind::Lambda(_)
            | NodeKind::Begin(_)
            | NodeKind::Call { .. }
            | NodeKind::Scope { .. }
            | NodeKind::Loop { .. }
            | NodeKind::Jump { .. } => None,
        }
    }
}

impl Ast<Variable> {
    /// The form, with the storage of each variable the definitions it is
    /// checked in, `checked` by binding, choose.
    pub(super) fn with_storage(self, checked: &[bool]) -> Ast {
        let mut captured = vec![false; self.bindings.len()];
        for lambda in &self.lambdas {
            for &binding in lambda.captures.keys() {
                captured[binding.0 as usize] = true;
            }
        }
        let bindings = self
            .bindings
            .into_iter()
            .zip(checked.iter().zip(captured))
            .map(|(variable, (&checked, captured))| Binding {
                lambda: variable.lambda,
                name: variable.name,
                storage: match (checked, captured) {
                    (false, true) if variable.set => Storage::Box { checked: false },
                    (false, _) => Storage::Register {
                        assigned: variable.set,
                    },
                    (true, false) => Storage::Cell,
                    (true, true) => Storage::Box { checked: true },
                },
                references: variable.references,
            })
            .collect();
        Ast {
            nodes: self.nodes,
            lambdas: self.lambdas,
            bindings,
            #[cfg(test)]
            stats: self.stats,
        }
    }
}

/// A `lambda` or a `case-lambda`, or the top-level form: one clause that
/// takes no arguments.
#[derive(Default)]
pub(crate) struct Lambda {
    /// The lambda this one is in, `None` for the top-level form.
    pub(crate) parent: Option<LambdaId>,
    pub(crate) clauses: LambdaClauses,
    /// The bindings of outer lambdas the body reaches, each with its place
    /// among the closure's captures.
    pub(crate) captures: FxHashMap<BindingId, Capture>,
    /// The variable a `define` binds the lambda to.
    pub(crate) name: Option<Symbol>,
}

impl Lambda {
    /// The clause being expanded: a `lambda`'s one, or the last a
    /// `case-lambda` added.
    pub(super) fn clause(&mut self) -> &mut ClauseAst {
        match &mut self.clauses {
            LambdaClauses::One(clause) | LambdaClauses::Extended { clause, .. } => clause,
            LambdaClauses::Case(clauses) => clauses
                .last_mut()
                .expect("a case-lambda being expanded has a clause"),
        }
    }
}

/// The clauses of a lambda, as the form gives them.
pub(crate) enum LambdaClauses {
    /// A `lambda`'s clause, or the top-level form's.
    One(ClauseAst),
    /// A `case-lambda`'s clauses, in order.
    Case(Vec<ClauseAst>),
    /// The clause of a `lambda` with extended formals, whose parameters are
    /// the formals' slots.
    Extended {
        clause: ClauseAst,
        formals: ExtendedFormals,
    },
}

impl LambdaClauses {
    pub(crate) fn as_slice(&self) -> &[ClauseAst] {
        match self {
            Self::One(clause) | Self::Extended { clause, .. } => slice::from_ref(clause),
            Self::Case(clauses) => clauses,
        }
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [ClauseAst] {
        match self {
            Self::One(clause) | Self::Extended { clause, .. } => slice::from_mut(clause),
            Self::Case(clauses) => clauses,
        }
    }

    /// Adds `clause`: a `lambda`'s one, or a `case-lambda`'s next.
    pub(super) fn add(&mut self, clause: ClauseAst) {
        match self {
            Self::One(one) | Self::Extended { clause: one, .. } => *one = clause,
            Self::Case(clauses) => clauses.push(clause),
        }
    }
}

/// A clause that takes no arguments and has no body yet.
impl Default for LambdaClauses {
    fn default() -> Self {
        Self::One(ClauseAst::default())
    }
}

pub(crate) struct ClauseAst {
    pub(crate) shape: FormalsShape,
    /// In the order the call's arguments take them.
    pub(crate) parameters: Vec<BindingId>,
    /// The variables the body defines.
    pub(crate) defined: Vec<BindingId>,
    pub(crate) body: Vec<NodeId>,
}

/// A clause that takes no arguments and has no body yet.
impl Default for ClauseAst {
    fn default() -> Self {
        Self {
            shape: FormalsShape::NONE,
            parameters: Vec::new(),
            defined: Vec::new(),
            body: Vec::new(),
        }
    }
}

/// A binding of an outer lambda that a lambda's closure holds.
#[derive(Clone, Copy)]
pub(crate) struct Capture {
    /// Its index among the closure's captures.
    pub(crate) index: CaptureIndex,
    /// Whether the closure is made before the variable has a value: it is
    /// the value of an earlier definition of the variable's body, or of its
    /// own, and the variable's definition fills the capture once it has
    /// run.
    pub(crate) pending: bool,
}

/// One variable of one clause's frame, a parameter or a body's definition,
/// of the clause or of a scope that shares its frame, as expansion finds
/// it.
pub(crate) struct Variable {
    pub(crate) lambda: LambdaId,
    pub(crate) name: Symbol,
    /// Whether a `set!` assigns it.
    pub(super) set: bool,
    /// How many references and `set!`s name it.
    pub(super) references: u32,
}

/// A variable of a compiled form: where its frame keeps it.
pub(crate) struct Binding {
    pub(crate) lambda: LambdaId,
    pub(crate) name: Symbol,
    pub(crate) storage: Storage,
    /// How many references and `set!`s of the expanded form name it, or
    /// more when the loop pass dropped some.
    pub(crate) references: u32,
}

/// Where a frame keeps a variable, and how its code reads and assigns it.
/// A checked variable is a body's definition that code can reach before
/// the definition has run, which its reads and assignments check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Storage {
    /// A register, which a `set!` assigns when `assigned`.
    Register { assigned: bool },
    /// A cell of a checked variable no closure captures.
    Cell,
    /// A box in a cell, which the frame shares with the closures that
    /// capture the variable: one that code assigns once it may have been
    /// read.
    Box { checked: bool },
}

pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    /// The span of the node's own form when that form is a list the reader
    /// read, else of the innermost enclosing list the reader read.
    pub(crate) span: Option<Span>,
}

pub(crate) enum NodeKind {
    Constant(Value),
    Variable(VarRef),
    If {
        test: NodeId,
        consequent: NodeId,
        alternate: Option<NodeId>,
    },
    Set {
        target: VarRef,
        value: NodeId,
    },
    /// A definition of `target` as the value of `value`. `unbind` is the
    /// global `target`, when procedures compiled before the definition read
    /// its location as an import: it is unbound before `value` is evaluated.
    Define {
        target: VarRef,
        value: NodeId,
        unbind: Option<GlobalSlot>,
    },
    /// A `define-values`: its ⟨formals⟩, `formals` as a datum, take the
    /// values of `value` as `shape` has it, and `targets` are bound to them,
    /// one per formal in order. `unbind` holds the globals among them that
    /// are unbound before `value` is evaluated, as [`NodeKind::Define`]'s
    /// is.
    DefineValues {
        targets: Vec<VarRef>,
        unbind: Vec<GlobalSlot>,
        shape: FormalsShape,
        formals: Value,
        value: NodeId,
    },
    Lambda(LambdaId),
    /// Empty only for a `(begin)` at the top level and a syntax definition.
    Begin(Vec<NodeId>),
    Call {
        operator: NodeId,
        operands: Vec<NodeId>,
    },
    /// A direct application of a lambda, or a `let-syntax` or
    /// `letrec-syntax`, which binds its variables in the frame it runs in:
    /// `parameters` take the values of `inits`, in order, and the
    /// variables `body` defines start unassigned.
    Scope {
        parameters: Vec<BindingId>,
        defined: Vec<BindingId>,
        inits: Vec<NodeId>,
        body: Vec<NodeId>,
    },
    /// A loop, which runs in the frame it is in: `parameters` take the
    /// values of `inits`, in order, then `body` runs, and each [`Jump`] to
    /// the node gives them new values and runs `body` again. The variables
    /// `body` defines start unassigned each time it runs.
    ///
    /// [`Jump`]: NodeKind::Jump
    Loop {
        parameters: Vec<BindingId>,
        defined: Vec<BindingId>,
        inits: Vec<NodeId>,
        body: Vec<NodeId>,
    },
    /// In a tail position of the body of the loop `target`: gives its
    /// parameters the values of `operands`, in order, and runs its body
    /// again.
    Jump {
        target: NodeId,
        operands: Vec<NodeId>,
    },
}

/// The variable a reference or an assignment names.
#[derive(Clone, Copy)]
pub(crate) enum VarRef {
    Local(BindingId),
    Global(GlobalSlot),
}
