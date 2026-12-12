//! The VM: runs compiled code on a value stack and a frame stack, so running
//! Scheme never recurses on the Rust stack.
//!
//! A run starts with an empty value stack, no frame and an empty dynamic
//! environment, and leaves them so, so nothing from one run is a root of
//! the next or reaches it.
//!
//! A run calls a procedure, or evaluates the source an embedder gives it in
//! a text frame, where each top-level form runs as a call with no
//! arguments of a closure of its code. A closure's frame starts above its
//! operator, and its first registers are its arguments: the operator's slot
//! is where its value goes when it returns. Its other registers follow
//! them, and a variable that is boxed, or that a body defines and code can
//! reach before its definition has run, lives in a cell of the frame
//! instead, beside the stack. Every stack entry is a
//! plain value. A cell or a capture holds a [`Variable`],
//! read through [`Variable::get`], or [`Variable::assigned`] by a checked
//! instruction, and written by its tag: a boxed variable's box, or the cell
//! itself.
//!
//! A loop frame runs a call of a [`Loop`] builtin, which calls a procedure
//! for each element of its lists, strings or vectors. It starts above its operator
//! too, and its slots are the call's arguments, then the state of the loop.
//! In place of an instruction it runs a round, which takes the value of the
//! call the last round made, then makes the next call as an ordinary call,
//! or ends the frame.
//!
//! A control frame runs a call of a builtin that calls procedures back,
//! such as `call-with-values`. Its slots are the call's arguments, then the
//! Scheme values it keeps, and its activation keeps the rest of its state.
//! A round makes at most one call, ordinary or in place of the frame, so no
//! call nests inside another on the Rust stack.
//!
//! An operation frame runs a call of an [`Operation`], a builtin of a
//! provided library that calls procedures back, such as a comparator's.
//! An operation starts without a frame and runs each call of a native that
//! needs no VM in place; its first other call starts its frame in the
//! place of its own call, and each round of the frame takes the value that
//! call delivered. What an operation awaits is kept in pending entries, a
//! stack beside the frames that holds no Scheme value.
//!
//! A call delivers its values in place of its operator and arguments. One
//! value is the common case and nothing inspects where it goes. Any other
//! count is checked against the continuation, the running frame: a closure
//! frame whose call is for its effects drops them all, one whose call is
//! for a receive takes them as its formals, a control frame awaiting any
//! count, an evaluation frame and an operation frame keep them, an
//! operation frame's round raising when it awaited one, and every other
//! continuation raises `wrong number of values`.
//!
//! A tail call replaces the running frame, of whatever kind, with its
//! callee's, so a loop of tail calls runs in one frame. Starting any other
//! frame raises `recursion limit exceeded` while the limit's count of
//! frames is active.
//!
//! An evaluation frame runs the source an embedder evaluates, an import
//! declaration, the loading of a library, and the calls of `eval`,
//! `environment` and `load`. Its rounds reach the interpreter's top-level
//! state, which no other frame does, so finding and loading a library, and
//! evaluating a datum, run on the VM's stacks.
//!
//! A native of a library of natives runs with the context the run was
//! lent, which every path that makes a call holds, so it runs where it is
//! called as any other native does: on the registers for a call
//! instruction, in place of the call for a round's or `apply`'s.
//!
//! A call of a parameter object completes without a frame. It delivers the
//! value of the innermost binding of that parameter in the dynamic
//! environment, found by walking the bindings from the innermost, and the
//! parameter's own value when none binds it. A parameterize frame converts
//! its values before it links itself as the innermost bindings. A call of a
//! port procedure that leaves its port out reads a parameter the same way:
//! resolving the call pushes the value of the current port's parameter as
//! the argument the call omitted, so the procedure always receives its port,
//! whatever path made the call. `with-input-from-file` and
//! `with-output-to-file` push their current port's parameter as a third
//! argument the same way, for their port frame to bind.
//!
//! A continuation frame runs a call of `call/cc`. The escape procedure it
//! makes names the frame by its index and by a number no later frame at
//! that index has, so it is live while that frame is active and not in an
//! extent being left, and raises `inactive continuation` once it is not.
//! Calling it starts an escape frame above the caller, which calls the
//! after thunk of each `dynamic-wind` it leaves, innermost first, then cuts
//! both stacks back to the continuation frame and delivers its arguments
//! there. A tail call of `call/cc` from the frame directly above a
//! continuation frame calls its procedure above that frame with that
//! frame's escape procedure, which names the same continuation, so a loop
//! through `call/cc` runs in constant frames.
//!
//! An error is raised where it occurs, as `raise` raises its error object:
//! the frame that erred stays at its instruction or round in progress, a
//! raise frame above it calls the current exception handler, and the
//! frame that erred never runs again. A raise no handler takes ends the
//! run with the error object's message and irritants and a backtrace of
//! the frames active then, once a failing frame above them has called the
//! after thunk of each `dynamic-wind` still active, innermost first. The
//! run's end clears both stacks and the dynamic environment, so the VM
//! stays usable. A raise whose current handler is a guard's keeps the
//! frames of the raise while it leaves the winds of the guard's body and
//! calls the guard's selector; the clause the selector chooses runs in the
//! guard's frame's place once both stacks are cut back to that frame. A
//! raise, an escape or a failing frame that starts in the last two frames
//! under the limit, the limit's own error included, has
//! [`OVERFLOW_HEADROOM`] frames past the limit while its frame is active,
//! so the handler or after thunk it calls has frames. A raise past those
//! ends the run without a handler.
//!
//! An [`Interrupter`] stops a run without a handler or an after thunk: the
//! run's start and the loop that steps frames end it with
//! [`Halt::Interrupted`] while it is raised, and every path that can run on
//! without them gives way to that loop once it is: a jump or a test that
//! goes back, the restart of a self tail call, a call the dispatch loop
//! makes, and an operation between two answers. A native runs to its end.
//!
//! A call of `exit` or `emergency-exit` starts an exit frame, a driver that
//! leaves the winds a failing frame leaves, for `exit` alone, then flushes
//! the open output ports and ends the run with the exit of the status, which
//! is no error. No handler is called. It starts whatever the ceiling, as a
//! failing frame does.
//!
//! The VM collects only at a safe point: before each round, before the
//! dispatch loop of closure frames runs, which it leaves once the heap asks
//! for a collection after an instruction that may have allocated, and when
//! a run ends with its value alone on the stack. No instruction or round
//! keeps a value in a Rust local past its own end, so at a safe point
//! every value the run can still reach is on the value stack, in a frame,
//! in a root, in an environment the top level or the heap holds, or in a
//! location that an environment or the code of a closure among those names,
//! and the stack, the frames, the roots and those environments are what
//! [`Vm::collect`] collects with.

use std::ops::Range;
use std::rc::Rc;

