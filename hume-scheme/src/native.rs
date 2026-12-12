//! How a native procedure is represented: the Rust functions and closures
//! builtins are written as, and the code a native object holds.

use std::rc::Rc;

use crate::code::{Arity, ExtendedFormals, InlineOp, Protocol};
use crate::error::Error;
use crate::heap::{EnvironmentHandle, Heap, NativeHandle, RecordTypeHandle};
use crate::lists::Path;
use crate::operation::Operation;
use crate::ports::Direction;
use crate::printer::PrintMode;
use crate::sequence::Bounds;
use crate::symbol::Symbol;
use crate::value::Value;
use crate::vm::Continuation;

/// The code of a builtin written as a native function of a slice of its
/// arguments: one that takes any count, or two or more compared in turn.
pub(crate) type VariadicFn = fn(&mut Heap, &[Value]) -> Result<Value, Error>;

/// The code of a builtin written as a native function of no arguments.
pub(crate) type NullaryFn = fn(&mut Heap) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its one argument.
pub(crate) type UnaryFn = fn(&mut Heap, Value) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its two arguments.
pub(crate) type BinaryFn = fn(&mut Heap, Value, Value) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its three
/// arguments.
pub(crate) type TernaryFn = fn(&mut Heap, Value, Value, Value) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its one argument
/// and an optional second.
pub(crate) type UnaryOptionalFn = fn(&mut Heap, Value, Option<Value>) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its four
/// arguments.
pub(crate) type QuaternaryFn = fn(&mut Heap, Value, Value, Value, Value) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its five
/// arguments.
pub(crate) type QuinaryFn =
    fn(&mut Heap, Value, Value, Value, Value, Value) -> Result<Value, Error>;

/// The code of a builtin written as a native function of one, two or three
/// arguments and the range of elements the optional `start` and `end` after
/// them name.
pub(crate) type Ranged1Fn = fn(&mut Heap, Value, Bounds) -> Result<Value, Error>;
pub(crate) type Ranged2Fn = fn(&mut Heap, Value, Value, Bounds) -> Result<Value, Error>;
pub(crate) type Ranged3Fn = fn(&mut Heap, Value, Value, Value, Bounds) -> Result<Value, Error>;

/// The code of a builtin written as a native function of its first argument
/// and the rest.
pub(crate) type LeadingFn = fn(&mut Heap, Value, &[Value]) -> Result<Value, Error>;

/// The code of a builtin that delivers two values, written as a function of
/// its one argument.
pub(crate) type UnaryTwoValuesFn = fn(Value) -> Result<[Value; 2], Error>;

/// The code of a builtin that delivers two values, written as a function of
/// its two arguments.
pub(crate) type BinaryTwoValuesFn = fn(Value, Value) -> Result<[Value; 2], Error>;

/// The function of a builtin that a call runs without the VM, by its shape,
/// which says the argument counts it takes: it reads its arguments where
/// they lie and returns one value.
#[derive(Clone, Copy)]
pub(crate) enum Direct {
    Nullary(NullaryFn),
    Unary(UnaryFn),
    Binary(BinaryFn),
    Ternary(TernaryFn),
    Quaternary(QuaternaryFn),
    Quinary(QuinaryFn),
    /// One argument and an optional second.
    UnaryOptional(UnaryOptionalFn),
    /// One, two or three arguments, then the optional `start` and `end` of
    /// a range of the elements of one of them.
    Ranged1(Ranged1Fn),
    Ranged2(Ranged2Fn),
    Ranged3(Ranged3Fn),
    /// One or more arguments: the first, and the rest.
    Leading(LeadingFn),
    /// Two or more arguments, which the function compares in turn.
    Chained(VariadicFn),
    /// Any number of arguments.
    Rest(VariadicFn),
    /// From `min` to `max` arguments, inclusive.
    Between {
        min: u8,
        max: u8,
        function: VariadicFn,
    },
    /// The builtin of an op: of a numeric op, any count the op admits, and
    /// of any other op its operand count.
    Op(InlineOp),
    /// A composition of `car` and `cdr` steps.
    Cxr(Path),
}

/// A closure a native runs, which keeps what it answers from, by the
/// arguments it takes.
pub(crate) enum Closed {
    /// A builtin of no arguments.
    Nullary(NullaryClosure),
    /// A builtin of one argument.
    Unary(UnaryClosure),
    /// A builtin that returns an environment the interpreter made, which
    /// the collector marks with the native.
    Environment(EnvironmentFn),
}

/// The closure of a builtin of no arguments.
pub(crate) type NullaryClosure = Box<dyn Fn(&mut Heap) -> Result<Value, Error>>;

/// The closure of a builtin of one argument.
pub(crate) type UnaryClosure = Box<dyn Fn(&mut Heap, Value) -> Result<Value, Error>>;

/// A builtin that returns an environment.
#[derive(Clone, Copy)]
pub(crate) enum EnvironmentFn {
    /// `interaction-environment`, of no arguments.
    Interaction(EnvironmentHandle),
    /// `scheme-report-environment` or `null-environment`, of the version of
    /// the report, which must be the one it supports.
    Report(EnvironmentHandle, Report),
}

impl EnvironmentFn {
    pub(crate) fn environment(self) -> EnvironmentHandle {
        match self {
            Self::Interaction(environment) | Self::Report(environment, _) => environment,
        }
    }
}

/// What a report environment binds.
#[derive(Clone, Copy)]
pub(crate) enum Report {
    /// Every name `(scheme r5rs)` exports: `scheme-report-environment`'s.
    Full,
    /// The syntax of those names alone: `null-environment`'s.
    Null,
}

/// A native procedure: what a call of it runs, with the procedure's name
/// where it has one. A call of a count it takes none of raises the
/// wrong-number error.
pub(crate) enum NativeCode {
    /// A function every call runs without the VM. A call of the builtin of
    /// an op, [`Direct::Op`], with the op's operand count compiles to
    /// the op.
    Function { name: Symbol, function: Direct },
    /// A closure every call runs without the VM, which a call reaches
    /// through the native, never as a compiled direct call.
    Closed { name: Symbol, closed: Rc<Closed> },
    /// A procedure of a record type, whose type the collector traces. A
    /// call runs it without the VM.
    Record {
        name: Symbol,
        procedure: RecordProcedure,
    },
    /// A native whose calls the VM carries out, all of them or those of
    /// some argument counts.
    Carried(Carried),
}

impl NativeCode {
    /// The name the procedure prints with, which an escape procedure and a
    /// parameter object lack.
    pub(crate) fn name(&self) -> Option<Symbol> {
        match self {
            Self::Function { name, .. } | Self::Closed { name, .. } | Self::Record { name, .. } => {
                Some(*name)
            }
            Self::Carried(carried) => carried.name(),
        }
    }

    /// Whether the native takes a call of `count` arguments: any other count
    /// raises the wrong-number error.
    pub(crate) fn accepts(&self, count: usize) -> bool {
        match self {
            Self::Function { function, .. } => function.accepts(count),
            Self::Closed { closed, .. } => closed.accepts(count),
            Self::Record { procedure, .. } => procedure.op.accepts(count),
            Self::Carried(carried) => carried.accepts(count),
        }
    }

    /// What a call of the native with `argc` arguments runs without the VM,
    /// or `None` when the VM carries the call out.
    pub(crate) fn direct(&self, argc: usize) -> Option<Direct> {
        match self {
            Self::Function { function, .. } => Some(*function),
            Self::Closed { .. } | Self::Record { .. } => None,
            Self::Carried(carried) => carried.direct(argc),
        }
    }
}

/// A native the VM carries out calls of.
pub(crate) enum Carried {
    /// The protocol the VM carries out in place of a function.
    Protocol { name: Symbol, protocol: Protocol },
    /// A builtin whose port argument a call may leave out.
    Defaulting(Defaulting),
    /// A builtin that opens the file its first argument names and calls its
    /// second argument with the parameter object `parameter` bound to the
    /// port of that file, an input port or an output port by `direction`.
    Binding {
        name: Symbol,
        parameter: NativeHandle,
        direction: Direction,
    },
    /// A parameter object: `value` is what a call of it returns where no
    /// `parameterize` binds it, and `converter`, when it has one, is what a
    /// `parameterize` passes each value to.
    Parameter {
        value: Value,
        converter: Option<Value>,
    },
    /// An escape procedure, which delivers its arguments to the continuation
    /// it names.
    Escape(Continuation),
    /// `operation` with `bound` as its first argument, so a call passes the
    /// others.
    Bound {
        name: Symbol,
        operation: Operation,
        bound: Value,
    },
    /// `load` of an interaction environment: a frame of its own reads the
    /// file its first argument names, and compiles and runs each of its
    /// forms in turn in its second, or in `environment` when the call
    /// passes none.
    Load {
        name: Symbol,
        environment: EnvironmentHandle,
    },
    /// A native of a library of natives, the one at `index` among the
    /// natives of the interpreter, which runs with the context of the run.
    Library {
        name: Symbol,
        arity: Arity,
        index: usize,
    },
    /// Such a native that takes optional or named parameters: a call's
    /// arguments are bound into the slots of `formals`, and it is given the
    /// slots.
    Extended {
        name: Symbol,
        formals: Box<ExtendedFormals>,
        index: usize,
    },
}

impl Carried {
    /// Whether the VM takes a call of `count` arguments, as resolving it
    /// does. An escape procedure takes any count and delivers the values to
    /// its continuation.
    fn accepts(&self, count: usize) -> bool {
        match self {
            Self::Protocol { protocol, .. } => protocol.accepts(count),
            Self::Defaulting(defaulting) => defaulting.function.accepts(count),
            Self::Binding { .. } => count == 2,
            Self::Parameter { .. } => count == 0,
            Self::Escape(_) => true,
            Self::Bound { operation, .. } => operation.accepts_bound(count),
            Self::Load { .. } => (1..=2).contains(&count),
            Self::Library { arity, .. } => arity.accepts(count),
            Self::Extended { formals, .. } => formals.accepts_plain(count),
        }
    }