use crate::builtin::call_closed;
use crate::code::{
    Arithmetic, CaptureIndex, CaptureSource, CellIndex, Clause, Clauses, CodeRef, ConstantIndex,
    DirectCall, ExtendedFormals, FormalsShape, IndexedLoop, Instr, ListLoop, Loop, Protocol, Raise,
    Reg, Relation, Sequence, Takes,
};
use crate::embedding::Natives;
use crate::error::{Error, Halt, Location};
use crate::heap::{
    ClosureHandle, Collection, Heap, HeapRef, NativeHandle, PromiseState, Rooted, StringHandle,
    Variable, VectorHandle, Writable,
};
use crate::interrupt::Interrupter;
use crate::lists::Builder;
use crate::native::{Carried, Closed, Direct, NativeCode, PortRun};
use crate::operation::Operation;
use crate::printer::PrintMode;
use crate::toplevel::TopLevel;
use crate::value::{Procedure, Value, eqv};
use crate::{chars, lists, records, sequence};
use call::Function;
use control::{Capture, Control, ControlCall, ControlFrame, Controlling, PortCall};
pub(crate) use dynamic::Continuation;
use dynamic::DynamicEnv;
use evaluation::EvaluationCall;
pub(crate) use evaluation::Text;
use exception::Handler;
use protocol::Layout;
use room::{Place, Start};
use stacks::{Activation, Frame, Kind, Stacks, View};

/// A closure's activation. Its code is the closure's, which the closure
/// keeps alive while the frame does.
#[derive(Clone, Copy)]
struct Running {
    /// The next instruction's pc, so `pc - 1` is the one in progress.
    pc: usize,
    closure: ClosureHandle,
}

impl Running {
    /// The running code.
    fn code<'a>(&self, heap: &'a Heap) -> &'a CodeRef {
        &heap.closure(self.closure).code
    }
}

/// The activation of a loop builtin: how many arguments its call passed,
/// when its frame took the place of the frame that made the call, where
/// that call is, and which loop it is with what it has built so far.
struct Looping {
    argc: usize,
    site: Option<Site>,
    state: LoopState,
}

/// Which loop a frame runs, with the result `map`, `string-map` or
/// `vector-map` has built so far, which a collection roots with its frame.
enum LoopState {
    Map(Builder),
    ForEach,
    Member,
    Assoc,
    StringMap(Writable<StringHandle>),
    StringForEach,
    VectorMap(Writable<VectorHandle>),
    VectorForEach,
}

impl LoopState {
    fn kind(&self) -> Loop {
        match self {
            Self::Map(_) => Loop::List(ListLoop::Map),
            Self::ForEach => Loop::List(ListLoop::ForEach),
            Self::Member => Loop::List(ListLoop::Member),
            Self::Assoc => Loop::List(ListLoop::Assoc),
            Self::StringMap(_) => Loop::Indexed(Sequence::String, IndexedLoop::Map),
            Self::StringForEach => Loop::Indexed(Sequence::String, IndexedLoop::ForEach),
            Self::VectorMap(_) => Loop::Indexed(Sequence::Vector, IndexedLoop::Map),
            Self::VectorForEach => Loop::Indexed(Sequence::Vector, IndexedLoop::ForEach),
        }
    }

    /// The object a collection reaches the result through.
    fn root(&self) -> Option<HeapRef> {
        match self {
            Self::Map(list) => list.first().map(HeapRef::from),
            Self::StringMap(string) => Some(HeapRef::from(string.handle())),
            Self::VectorMap(vector) => Some(HeapRef::from(vector.handle())),
            Self::ForEach
            | Self::Member
            | Self::Assoc
            | Self::StringForEach
            | Self::VectorForEach => None,
        }
    }
}

/// A call instruction: the one before `pc` in `code`.
#[derive(Clone)]
struct Site {
    code: CodeRef,
    pc: usize,
}

/// A builtin that completes without a frame.
enum Delivering {
    /// `values`, whose arguments are its values, or a procedure of two
    /// values, which replaced its arguments with them.
    Arguments,
    /// A call of a parameter object, which delivers its value.
    Parameter(NativeHandle),
    /// `make-parameter` with no converter, which delivers a new parameter
    /// object whose value is this.
    NewParameter(Value),
    /// `force` of a value that needs no forcing: that value, or the value of
    /// a promise already forced.
    Itself(Value),
}

/// A call to a closure: the clause that accepts it.
struct ClosureCall {
    closure: ClosureHandle,
    clause: Clause,
}

/// How an instruction or a round stops short.
enum Stop {
    /// An error, which the VM raises where it occurred.
    Raise(Error),
    /// What ends the run.
    Fail(Failed),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Raise(error)
    }
}

/// How a run ends short of a value: the error of a raise no handler took,
/// which only [`Vm::fail`] makes, or the exit an exit frame ends with.
/// Nothing raises it again, and [`Vm::raise`] takes an [`Error`], so no
/// error object is made of an exit.
struct Failed(Halt);

/// A driver frame that the ceiling leaves no room for.
struct NoRoom;

/// The most frames that can be active at once until the embedder sets
/// another limit.
pub(crate) const DEFAULT_LIMIT: usize = 100_000;

/// How many frames past the limit a run has while a driver that started in
/// the last two frames under the limit is active: that driver, the handler
/// or after thunk it calls and what that calls take them.
pub(crate) const OVERFLOW_HEADROOM: usize = 1_000;

pub(crate) struct Vm {
    stacks: Stacks,
    /// The most frames that can be active at once, while no driver has
    /// lifted the ceiling.
    limit: usize,
    /// The index of the driver frame that lifted the ceiling past `limit`,
    /// `None` while the ceiling is `limit`. It is set while that frame is
    /// active and only then, and a driver that starts while it is set does
    /// not lift again, so it names the lowest such frame.
    lifted: Option<usize>,
    /// The dynamic environment of the running code.
    environment: DynamicEnv,
    /// The index of the innermost driver frame that leaves winds, which
    /// keeps the one before it: the extents those drivers left are hidden.
    leaving: Option<usize>,
    /// How many continuation frames made an escape procedure, in every
    /// run: the number of the next one.
    continuations: u64,
    /// The slots, but the rest list, of the call with extended formals
    /// being made, from its binding until its frame starts, or what the
    /// native with parameters being called is given, until it returns.
    bound: Vec<Value>,
    /// Whether a Rust activation is carrying an operation on. An operation
    /// called meanwhile starts in a frame that the next step runs, so a
    /// chain of operations calling operations takes frames, which the
    /// ceiling bounds, and no Rust stack.
    carrying: bool,
    /// What stops every run while it is raised.
    interrupter: Interrupter,
    #[cfg(test)]
    pub(crate) stats: VmStats,
}

/// The work a VM did, which tests bound.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct VmStats {
    /// The most frames that were ever active at once.
    pub(crate) frame_peak: usize,
    /// How many frames started, in place or above the running frame.
    pub(crate) frames_started: usize,
    /// How many runs are active.
    runs: usize,
    /// The most runs that were ever active at once.
    pub(crate) run_peak: usize,
    /// How many native calls ran.
    pub(crate) native_calls: usize,
    /// How many of those ran a native of a library of natives.
    pub(crate) library_calls: usize,
    /// How many direct calls ran.
    pub(crate) direct_calls: usize,
    /// How many instructions closure frames dispatched.
    pub(crate) dispatched: usize,
    /// How many times the dispatch loop of closure frames gave control
    /// back, counted where it starts: each start ends once.
    pub(crate) loop_exits: usize,
    /// How many times a continuation was inspected to deliver other than
    /// one value to it.
    pub(crate) deliveries: usize,
    /// How many frames were read to tell whether an escape procedure is
    /// live.
    pub(crate) liveness_steps: usize,
    /// How many parameter bindings reads of a parameter compared.
    pub(crate) parameter_steps: usize,
}

impl Default for Vm {
    fn default() -> Self {
        Self {
            stacks: Stacks::default(),
            limit: DEFAULT_LIMIT,
            lifted: None,
            environment: DynamicEnv::default(),
            leaving: None,
            continuations: 0,
            bound: Vec::new(),
            carrying: false,
            interrupter: Interrupter::default(),
            #[cfg(test)]
            stats: VmStats::default(),
        }
    }
}

impl Vm {
    /// Whether no run is in progress: the stacks, the dynamic environment
    /// and the drivers are empty, the ceiling is not lifted, and no
    /// operation is being carried on.
    pub(crate) fn is_idle(&self) -> bool {
        self.stacks.is_empty()
            && self.environment == DynamicEnv::default()
            && self.leaving.is_none()
            && self.lifted.is_none()
            && !self.carrying
    }

    /// Drops what a run left, so the VM is idle.
    fn clear_run(&mut self) {
        self.stacks.clear();
        self.environment = DynamicEnv::default();
        self.leaving = None;
        self.lifted = None;
        self.carrying = false;
    }

    /// Readies the VM for a run, or ends it with [`Halt::Interrupted`]
    /// while the interrupt is raised. Runs never nest, and a run keeps its
    /// outermost operator slot on the value stack until it ends, so a value
    /// there belongs to a run a panic unwound, which is dropped.
    fn begin_run(&mut self) -> Result<(), Halt> {
        if self.stacks.height() != 0 {
            self.clear_run();
        }
        if self.interrupted() {
            return Err(Halt::Interrupted);
        }
        Ok(())
    }

    pub(crate) fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    /// A handle that interrupts the VM's runs.
    pub(crate) fn interrupter(&self) -> Interrupter {
        self.interrupter.clone()
    }

    /// Lets runs go on again after an interrupt.
    pub(crate) fn clear_interrupt(&self) {
        self.interrupter.clear();
    }

    /// Whether the runs are interrupted.
    #[inline(always)]
    fn interrupted(&self) -> bool {
        self.interrupter.is_raised()
    }

    /// Calls the procedure `procedure` holds with the values `arguments`
    /// hold. Panics before the stacks change if one of them fails
    /// [`Heap::assert_holds`].
    pub(crate) fn run(
        &mut self,
        heap: &mut Heap,
        top: &mut TopLevel,
        natives: &mut dyn Natives,
        procedure: &Rooted,
        arguments: &[&Rooted],
    ) -> Result<Value, Halt> {
        let procedure = heap.rooted(procedure);
        for argument in arguments {
            heap.assert_holds(argument);
        }
        self.begin_run()?;
        self.stacks.push(procedure);
        self.stacks
            .extend(arguments.iter().map(|argument| heap.rooted(argument)));
        let started = self.call(heap, natives, arguments.len(), Place::Above);
        self.complete(heap, top, natives, started)
    }

    /// Runs the run whose outermost frame `started` started, or raises the
    /// error it returned, until no frame is left, and returns the value the
    /// outermost frame left.
    fn complete(
        &mut self,
        heap: &mut Heap,
        top: &mut TopLevel,
        natives: &mut dyn Natives,
        started: Result<(), Error>,
    ) -> Result<Value, Halt> {
        #[cfg(test)]
        {
            self.stats.runs += 1;
            self.stats.run_peak = self.stats.run_peak.max(self.stats.runs);
        }
        let ran = match started {
            Ok(()) => Ok(()),
            Err(error) => self.raise(heap, error),
        }
        .and_then(|()| self.execute(heap, top, natives));
        let result = match ran {
            Ok(()) => {
                self.safe_point(heap, top);
                Ok(self.stacks.pop())
            }
            Err(Failed(halt)) => {
                self.clear_run();
                Err(halt)
            }
        };
        self.lifted = None;
        #[cfg(test)]
        {
            self.stats.runs -= 1;
        }
        debug_assert!(
            self.is_idle(),
            "a run leaves both stacks, the dynamic environment and the drivers empty"
        );
        result
    }

    /// Runs instructions and rounds, with `natives` for the natives of
    /// libraries of natives they call, until no frame is left, leaving the
    /// outermost frame's value in its operator slot, and raises each error
    /// one of them returns.
    fn execute(
        &mut self,
        heap: &mut Heap,
        top: &mut TopLevel,
        natives: &mut dyn Natives,
    ) -> Result<(), Failed> {
        while let Some(frame) = self.stacks.top() {
            if self.interrupted() {
                return Err(Failed(Halt::Interrupted));
            }
            self.safe_point(heap, top);
            match self.step(heap, top, natives, frame) {
                Ok(()) => {}
                Err(Stop::Raise(error)) => self.raise(heap, error)?,
                Err(Stop::Fail(failed)) => return Err(failed),
            }
        }
        Ok(())
    }

    /// Puts `value` in place of the call whose operator lies at
    /// `operator_at`, ending the running frame when the call took its place.
    fn finish_native(&mut self, operator_at: usize, value: Value, place: Place) {
        self.stacks.cut_values(operator_at);
        self.stacks.push(value);
        if let Place::InPlace = place {
            self.stacks.end_keeping(1);
        }
    }

    /// Raises the error object of `error` where it occurred, as `raise`
    /// raises: the running frame, if any, stays at its instruction or round
    /// in progress with its slots and never runs again, and a raise frame
    /// above it calls the current handler. Fails when the ceiling leaves no
    /// room for the raise.
    fn raise(&mut self, heap: &mut Heap, error: Error) -> Result<(), Failed> {
        debug_assert!(
            error.backtrace().is_empty(),
            "a located error is returned only by an evaluation round, which keeps its locations"
        );
        let object = crate::control::error_object_of(heap, error);
        let raise = ControlCall::Raise(Raise::NonContinuable);
        let Ok(start) = self.admit_driver(Place::Above, raise) else {
            return self.fail(heap, object);
        };
        // The raise frame's operator slot. Nothing reads it, since a raise
        // that is not continuable never ends its frame.
        self.stacks.push(Value::Unspecified);
        self.stacks.push(object);
        self.raise_frame(Raise::NonContinuable, None, start);
        Ok(())
    }

    /// Ends the run for the raise of `object`, which no handler took: with
    /// the error [`Vm::failed`] makes when no wind is linked, or else by
    /// starting a failing frame, which leaves every linked wind first.
    fn fail(&mut self, heap: &Heap, object: Value) -> Result<(), Failed> {
        if self.environment.winds.is_none() {
            return Err(self.failed(heap, object, self.stacks.frame_count()));
        }
        let start = self.admit_failing();
        self.failing_frame(object, start);
        Ok(())
    }