    fn name(&self) -> Option<Symbol> {
        match self {
            Self::Protocol { name, .. }
            | Self::Defaulting(Defaulting { name, .. })
            | Self::Binding { name, .. }
            | Self::Bound { name, .. }
            | Self::Load { name, .. }
            | Self::Library { name, .. }
            | Self::Extended { name, .. } => Some(*name),
            Self::Parameter { .. } | Self::Escape(_) => None,
        }
    }

    /// What a call with `argc` arguments runs without the VM, where one
    /// does: a loop that calls nothing back, or a port procedure given its
    /// port.
    pub(crate) fn direct(&self, argc: usize) -> Option<Direct> {
        match self {
            Self::Protocol {
                protocol: Protocol::Loop(kind),
                ..
            } => kind.native(argc).map(Direct::Binary),
            Self::Defaulting(defaulting) if argc != defaulting.function.at() => {
                match defaulting.function.run() {
                    PortRun::Direct(direct) => Some(direct),
                    PortRun::Print(_) => None,
                }
            }
            Self::Protocol { .. }
            | Self::Defaulting(_)
            | Self::Binding { .. }
            | Self::Parameter { .. }
            | Self::Escape(_)
            | Self::Bound { .. }
            | Self::Load { .. }
            | Self::Library { .. }
            | Self::Extended { .. } => None,
        }
    }
}

/// A builtin that takes a port, which a call may leave out. A call that
/// passes the arguments before the port alone is completed, where the VM
/// resolves it, with the value of the parameter object `parameter`.
pub(crate) struct Defaulting {
    name: Symbol,
    parameter: NativeHandle,
    function: PortFn,
}

impl Defaulting {
    pub(crate) fn new(name: Symbol, parameter: NativeHandle, function: PortFn) -> Self {
        Self {
            name,
            parameter,
            function,
        }
    }

    /// The parameter object whose value a call that leaves the port out
    /// passes.
    pub(crate) fn parameter(&self) -> NativeHandle {
        self.parameter
    }

    pub(crate) fn function(&self) -> PortFn {
        self.function
    }
}

/// The function of a builtin that takes a port, by where the port is
/// among its arguments.
#[derive(Clone, Copy)]
pub(crate) enum PortFn {
    /// The port alone.
    Port(UnaryFn),
    /// What it writes, or the count it reads, then the port.
    OperandPort(BinaryFn),
    /// What it writes or reads into, then the port, then the optional
    /// `start` and `end` of a range of the first.
    OperandPortRanged(Ranged2Fn),
    /// What it prints in the mode, then the port, which the VM carries out
    /// in rounds.
    Print(PrintMode),
}

impl PortFn {
    /// The index of the port among the arguments.
    pub(crate) fn at(self) -> usize {
        match self {
            Self::Port(_) => 0,
            Self::OperandPort(_) | Self::OperandPortRanged(_) | Self::Print(_) => 1,
        }
    }

    /// Whether a call of `count` arguments is taken: one that leaves the
    /// port out, or one the function takes with it.
    pub(crate) fn accepts(self, count: usize) -> bool {
        count == self.at()
            || match self.run() {
                PortRun::Direct(direct) => direct.accepts(count),
                PortRun::Print(_) => count == self.at() + 1,
            }
    }

    /// What a call that passes the port runs.
    pub(crate) fn run(self) -> PortRun {
        match self {
            Self::Port(f) => PortRun::Direct(Direct::Unary(f)),
            Self::OperandPort(f) => PortRun::Direct(Direct::Binary(f)),
            Self::OperandPortRanged(f) => PortRun::Direct(Direct::Ranged2(f)),
            Self::Print(mode) => PortRun::Print(mode),
        }
    }
}

/// What a call of a port procedure that passes the port runs.
pub(crate) enum PortRun {
    /// A function, without the VM.
    Direct(Direct),
    /// A print in the mode, which the VM carries out in rounds.
    Print(PrintMode),
}

/// A procedure a `define-record-type` evaluation made: its record type and
/// what it does with records of that type.
pub(crate) struct RecordProcedure {
    pub(crate) record_type: RecordTypeHandle,
    pub(crate) op: RecordOp,
}

/// What a record procedure does.
#[derive(Clone)]
pub(crate) enum RecordOp {
    /// Makes a record of `fields` fields whose field `arguments[j]` holds
    /// argument `j`, and every other field the unspecified value.
    Construct {
        fields: usize,
        arguments: Box<[usize]>,
    },
    /// Tells whether its argument is a record of the type.
    Predicate,
    /// Reads the field of this index.
    Access(usize),
    /// Stores its second argument in the field of this index.
    Modify(usize),
}

impl RecordOp {
    /// Whether the procedure takes a call of `count` arguments.
    fn accepts(&self, count: usize) -> bool {
        match self {
            Self::Construct { arguments, .. } => count == arguments.len(),
            Self::Predicate | Self::Access(_) => count == 1,
            Self::Modify(_) => count == 2,
        }
    }
}