    /// The error that ends the run for the raise of `object`, which no
    /// handler took, located at the outermost `active` frames, those that
    /// were active when the raise found no handler, after the backtrace an
    /// error object keeps of an earlier raise a handler took.
    fn failed(&self, heap: &Heap, object: Value, active: usize) -> Failed {
        let uncaught = crate::control::uncaught(heap, object);
        Failed(Halt::Error(
            self.backtrace(heap, 0..active).fold(uncaught, Error::at),
        ))
    }

    /// Runs the next round of `frame`, the running frame, or, for a closure
    /// frame, its instructions in the dispatch loop.
    fn step(
        &mut self,
        heap: &mut Heap,
        top: &mut TopLevel,
        natives: &mut dyn Natives,
        frame: Frame,
    ) -> Result<(), Stop> {
        let base = frame.base;
        match frame.kind {
            Kind::Closure(running) => {
                #[cfg(test)]
                {
                    self.stats.loop_exits += 1;
                }
                Ok(self.dispatch(heap, natives, running)?)
            }
            Kind::Loop(index) => {
                let looping = self.stacks.looping(index);
                let layout = Layout::new(base, looping.state.kind(), looping.argc);
                Ok(self.round(heap, natives, index, layout)?)
            }
            Kind::Control(control) => {
                self.control_round(heap, natives, ControlFrame { control, base })
            }
            Kind::Evaluating(index) => Ok(self.evaluation_round(heap, top, natives, index, base)?),
            Kind::Operation(index) => Ok(self.operation_round(heap, natives, index, base)?),
        }
    }

    /// Runs the instructions of the running frame, the closure frame whose
    /// activation is `running`, and of the closure frames its calls and
    /// returns reach, with the natives of libraries of natives the calls
    /// reach run with `natives`, until the running
    /// frame is of another kind or no frame is left, or the heap asks for a
    /// collection after an instruction that may have allocated. The loop
    /// holds the running code's unit, so its instructions can change the
    /// heap, and takes the unit of a frame's closure only when it differs.
    /// While a frame's instructions run, the stack ends at its last
    /// register: each start of a frame's run sets it so, and a call cuts it
    /// back to the call's last argument first.
    fn dispatch(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        running: Running,
    ) -> Result<(), Error> {
        let mut unit = Rc::clone(&running.code(heap).unit);
        'frames: loop {
            let Some(Frame {
                base,
                cells,
                kind: Kind::Closure(Running { pc, closure }),
            }) = self.stacks.top()
            else {
                return Ok(());
            };
            let code = &heap.closure(closure).code;
            if !Rc::ptr_eq(&code.unit, &unit) {
                unit = Rc::clone(&code.unit);
            }
            let compiled = &unit.codes[code.index.index()];
            let (instructions, constants) = (&compiled.instructions, &unit.constants);
            self.stacks.open_window(base + compiled.registers as usize);
            let at = |register: Reg| base + register.index();
            let cell_at = |cell: CellIndex| cells + cell.index();
            let mut pc = pc;
            // Runs a test: when it jumps, on to its target.
            macro_rules! jump {
                ($instr:expr) => {
                    self.jumps(heap, &unit.directs, base, $instr)
                        .map(|jumped| pc = jumped.map_or(pc, |target| target as usize))
                };
            }
            // Runs a back test as its test: when it jumps, back to the
            // loop's body, it gives way to an interrupt first.
            macro_rules! jump_back {
                ($instr:expr) => {
                    match self.jumps(
                        heap,
                        &unit.directs,
                        base,
                        $instr.forward().expect("a back test has its test"),
                    ) {
                        Ok(Some(body)) => {
                            pc = body as usize;
                            if self.interrupted() {
                                self.save_pc(pc);
                                return Ok(());
                            }
                            Ok(())
                        }
                        Ok(None) => Ok(()),
                        Err(error) => Err(error),
                    }
                };
            }
            loop {
                let instr = instructions[pc];
                pc += 1;
                #[cfg(test)]
                {
                    self.stats.dispatched += 1;
                }
                let ran = match instr {
                    Instr::Move { dst, src } => {
                        self.stacks[at(dst)] = self.stacks[at(src)];
                        Ok(())
                    }
                    Instr::Constant { dst, constant } => {
                        self.stacks[at(dst)] = constants[constant.index()];
                        Ok(())
                    }
                    Instr::Unspecified { dst } => {
                        self.stacks[at(dst)] = Value::Unspecified;
                        Ok(())
                    }
                    Instr::Global { dst, slot } => {
                        let locations = heap.locations();
                        locations
                            .get(slot)
                            .map(|value| self.stacks[at(dst)] = *value)
                            .ok_or_else(|| Error::unbound_variable(locations.name(slot)))
                    }
                    Instr::SetGlobal { slot, src } => {
                        let locations = heap.locations();
                        if locations.get(slot).is_none() {
                            Err(Error::unbound_variable(locations.name(slot)))
                        } else {
                            heap.locations_mut().assign(slot, self.stacks[at(src)]);
                            Ok(())
                        }
                    }
                    Instr::DefineGlobal { slot, src } => {
                        heap.locations_mut().assign(slot, self.stacks[at(src)]);
                        Ok(())
                    }
                    Instr::UnbindGlobal { slot } => {
                        heap.locations_mut().unbind(slot);
                        Ok(())
                    }
                    Instr::Cell { dst, cell } => {
                        self.stacks[at(dst)] = self.stacks.cells()[cell_at(cell)].get(heap);
                        Ok(())
                    }
                    Instr::CheckedCell { dst, cell, name } => {
                        checked(constants, heap, self.stacks.cells()[cell_at(cell)], name)
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::SetCell { cell, src } => {
                        let value = self.stacks[at(src)];
                        assign(heap, &mut self.stacks.cells_mut()[cell_at(cell)], value);
                        Ok(())
                    }
                    Instr::CheckedSetCell { cell, src, name } => {
                        checked(constants, heap, self.stacks.cells()[cell_at(cell)], name).map(
                            |_| {
                                let value = self.stacks[at(src)];
                                assign(heap, &mut self.stacks.cells_mut()[cell_at(cell)], value);
                            },
                        )
                    }
                    Instr::InitBox { cell, src } => {
                        let value = self.stacks[at(src)];
                        self.stacks.cells_mut()[cell_at(cell)] =
                            Variable::Boxed(heap.alloc_variable_box(Some(value)));
                        if heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        Ok(())
                    }
                    Instr::BoxCell { cell } => {
                        let variable = &mut self.stacks.cells_mut()[cell_at(cell)];
                        let value = variable.assigned(heap);
                        *variable = Variable::Boxed(heap.alloc_variable_box(value));
                        if heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        Ok(())
                    }
                    Instr::ClearCell { cell } => {
                        self.stacks.cells_mut()[cell_at(cell)] = Variable::Unassigned;
                        Ok(())
                    }
                    Instr::Capture {
                        dst,
                        capture: index,
                    } => {
                        self.stacks[at(dst)] = capture(heap, closure, index).get(heap);
                        Ok(())
                    }
                    Instr::CheckedCapture {
                        dst,
                        capture: index,
                        name,
                    } => checked(constants, heap, capture(heap, closure, index), name)
                        .map(|value| self.stacks[at(dst)] = value),
                    Instr::SetCapture {
                        capture: index,
                        src,
                    } => {
                        set_capture(heap, closure, index, self.stacks[at(src)]);
                        Ok(())
                    }
                    Instr::CheckedSetCapture {
                        capture: index,
                        src,
                        name,
                    } => checked(constants, heap, capture(heap, closure, index), name)
                        .map(|_| set_capture(heap, closure, index, self.stacks[at(src)])),
                    Instr::PatchCapture {
                        closure: holder,
                        capture: index,
                        src,
                    } => {
                        let Value::Closure(made) = self.stacks[at(holder)] else {
                            unreachable!("a patch fills a capture of a closure");
                        };
                        heap.patch_capture(made, index, self.stacks[at(src)]);
                        Ok(())
                    }
                    Instr::MakeClosure { dst, code: index } => {
                        let code = CodeRef {
                            unit: Rc::clone(&unit),
                            index,
                        };
                        let made = make_closure(&self.stacks, heap, code, base, cells, closure);
                        self.stacks[at(dst)] = Value::Closure(made);
                        if heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        Ok(())
                    }
                    Instr::Add { dst, a, b } => {
                        arithmetic(Arithmetic::Add, &self.stacks[at(a)], &self.stacks[at(b)])
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::AddI { dst, a, b } => arithmetic(
                        Arithmetic::Add,
                        &self.stacks[at(a)],
                        &Value::Fixnum(b.into()),
                    )
                    .map(|value| self.stacks[at(dst)] = value),
                    Instr::Subtract { dst, a, b } => arithmetic(
                        Arithmetic::Subtract,
                        &self.stacks[at(a)],
                        &self.stacks[at(b)],
                    )
                    .map(|value| self.stacks[at(dst)] = value),
                    Instr::SubtractI { dst, a, b } => arithmetic(
                        Arithmetic::Subtract,
                        &self.stacks[at(a)],
                        &Value::Fixnum(b.into()),
                    )
                    .map(|value| self.stacks[at(dst)] = value),
                    Instr::Multiply { dst, a, b } => arithmetic(
                        Arithmetic::Multiply,
                        &self.stacks[at(a)],
                        &self.stacks[at(b)],
                    )
                    .map(|value| self.stacks[at(dst)] = value),
                    Instr::Compare {
                        relation,
                        dst,
                        a,
                        b,
                    } => holds(relation, &self.stacks[at(a)], &self.stacks[at(b)])
                        .map(|holds| self.stacks[at(dst)] = Value::Bool(holds)),
                    Instr::CompareI {
                        relation,
                        dst,
                        a,
                        b,
                    } => holds(relation, &self.stacks[at(a)], &Value::Fixnum(b.into()))
                        .map(|holds| self.stacks[at(dst)] = Value::Bool(holds)),
                    Instr::Eq { dst, a, b } => {
                        self.stacks[at(dst)] =
                            Value::Bool(eqv(self.stacks[at(a)], self.stacks[at(b)]));
                        Ok(())
                    }
                    Instr::Cons { dst, a, b } => {
                        let pair = heap.cons(self.stacks[at(a)], self.stacks[at(b)]);
                        self.stacks[at(dst)] = Value::Pair(pair);
                        if heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        Ok(())
                    }
                    Instr::Car { dst, a } => lists::pair(&self.stacks[at(a)])
                        .map(|pair| self.stacks[at(dst)] = heap.car(pair)),
                    Instr::Cdr { dst, a } => lists::pair(&self.stacks[at(a)])
                        .map(|pair| self.stacks[at(dst)] = heap.cdr(pair)),
                    Instr::IsNull { dst, a } => {
                        self.stacks[at(dst)] =
                            Value::Bool(matches!(self.stacks[at(a)], Value::EmptyList));
                        Ok(())
                    }
                    Instr::IsPair { dst, a } => {
                        self.stacks[at(dst)] =
                            Value::Bool(matches!(self.stacks[at(a)], Value::Pair(_)));
                        Ok(())
                    }
                    Instr::Not { dst, a } => {
                        self.stacks[at(dst)] = Value::Bool(!self.stacks[at(a)].is_true());
                        Ok(())
                    }
                    Instr::VectorLength { dst, a } => {
                        sequence::length::<VectorHandle>(heap, self.stacks[at(a)])
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::StringLength { dst, a } => {
                        sequence::length::<StringHandle>(heap, self.stacks[at(a)])
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::VectorRef { dst, a, b } => {
                        sequence::get::<VectorHandle>(heap, self.stacks[at(a)], self.stacks[at(b)])
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::CharIs { class, dst, a } => chars::is(class, self.stacks[at(a)])
                        .map(|value| self.stacks[at(dst)] = value),
                    Instr::CompareChars {
                        relation,
                        dst,
                        a,
                        b,
                    } => chars::holds(relation, self.stacks[at(a)], self.stacks[at(b)])
                        .map(|holds| self.stacks[at(dst)] = Value::Bool(holds)),
                    Instr::JumpUnlessChars { .. } => jump!(instr),
                    Instr::JumpUnlessCharsI { .. } => jump!(instr),
                    Instr::VectorSet { a, b, c } => sequence::set::<VectorHandle>(
                        heap,
                        self.stacks[at(a)],
                        self.stacks[at(b)],
                        self.stacks[at(c)],
                    )
                    .map(|_| ()),
                    Instr::StringRef { dst, a, b } => {
                        sequence::get::<StringHandle>(heap, self.stacks[at(a)], self.stacks[at(b)])
                            .map(|value| self.stacks[at(dst)] = value)
                    }
                    Instr::Jump { target } => {
                        pc = target as usize;
                        Ok(())
                    }
                    Instr::JumpBack { target } => {
                        pc = target as usize;
                        if self.interrupted() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        Ok(())
                    }
                    Instr::JumpIfFalse { .. } => jump!(instr),
                    Instr::JumpUnless { .. } => jump!(instr),
                    Instr::JumpUnlessI { .. } => jump!(instr),
                    Instr::JumpUnlessNull { .. } => jump!(instr),
                    Instr::JumpUnlessPair { .. } => jump!(instr),
                    Instr::JumpUnlessEq { .. } => jump!(instr),
                    Instr::JumpIfFalseBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessIBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessCharsBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessCharsIBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessNullBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessPairBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessEqBack { .. } => jump_back!(instr),
                    Instr::JumpUnlessDirectBack { .. } => {
                        let ran = jump_back!(instr);
                        if ran.is_ok() && heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        ran
                    }
                    Instr::CallDirect { dst, first, call } => {
                        #[cfg(test)]
                        {
                            self.stats.direct_calls += 1;
                        }
                        let direct = &unit.directs[call.index()];
                        let first = at(first);
                        let arguments = &self.stacks.values()[first..first + direct.argc as usize];
                        let ran = direct
                            .function
                            .call(heap, arguments, &direct.operator)
                            .map(|value| self.stacks[at(dst)] = value);
                        if ran.is_ok() && heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        ran
                    }
                    Instr::JumpUnlessDirect { .. } => {
                        let ran = jump!(instr);
                        if ran.is_ok() && heap.needs_collection() {
                            self.save_pc(pc);
                            return Ok(());
                        }
                        ran
                    }
                    Instr::Call {
                        base: call, argc, ..
                    }
                    | Instr::CallForValues {
                        base: call, argc, ..
                    }
                    | Instr::TailCall { base: call, argc } => {
                        // A tail call of the running closure by its own
                        // clause starts the frame over in place.
                        if let Instr::TailCall { .. } = instr
                            && let Value::Closure(callee) = self.stacks[at(call)]
                            && callee == closure
                            && let Clauses::Lambda(clause) = compiled.clauses
                            && !clause.shape.rest
                            && clause.shape.required == argc as usize
                        {
                            let first = at(call) + 1;
                            self.stacks.rerun(first..first + argc as usize);
                            pc = clause.entry as usize;
                            if self.interrupted() {
                                self.save_pc(pc);
                                return Ok(());
                            }
                            continue;
                        }
                        self.save_pc(pc);
                        let place = match instr {
                            Instr::TailCall { .. } => Place::InPlace,
                            _ => Place::Above,
                        };
                        // As `call` does, but a native that runs without
                        // the VM runs on the registers, as a direct call
                        // does, and the running frame goes on.
                        if let Value::Closure(closure) = self.stacks[at(call)] {
                            self.stacks.cut_values(at(call) + 1 + argc as usize);
                            self.call_closure(heap, closure, argc as usize, place)?;
                        } else if let Place::Above = place
                            && self.run_function(heap, natives, at(call), argc as usize)?
                        {
                            if heap.needs_collection() {
                                return Ok(());
                            }
                            continue;
                        } else {
                            self.stacks.cut_values(at(call) + 1 + argc as usize);
                            self.call_native(heap, natives, argc as usize, place)?;
                        }
                        if heap.needs_collection() || self.interrupted() {
                            return Ok(());
                        }
                        continue 'frames;
                    }
                    Instr::Return { src } => {
                        let value = self.stacks[at(src)];
                        self.stacks.end_with(value);
                        continue 'frames;
                    }
                    Instr::Receive {
                        base: first,
                        required,
                        rest,
                        formals,
                    } => {
                        self.save_pc(pc);
                        self.stacks.cut_values(at(first) + 1);
                        let shape = FormalsShape {
                            required: required as usize,
                            rest,
                        };
                        let formals = unit.constants[formals.index()];
                        self.receive(heap, shape, formals, 1)?;
                        if heap.needs_collection() {
                            return Ok(());
                        }
                        continue 'frames;
                    }
                };
                if let Err(error) = ran {
                    self.save_pc(pc);
                    return Err(error);
                }
            }
        }
    }

    /// Whether the conditional jump `test` of the running frame, whose slot
    /// 0 is at `base`, jumps, which answers its target: a test that does
    /// not hold jumps, and the direct call of `directs` it names runs.
    #[inline(always)]
    fn jumps(
        &mut self,
        heap: &mut Heap,
        directs: &[DirectCall],
        base: usize,
        test: Instr,
    ) -> Result<Option<u32>, Error> {
        let at = |register: Reg| base + register.index();
        let (holds, target) = match test {
            Instr::JumpIfFalse { src, target } => (self.stacks[at(src)].is_true(), target),
            Instr::JumpUnless {
                relation,
                a,
                b,
                target,
            } => (
                holds(relation, &self.stacks[at(a)], &self.stacks[at(b)])?,
                target,
            ),
            Instr::JumpUnlessI {
                relation,
                a,
                b,
                target,
            } => (
                holds(relation, &self.stacks[at(a)], &Value::Fixnum(b.into()))?,
                target,
            ),
            Instr::JumpUnlessChars {
                relation,
                a,
                b,
                target,
            } => (
                chars::holds(relation, self.stacks[at(a)], self.stacks[at(b)])?,
                target,
            ),
            Instr::JumpUnlessCharsI {
                relation,
                a,
                b,
                target,
            } => (
                chars::holds(relation, self.stacks[at(a)], Value::Char(b))?,
                target,
            ),
            Instr::JumpUnlessNull { a, target } => {
                (matches!(self.stacks[at(a)], Value::EmptyList), target)
            }
            Instr::JumpUnlessPair { a, target } => {
                (matches!(self.stacks[at(a)], Value::Pair(_)), target)
            }
            Instr::JumpUnlessEq { a, b, target } => {
                (eqv(self.stacks[at(a)], self.stacks[at(b)]), target)
            }
            Instr::JumpUnlessDirect {
                first,
                call,
                target,
            } => {
                #[cfg(test)]
                {
                    self.stats.direct_calls += 1;
                }
                let direct = &directs[call.index()];
                let first = at(first);
                let arguments = &self.stacks.values()[first..first + direct.argc as usize];
                let value = direct.function.call(heap, arguments, &direct.operator)?;
                (value.is_true(), target)
            }
            _ => unreachable!("a test is a conditional jump"),
        };
        Ok((!holds).then_some(target))
    }

    /// Sets the pc of the running frame, a closure frame.
    fn save_pc(&mut self, pc: usize) {
        let Some(running) = self.stacks.running_closure() else {
            unreachable!("the dispatch loop runs a closure frame");
        };
        running.pc = pc;
    }

    /// Ends the running frame with the top `count` values of the stack,
    /// which take the frame's place from its operator slot on, and delivers
    /// them to the continuation that frame returns to.
    fn finish(&mut self, heap: &mut Heap, count: usize) -> Result<(), Error> {
        self.stacks.end_keeping(count);
        self.deliver(heap, count)
    }

    /// Delivers the top `count` values of the stack to the continuation: the
    /// running frame, or the run's caller when no frame is left. A single
    /// value stays on the stack, as any call's value does. Of more or fewer,
    /// a closure frame whose call takes any count drops them, and one whose
    /// call is for a `Receive` continues past it once it has taken them.
    /// A control frame keeps them when it awaits any count, and an
    /// evaluation frame and an operation frame always do; an operation
    /// frame's round checks the count. Every other continuation raises. R7RS
    /// §6.10: "Most continuations take only one value"; those of non-final
    /// expressions of a sequence "take an arbitrary number of values because
    /// they discard the values passed to them in any event", and "The effect
    /// of passing no values or more than one value to continuations that
    /// were not created in one of these ways is unspecified."
    fn deliver(&mut self, heap: &mut Heap, count: usize) -> Result<(), Error> {
        if count == 1 {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.stats.deliveries += 1;
        }
        let wrong = || Err(Error::wrong_number_of_values(count));
        let Some(frame) = self.stacks.top() else {
            return wrong();
        };
        match self.stacks.view(frame) {
            View::Closure(running) => {
                let instructions = &running.code(heap).compiled().instructions;
                let receive = match instructions[running.pc - 1] {
                    Instr::Call {
                        takes: Takes::One, ..
                    } => return wrong(),
                    Instr::Call {
                        takes: Takes::Any, ..
                    } => return Ok(()),
                    Instr::CallForValues { receive, .. } => receive as usize,
                    instr => unreachable!("a closure frame awaits values at a call: {instr:?}"),
                };
                let Instr::Receive {
                    base: first,
                    required,
                    rest,
                    formals,
                } = instructions[receive]
                else {
                    unreachable!("a call for values names its receive");
                };
                let shape = FormalsShape {
                    required: required as usize,
                    rest,
                };
                let values_at = self.stacks.height() - count;
                let receive_at = frame.base + first.index();
                self.stacks
                    .values_mut()
                    .copy_within(values_at.., receive_at);
                self.stacks.cut_values(receive_at + count);
                self.save_pc(receive + 1);
                let formals = running.code(heap).unit.constants[formals.index()];
                self.receive(heap, shape, formals, count)
            }
            View::Loop(_) => wrong(),
            View::Control(controlling) => {
                if controlling.takes_any_count() {
                    Ok(())
                } else {
                    wrong()
                }
            }
            View::Evaluating(_) | View::Operation(_) => Ok(()),
        }
    }

    /// Takes the top `count` values of the stack as formals of `shape` take
    /// them, the formals `formals` a `Receive` of the running frame's code
    /// holds as a datum. R7RS §5.3.3 on `define-values`: "the
    /// ⟨formals⟩ are bound to the return values in the same way that the
    /// ⟨formals⟩ in a lambda expression are matched to the arguments in a
    /// procedure call".
    fn receive(
        &mut self,
        heap: &mut Heap,
        shape: FormalsShape,
        formals: Value,
        count: usize,
    ) -> Result<(), Error> {
        if !shape.accepts(count) {
            return Err(Error::wrong_number_of_arguments(formals, count));
        }
        if shape.rest {
            let first = self.stacks.height() - count;
            self.gather_rest(heap, first + shape.required);
        }
        Ok(())
    }

    /// Collects if the heap asks for it.
    fn safe_point(&self, heap: &mut Heap, top: &TopLevel) {
        if let Some(collection) = heap.due() {
            self.collect(heap, top, collection);
        }
    }

    /// Runs `collection` with every value on the stack, every cell, each
    /// closure frame's closure, what each loop frame has built and what the
    /// top level `top` holds as roots.
    pub(crate) fn collect(&self, heap: &mut Heap, top: &TopLevel, collection: Collection) {
        let objects = self
            .stacks
            .values()
            .iter()
            .copied()
            .filter_map(HeapRef::of)
            .chain(
                self.stacks
                    .cells()
                    .iter()
                    .copied()
                    .filter_map(HeapRef::of_variable),
            )
            .chain(self.stacks.iter().filter_map(|frame| match frame.kind {
                Kind::Closure(running) => Some(HeapRef::from(running.closure)),
                Kind::Loop(_) | Kind::Control(_) | Kind::Evaluating(_) | Kind::Operation(_) => None,
            }))
            .chain(
                self.stacks
                    .loops()
                    .iter()
                    .filter_map(|looping| looping.state.root()),
            )
            .chain(top.roots());
        heap.collect_as(collection, objects);
    }

    /// The frame count at which no frame starts: `limit`, or `limit` plus
    /// [`OVERFLOW_HEADROOM`] while a driver has lifted it.
    fn ceiling(&self) -> usize {
        match self.lifted {
            None => self.limit,
            Some(_) => self.limit.saturating_add(OVERFLOW_HEADROOM),
        }
    }

    /// Cuts the stacks back to their outermost `len` frames, below the top,
    /// for an escape or a guard's match, as [`Stacks::cut_keeping`] does with
    /// `kept`: no driver it removes leaves winds any more, and the lift of
    /// the ceiling ends with the driver that lifted it.
    fn drop_frames(&mut self, len: usize, kept: Range<usize>) {
        while let Some(driver) = self.leaving.filter(|&driver| driver >= len) {
            self.leaving = self.leaving_state(driver).previous;
        }
        if self.lifted.is_some_and(|driver| driver >= len) {
            self.lifted = None;
        }
        self.stacks.cut_keeping(len, kept);
    }

    /// Whether an escape procedure that delivers to `continuation` may be
    /// called: its continuation frame is active, and no driver has left an
    /// extent it lies in. The frames above a driver's floor and below the
    /// driver are such extents, and the drivers in `leaving` nest or lie
    /// apart, so the walk reads one driver per unwinding in progress.
    fn live(&mut self, continuation: Continuation) -> bool {
        #[cfg(test)]
        {
            self.stats.liveness_steps += 1;
        }
        let Some(View::Control(Controlling {
            control: Control::Continuation(Capture::Return(id)),
            ..
        })) = self.stacks.view_at(continuation.frame)
        else {
            return false;
        };
        if *id != continuation.id {
            return false;
        }
        let mut driver = self.leaving;
        while let Some(index) = driver {
            if continuation.frame >= index {
                return true;
            }
            #[cfg(test)]
            {
                self.stats.liveness_steps += 1;
            }
            let state = self.leaving_state(index);
            if state.floor.is_some_and(|floor| continuation.frame > floor) {
                return false;
            }
            driver = state.previous;
        }
        true
    }

    /// Ends the lift of the ceiling when the running frame, which is
    /// ending, is the driver that lifted it.
    fn end_driver(&mut self) {
        if self.lifted == Some(self.stacks.frame_count() - 1) {
            self.lifted = None;
        }
    }

    /// Starts the frame of `activation` whose slot 0 is at `base` above the
    /// running frame, which the ceiling admitted.
    #[inline(always)]
    fn start_frame(&mut self, base: usize, activation: Activation) {
        self.stacks.push_frame(base, activation);
        #[cfg(test)]
        {
            self.stats.frame_peak = self.stats.frame_peak.max(self.stacks.frame_count());
        }
    }

    /// The stack index of the operator of a call with `argc` arguments,
    /// which lie above it.
    fn operator_at(&self, argc: usize) -> usize {
        self.stacks.height() - argc - 1
    }

    /// Starts the frame that runs `call` on the top `argc` values of the
    /// stack, which become its slots, as `start` admitted it.
    #[inline(always)]
    fn callee_frame(&mut self, heap: &mut Heap, call: ClosureCall, argc: usize, start: Start) {
        let base = self.stacks.height() - argc;
        if call.clause.shape.rest {
            self.gather_rest(heap, base + call.clause.shape.required);
        }
        let running = Running {
            pc: call.clause.entry as usize,
            closure: call.closure,
        };
        let cells = call.clause.cells as usize;
        self.start(base, Activation::Closure(running, cells), start);
    }

    /// Replaces the values of the stack from the index `first` on with a
    /// list of them. §4.1.4: the last variable of a formals with a rest "is
    /// bound to a newly allocated list of the remaining arguments".
    fn gather_rest(&mut self, heap: &mut Heap, first: usize) {
        let rest = lists::from_slice(heap, &self.stacks.values()[first..]);
        self.stacks.cut_values(first);
        self.stacks.push(rest);
    }

    /// Runs `delivering` on the top `argc` values of the stack and replaces
    /// them and the operator below them with its values. Returns how many
    /// there are.
    fn produce(
        &mut self,
        heap: &mut Heap,
        delivering: Delivering,
        argc: usize,
    ) -> Result<usize, Error> {
        let operator_at = self.operator_at(argc);
        let value = match delivering {
            Delivering::Arguments => {
                self.stacks.remove(operator_at);
                return Ok(argc);
            }
            Delivering::Parameter(parameter) => self.read_parameter(heap, parameter),
            Delivering::NewParameter(value) => Value::Native(heap.alloc_parameter(value, None)),
            Delivering::Itself(value) => value,
        };
        self.stacks.cut_values(operator_at);
        self.stacks.push(value);
        Ok(1)
    }

    /// Runs `function` on the top `argc` values of the stack, which it reads
    /// where they lie, and delivers its result where `place` says.
    fn apply_native(
        &mut self,
        heap: &mut Heap,
        function: &Function,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        let operator_at = self.operator_at(argc);
        #[cfg(test)]
        self.count_native();
        let arguments = &self.stacks.values()[operator_at + 1..];
        let value = function.run(heap, arguments, &self.stacks[operator_at])?;
        self.finish_native(operator_at, value, place);
        Ok(())
    }

    /// Counts a call of a native.
    #[cfg(test)]
    fn count_native(&mut self) {
        self.stats.native_calls += 1;
    }

    /// Counts a call of a native of a library of natives.
    #[cfg(test)]
    fn count_library(&mut self) {
        self.stats.native_calls += 1;
        self.stats.library_calls += 1;
    }

    /// The entries of `frames`, a range of frame indices, innermost first: a
    /// closure frame at its instruction in progress, a loop, control or
    /// operation frame at the call it took the place of, an evaluation frame
    /// at its work in progress, after the locations of the error its round
    /// returned. A loop, control or operation frame that took no frame's
    /// place has none: the instruction that made its call, if one did, is
    /// the calling frame's instruction in progress.
    fn backtrace<'a>(
        &'a self,
        heap: &'a Heap,
        frames: Range<usize>,
    ) -> impl Iterator<Item = Location> + 'a {
        frames
            .rev()
            .filter_map(|index| self.stacks.get(index))
            .flat_map(|frame| self.stacks.entries(frame, heap))
    }
}

/// The value of `op` on `a` and `b`: [`Arithmetic::fixnums`] of two
/// fixnums when it gives one, and otherwise what the op's builtin returns
/// or raises. The operands are read where they lie, and copied for the
/// builtin alone.
fn arithmetic(op: Arithmetic, a: &Value, b: &Value) -> Result<Value, Error> {
    if let (&Value::Fixnum(x), &Value::Fixnum(y)) = (a, b)
        && let Some(n) = op.fixnums(x, y)
    {
        return Ok(Value::Fixnum(n));
    }
    op.apply(*a, *b)
}

/// Whether `a` and `b` stand in `relation`, or the error the comparison's
/// builtin raises. The operands are read as [`arithmetic`] reads its own.
fn holds(relation: Relation, a: &Value, b: &Value) -> Result<bool, Error> {
    if let (&Value::Fixnum(x), &Value::Fixnum(y)) = (a, b) {
        return Ok(relation.admits(x.cmp(&y)));
    }
    relation.holds(*a, *b)
}

/// The location of the instruction before `pc` in `code`.
fn location(code: &CodeRef, pc: usize) -> Location {
    Location::within(&code.unit.source, code.compiled().span(pc - 1))
}

/// The value of `variable`, read by a checked instruction whose name
/// operand is `name`, the index of a constant of `constants`. R7RS §4.2.2 on `letrec*`: "If it is not possible
/// to evaluate each ⟨init⟩ without assigning or referring to the value of
/// the corresponding ⟨variable⟩ or the ⟨variable⟩ of any of the bindings
/// that follow it in ⟨bindings⟩, it is an error"; §5.3.2 says the same of
/// internal definitions.
#[inline(always)]
fn checked(
    constants: &[Value],
    heap: &Heap,
    variable: Variable,
    name: ConstantIndex,
) -> Result<Value, Error> {
    variable.assigned(heap).ok_or_else(|| {
        let Value::Symbol(name) = constants[name.index()] else {
            unreachable!("a checked instruction names its variable by a symbol");
        };
        Error::unassigned_variable(name)
    })
}

/// Assigns `value` to `variable`: through its box when it holds one, or in
/// its place.
fn assign(heap: &mut Heap, variable: &mut Variable, value: Value) {
    match variable {
        Variable::Boxed(variable_box) => heap.set_variable_box(*variable_box, value),
        Variable::Value(_) | Variable::Unassigned => *variable = Variable::Value(value),
    }
}

/// Capture `index` of `closure`.
fn capture(heap: &Heap, closure: ClosureHandle, index: CaptureIndex) -> Variable {
    heap.closure(closure).captures[index.index()]
}

/// Allocates a closure of `code`, which captures the registers and cells
/// of the frame at `base` and `cells`, and the captures of `closure`, which
/// runs in it. Out of line: inlined, its loop takes registers the dispatch
/// loop keeps its own frame in. It takes `code` by value, so it holds the
/// address of no local of that loop.
#[inline(never)]
fn make_closure(
    stacks: &Stacks,
    heap: &mut Heap,
    code: CodeRef,
    base: usize,
    cells: usize,
    closure: ClosureHandle,
) -> ClosureHandle {
    let sources = code.unit.codes[code.index.index()].captures.iter();
    let captures = heap.spare().collected(sources.map(|&source| match source {
        Some(CaptureSource::Local(register)) => Variable::Value(stacks[base + register.index()]),
        Some(CaptureSource::Cell(cell)) => stacks.cells()[cells + cell.index()],
        Some(CaptureSource::Capture(index)) => capture(heap, closure, index),
        None => Variable::Unassigned,
    }));
    heap.alloc_closure(code, captures)
}

/// Assigns `value` to `closure`'s capture `index`, which is boxed.
fn set_capture(heap: &mut Heap, closure: ClosureHandle, index: CaptureIndex, value: Value) {
    let Variable::Boxed(variable_box) = capture(heap, closure, index) else {
        unreachable!("an assigned capture is boxed");
    };
    heap.set_variable_box(variable_box, value);
}

mod call;
mod control;
mod dynamic;
mod evaluation;
mod exception;
mod operation;
mod protocol;
mod room;
mod stacks;

#[cfg(test)]
mod tests;
