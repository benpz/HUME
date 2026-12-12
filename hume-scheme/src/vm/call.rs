//! Calls: entering a closure, binding its arguments, and resolving and
//! running a call of a native.

use super::*;

impl Vm {
    /// Calls the operator that lies below the top `argc` values of the
    /// stack with them, above the running frame or in its place as `place`
    /// says, and replaces all of them, or the running frame in its place,
    /// with the values the call delivers. In place, the callee's frame is
    /// made, and its arguments checked, before the running frame's slots
    /// are dropped, so an error raises with the running frame whole.
    #[inline(always)]
    pub(super) fn call(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        if let Value::Closure(closure) = self.stacks[self.operator_at(argc)] {
            return self.call_closure(heap, closure, argc, place);
        }
        self.call_native(heap, natives, argc, place)
    }

    /// Calls `procedure` with `arguments` above the running frame, as
    /// [`Vm::call`] does.
    #[inline(always)]
    pub(super) fn call_above<const N: usize>(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        procedure: Value,
        arguments: [Value; N],
    ) -> Result<(), Error> {
        self.stacks.push(procedure);
        self.stacks.extend(arguments);
        self.call(heap, natives, N, Place::Above)
    }

    /// Calls `closure`, the operator below the top `argc` values of the
    /// stack, as [`Vm::call`] does, by the clause that accepts them.
    /// Raises when none does. §4.2.9: a `case-lambda` runs "the first
    /// ⟨clause⟩ for which the arguments agree with ⟨formals⟩", and "It is
    /// an error for the arguments not to agree with the ⟨formals⟩ of any
    /// ⟨clause⟩."
    #[inline(always)]
    pub(super) fn call_closure(
        &mut self,
        heap: &mut Heap,
        closure: ClosureHandle,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        let clause = match &heap.closure(closure).code.compiled().clauses {
            Clauses::Lambda(clause) if clause.shape.accepts(argc) => *clause,
            Clauses::Lambda(_) => {
                return Err(Error::wrong_number_of_arguments(
                    Value::Closure(closure),
                    argc,
                ));
            }
            Clauses::CaseLambda(clauses) => {
                let Some(&clause) = clauses.iter().find(|clause| clause.shape.accepts(argc)) else {
                    return Err(Error::no_matching_clause(Value::Closure(closure), argc));
                };
                clause
            }
            Clauses::Extended(_) => return self.call_extended(heap, argc, place),
        };
        let start = self.admit(place)?;
        self.callee_frame(heap, ClosureCall { closure, clause }, argc, start);
        Ok(())
    }

    /// Calls `closure`, whose code has extended formals, as
    /// [`Vm::call_closure`] does: binds its arguments, then, once the
    /// ceiling admits its frame, replaces them with the slots they were bound
    /// into, those of [`Vm::bound`] and then the rest list. Out of the
    /// dispatch loop's line, so the call of any other closure keeps the
    /// operator in registers.
    #[inline(never)]
    fn call_extended(&mut self, heap: &mut Heap, argc: usize, place: Place) -> Result<(), Error> {
        let Value::Closure(closure) = self.stacks[self.operator_at(argc)] else {
            unreachable!("the operator is a closure");
        };
        let Clauses::Extended(extended) = &heap.closure(closure).code.compiled().clauses else {
            unreachable!("the closure's code has extended formals");
        };
        let rest = self.bind(&extended.formals, Value::Closure(closure), argc)?;
        let clause = extended.clause;
        let start = self.admit(place)?;
        let base = self.stacks.height() - argc;
        let rest = rest.map(|first| lists::from_slice(heap, &self.stacks.values()[base + first..]));
        self.stacks.cut_values(base);
        self.stacks.extend(self.bound.drain(..));
        if let Some(rest) = rest {
            self.stacks.push(rest);
        }
        let slots = self.stacks.height() - base;
        self.callee_frame(heap, ClosureCall { closure, clause }, slots, start);
        Ok(())
    }

    /// Binds the top `argc` values of the stack, the arguments of a call of
    /// `operator`, into the slots of `formals` but the rest list, in
    /// [`Vm::bound`]. SRFI 89: the sections bind in formals order, then "If
    /// the formal parameter list contains a rest parameter", it takes what
    /// is left; otherwise what is left is an error. Returns the index of the
    /// first argument the rest list takes, `None` without a rest parameter.
    /// Writes nothing to the stack or the heap, so a call that raises here
    /// changes nothing. Inlined into the call of a closure and into that of
    /// a native, so neither pays a call for it.
    #[inline(always)]
    fn bind(
        &mut self,
        formals: &ExtendedFormals,
        operator: Value,
        argc: usize,
    ) -> Result<Option<usize>, Error> {
        self.bound.clear();
        // A slot no argument fills is a supplied flag, which says false, or
        // the value of a parameter the call left out, which the body reads
        // only under its flag.
        self.bound.resize(formals.bound_slots(), Value::Bool(false));
        let mut binding = Binding {
            formals,
            operator,
            arguments: &self.stacks.values()[self.stacks.height() - argc..],
            slots: &mut self.bound,
        };
        let taken = if formals.named_first {
            let next = binding.named(0)?;
            binding.positional(next)?
        } else {
            let next = binding.positional(0)?;
            binding.named(next)?
        };
        if formals.rest {
            Ok(Some(taken))
        } else if taken < argc {
            Err(Error::wrong_number_of_arguments(operator, argc))
        } else {
            Ok(None)
        }
    }

    /// Calls the operator below the top `argc` values of the stack as
    /// [`Vm::call`] does, out of the dispatch loop's line: the path of any
    /// operator but a closure. A call of `apply` is first replaced by the
    /// call it makes. Raises when the operator is no procedure or does not
    /// accept its arguments.
    pub(super) fn call_native(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        mut argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        loop {
            let operator = self.stacks[self.operator_at(argc)];
            let native = match operator.procedure() {
                Some(Procedure::Native(native)) => native,
                Some(Procedure::Closure(closure)) => {
                    return self.call_closure(heap, closure, argc, place);
                }
                None => return Err(Error::not_a_procedure(operator)),
            };
            match self.native_call(heap, operator, native, argc)? {
                NativeResolution::Call(call, argc) => {
                    return self.start_native(heap, natives, call, argc, place);
                }
                NativeResolution::Spread(spread) => argc = spread,
            }
        }
    }

    /// Runs the call whose operator is at the stack index `operator_at`
    /// with the `argc` values after it, when the operator is a native that
    /// runs without the VM, or a native of a library of natives that accepts
    /// the call, and puts its value in the operator's place. Returns whether
    /// the operator was such a native.
    #[inline(never)]
    pub(super) fn run_function(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        operator_at: usize,
        argc: usize,
    ) -> Result<bool, Error> {
        let Value::Native(native) = self.stacks[operator_at] else {
            return Ok(false);
        };
        let first = operator_at + 1;
        let value = match function(heap.native(native), native, argc) {
            Ok(function) => {
                #[cfg(test)]
                self.count_native();
                let arguments = &self.stacks.values()[first..first + argc];
                function.run(heap, arguments, &self.stacks[operator_at])?
            }
            Err(&Carried::Library { arity, index, .. }) if arity.accepts(argc) => {
                #[cfg(test)]
                self.count_library();
                let arguments = &self.stacks.values()[first..first + argc];
                natives.call(index, heap, arguments)?
            }
            Err(_) => return Ok(false),
        };
        self.stacks[operator_at] = value;
        Ok(true)
    }

    /// Starts `call`, a call of a native procedure whose `argc` arguments lie
    /// on top of the stack, where `place` says, as [`Vm::call`] does.
    fn start_native(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        call: NativeCall,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        match call {
            NativeCall::Function(function) => self.apply_native(heap, &function, argc, place),
            NativeCall::Values(delivering) => {
                let count = self.produce(heap, delivering, argc)?;
                self.hand_over(heap, count, place)
            }
            NativeCall::Loop(kind) => {
                let site = self.site_at(heap, place);
                let start = self.admit(place)?;
                self.loop_frame(heap, kind, argc, site, start)
            }
            NativeCall::Control(call) => {
                if let Place::InPlace = place
                    && let ControlCall::Continuation = call
                    && let Some(escape) = self.escape_below()
                {
                    // The continuation of this call is the continuation
                    // frame's, so its escape procedure is the one to pass.
                    self.stacks.end_keeping(argc + 1);
                    let operator_at = self.operator_at(argc);
                    self.stacks[operator_at] = self.stacks[operator_at + 1];
                    self.stacks[operator_at + 1] = escape;
                    return self.call_native(heap, natives, argc, Place::Above);
                }
                let site = self.site_at(heap, place);
                let start = self.admit_control(place, call)?;
                self.control_frame(heap, call, argc, site, start)
            }
            NativeCall::Evaluation(call) => {
                let site = self.site_at(heap, place);
                let start = self.admit(place)?;
                self.evaluation_frame(heap, call, argc, site, start);
                Ok(())
            }
            NativeCall::Operation(operation) => self.operate(heap, natives, operation, argc, place),
            NativeCall::Print(mode) => self.print(heap, mode, argc, place),
            NativeCall::Library(index) => {
                #[cfg(test)]
                self.count_library();
                let operator_at = self.operator_at(argc);
                let arguments = &self.stacks.values()[operator_at + 1..];
                let value = natives.call(index, heap, arguments)?;
                self.finish_native(operator_at, value, place);
                Ok(())
            }
            NativeCall::Extended => self.call_extended_native(heap, natives, argc, place),
        }
    }

    /// Calls the operator below the top `argc` values of the stack, a native
    /// that takes parameters, as [`Vm::start_native`] does: binds the
    /// arguments into [`Vm::bound`], then gives the native the view of them
    /// its formals lay out. Out of line, and reached from no
    /// path a native that takes its arguments as they are runs on: an arm
    /// for it in [`Vm::run_function`] costs every such call instructions.
    #[inline(never)]
    fn call_extended_native(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        let operator_at = self.operator_at(argc);
        let operator = self.stacks[operator_at];
        let Value::Native(native) = operator else {
            unreachable!("the operator is a native");
        };
        let NativeCode::Carried(Carried::Extended { formals, index, .. }) = heap.native(native)
        else {
            unreachable!("the native takes parameters");
        };
        let index = *index;
        if let Some(taken) = self.bind(formals, operator, argc)? {
            self.bound
                .extend_from_slice(&self.stacks.values()[operator_at + 1 + taken..]);
        }
        #[cfg(test)]
        self.count_library();
        let arguments = formals.bound(&self.bound);
        let value = natives.call_bound(index, heap, arguments)?;
        self.finish_native(operator_at, value, place);
        Ok(())
    }

    /// The site of a frame started where `place` says: the running frame's
    /// when it takes that frame's place.
    pub(super) fn site_at(&self, heap: &Heap, place: Place) -> Option<Site> {
        match place {
            Place::Above => None,
            Place::InPlace => {
                let frame = self.stacks.top().expect("a running VM has a frame");
                self.stacks.site(frame, heap)
            }
        }
    }

    /// Hands the top `count` values of the stack over as the values of a
    /// call made where `place` says, which ends the running frame when the
    /// call took its place.
    pub(super) fn hand_over(
        &mut self,
        heap: &mut Heap,
        count: usize,
        place: Place,
    ) -> Result<(), Error> {
        match place {
            Place::Above => self.deliver(heap, count),
            Place::InPlace => self.finish(heap, count),
        }
    }

    /// What the call of `native`, the operator below the top `argc` values
    /// of the stack, runs, and with how many arguments: a call of a port
    /// procedure that leaves its port out gains it as an argument, a call
    /// of `exit` without one gains `#t`, a call of `load` without an
    /// environment gains the one its native loads into, a call of a
    /// procedure that carries out an operation on a bound value gains it as
    /// the first argument, and a call of `error` has its arguments replaced
    /// with the error object it raises. Raises the
    /// wrong-number error when the native takes no call of `argc`
    /// arguments.
    fn native_call(
        &mut self,
        heap: &mut Heap,
        operator: Value,
        native: NativeHandle,
        mut argc: usize,
    ) -> Result<NativeResolution, Error> {
        let carried = match function(heap.native(native), native, argc) {
            Ok(function) => {
                return Ok(NativeResolution::Call(NativeCall::Function(function), argc));
            }
            Err(carried) => carried,
        };
        let call = match (carried, argc) {
            (Carried::Protocol { protocol, .. }, _) => {
                let operator_at = self.operator_at(argc);
                let arguments = &self.stacks.values()[operator_at + 1..];
                match (*protocol, arguments) {
                    (Protocol::Apply, [_, _, ..]) => {
                        return Ok(NativeResolution::Spread(self.spread(heap, argc)?));
                    }
                    (
                        Protocol::Loop(
                            kind @ (Loop::List(ListLoop::Map | ListLoop::ForEach)
                            | Loop::Indexed(..)),
                        ),
                        [_, _, ..],
                    )
                    | (
                        Protocol::Loop(kind @ Loop::List(ListLoop::Member | ListLoop::Assoc)),
                        [_, _, _],
                    ) => NativeCall::Loop(kind),
                    (Protocol::Values, _) => NativeCall::Values(Delivering::Arguments),
                    (Protocol::TwoValues(function), arguments) => {
                        let values = function.call(arguments, &operator)?;
                        self.stacks.cut_values(operator_at + 1);
                        self.stacks.extend(values);
                        argc = values.len();
                        NativeCall::Values(Delivering::Arguments)
                    }
                    (Protocol::CallWithValues, [_, _]) => {
                        NativeCall::Control(ControlCall::CallWithValues)
                    }
                    (Protocol::WithExceptionHandler, [_, _]) => {
                        NativeCall::Control(ControlCall::Handler(Handler::Procedure))
                    }
                    (Protocol::Guard, [_, _]) => {
                        NativeCall::Control(ControlCall::Handler(Handler::Guard))
                    }
                    (Protocol::Raise(raise), [_]) => NativeCall::Control(ControlCall::Raise(raise)),
                    (Protocol::Error, &[message, ref irritants @ ..]) => {
                        let error_object = crate::control::error(heap, message, irritants);
                        self.stacks.cut_values(operator_at + 1);
                        self.stacks.push(error_object);
                        argc = 1;
                        NativeCall::Control(ControlCall::Raise(Raise::NonContinuable))
                    }
                    (Protocol::CallWithCurrentContinuation, [_]) => {
                        NativeCall::Control(ControlCall::Continuation)
                    }
                    (Protocol::DynamicWind, [_, _, _]) => NativeCall::Control(ControlCall::Wind),
                    (Protocol::MakeParameter, &[value]) => {
                        NativeCall::Values(Delivering::NewParameter(value))
                    }
                    (Protocol::MakeParameter, [_, _]) => {
                        NativeCall::Control(ControlCall::MakeParameter)
                    }
                    (Protocol::Parameterize, [_, ..]) => {
                        NativeCall::Control(ControlCall::Parameterize)
                    }
                    (Protocol::Eval, [_, _]) => NativeCall::Evaluation(EvaluationCall::Eval),
                    (Protocol::Environment, _) => {
                        NativeCall::Evaluation(EvaluationCall::Environment)
                    }
                    (Protocol::CallWithPort, [_, _]) => {
                        NativeCall::Control(ControlCall::Port(PortCall::Given))
                    }
                    (Protocol::CallWithFile(direction), [_, _]) => {
                        NativeCall::Control(ControlCall::Port(PortCall::Opened(direction)))
                    }
                    (Protocol::Exit(exit), []) => {
                        self.stacks.push(Value::Bool(true));
                        argc = 1;
                        NativeCall::Control(ControlCall::Exit(exit))
                    }
                    (Protocol::Exit(exit), [_]) => NativeCall::Control(ControlCall::Exit(exit)),
                    (Protocol::Force, &[argument]) => match argument {
                        Value::Promise(promise) => match heap.promise_state(promise) {
                            PromiseState::Forced(value) => {
                                NativeCall::Values(Delivering::Itself(value))
                            }
                            PromiseState::Delay(_) | PromiseState::DelayForce(_) => {
                                NativeCall::Control(ControlCall::Force)
                            }
                        },
                        other => NativeCall::Values(Delivering::Itself(other)),
                    },
                    (Protocol::Operation(operation), arguments)
                        if operation.accepts(arguments.len()) =>
                    {
                        NativeCall::Operation(operation)
                    }
                    _ => return Err(Error::wrong_number_of_arguments(operator, argc)),
                }
            }
            // A call that leaves the port out, or a print, which the VM
            // carries out whether the port is given or not.
            (Carried::Defaulting(defaulting), _) => {
                let function = defaulting.function();
                let given = argc;
                if argc == function.at() {
                    let port = self.read_parameter(heap, defaulting.parameter());
                    self.stacks.push(port);
                    argc += 1;
                }
                match function.run() {
                    PortRun::Direct(direct) => NativeCall::Function(Function::Direct(direct)),
                    PortRun::Print(mode) if function.accepts(given) => NativeCall::Print(mode),
                    PortRun::Print(_) => {
                        return Err(Error::wrong_number_of_arguments(operator, argc));
                    }
                }
            }
            (
                Carried::Binding {
                    parameter,
                    direction,
                    ..
                },
                2,
            ) => {
                self.stacks.push(Value::Native(*parameter));
                argc += 1;
                NativeCall::Control(ControlCall::Port(PortCall::Bound(*direction)))
            }
            (
                Carried::Bound {
                    operation, bound, ..
                },
                _,
            ) if operation.accepts_bound(argc) => {
                self.stacks.insert(self.operator_at(argc) + 1, *bound);
                argc += 1;
                NativeCall::Operation(*operation)
            }
            (&Carried::Load { environment, .. }, 1) => {
                self.stacks.push(Value::Environment(environment));
                argc += 1;
                NativeCall::Evaluation(EvaluationCall::Load)
            }
            (Carried::Load { .. }, 2) => NativeCall::Evaluation(EvaluationCall::Load),
            (Carried::Parameter { .. }, 0) => NativeCall::Values(Delivering::Parameter(native)),
            (Carried::Escape(continuation), _) => {
                if !self.live(*continuation) {
                    return Err(Error::inactive_continuation(operator));
                }
                NativeCall::Control(ControlCall::Escape)
            }
            (&Carried::Library { arity, index, .. }, _) if arity.accepts(argc) => {
                NativeCall::Library(index)
            }
            (Carried::Extended { .. }, _) => NativeCall::Extended,
            (
                Carried::Binding { .. }
                | Carried::Parameter { .. }
                | Carried::Bound { .. }
                | Carried::Load { .. }
                | Carried::Library { .. },
                _,
            ) => {
                return Err(Error::wrong_number_of_arguments(operator, argc));
            }
        };
        Ok(NativeResolution::Call(call, argc))
    }

    /// Replaces the call of `apply` whose `argc` arguments lie on top of the
    /// stack with the call it makes, and returns that call's argument count.
    /// The first argument takes `apply`'s index, so the call's value lands
    /// where `apply`'s would, and the elements of the last argument take
    /// its place. They go on the stack and into no heap object, so a rest
    /// parameter of the callee is a list of its own.
    fn spread(&mut self, heap: &Heap, argc: usize) -> Result<usize, Error> {
        let operator_at = self.operator_at(argc);
        let list = self.stacks.pop();
        self.stacks.remove(operator_at);
        let mut pairs = lists::pairs(list);
        while let Some(pair) = pairs.next(heap) {
            self.stacks.push(heap.car(pair?));
        }
        Ok(self.stacks.height() - operator_at - 1)
    }
}

/// The code of a native call, held without allocating. Its own tag byte
/// keeps a call from decoding the variant out of `Direct`'s tag.
#[repr(u8)]
pub(super) enum Function {
    /// A builtin's function, which runs without the VM.
    Direct(Direct),
    /// A closure, which runs without the VM.
    Closed(Rc<Closed>),
    /// A record procedure, which [`records::call`] runs.
    Record(NativeHandle),
}

impl Function {
    /// The value of the call of this code, the code of the procedure
    /// `operator`, with `arguments`, or the error it raises.
    #[inline(always)]
    pub(super) fn run(
        &self,
        heap: &mut Heap,
        arguments: &[Value],
        operator: &Value,
    ) -> Result<Value, Error> {
        match self {
            &Self::Direct(direct) => direct.call(heap, arguments, operator),
            Self::Closed(closed) => call_closed(closed, heap, arguments, operator),
            Self::Record(procedure) => records::call(heap, *procedure, arguments),
        }
    }
}

/// What a call of `native`, whose code is `code`, with `argc` arguments
/// runs without the VM, or the code the VM carries such a call out by.
#[inline(always)]
fn function(code: &NativeCode, native: NativeHandle, argc: usize) -> Result<Function, &Carried> {
    match code {
        &NativeCode::Function { function, .. } => Ok(Function::Direct(function)),
        NativeCode::Closed { closed, .. } => Ok(Function::Closed(Rc::clone(closed))),
        NativeCode::Record { .. } => Ok(Function::Record(native)),
        NativeCode::Carried(carried) => carried.direct(argc).map(Function::Direct).ok_or(carried),
    }
}

/// What a call of a native procedure runs.
enum NativeCall {
    Function(Function),
    /// A builtin that completes without a frame and leaves its values in
    /// place of its operator and arguments.
    Values(Delivering),
    /// A loop builtin, which runs in a loop frame.
    Loop(Loop),
    /// A builtin that runs in a control frame.
    Control(ControlCall),
    /// `eval`, `environment` or `load`, which run in an evaluation frame.
    Evaluation(EvaluationCall),
    /// An operation, which runs in an operation frame once it needs one.
    Operation(Operation),
    /// A native of a library of natives, the interpreter's native of this
    /// index, which runs with the context of the run.
    Library(usize),
    /// Such a native that takes parameters, which its call binds.
    Extended,
    /// `write`, `write-shared`, `write-simple` or `display` in this mode,
    /// with its port, which runs in a print frame once it takes more than
    /// a round.
    Print(PrintMode),
}

/// What resolving the call of a native procedure finds.
enum NativeResolution {
    /// The call runs this with that many arguments.
    Call(NativeCall, usize),
    /// The procedure is `apply`, whose call the call it makes replaced, with
    /// that many arguments.
    Spread(usize),
}

/// The binding of the arguments of a call of `operator` into the slots of
/// its extended formals, by SRFI 89's procedure. Each section takes the
/// arguments from where the one before it stopped.
struct Binding<'a> {
    formals: &'a ExtendedFormals,
    operator: Value,
    arguments: &'a [Value],
    /// Every slot but the rest list.
    slots: &'a mut [Value],
}

impl Binding<'_> {
    /// Binds the positional section to the arguments from the index `next`
    /// on: each required parameter takes one, and each optional one the
    /// next if there is one. Returns the index of the first it leaves.
    fn positional(&mut self, mut next: usize) -> Result<usize, Error> {
        let formals = self.formals;
        let Some(required) = self.arguments.get(next..next + formals.required) else {
            return Err(Error::wrong_number_of_arguments(
                self.operator,
                self.arguments.len(),
            ));
        };
        for (index, &value) in required.iter().enumerate() {
            self.slots[formals.required_slot(index)] = value;
        }
        next += formals.required;
        for index in 0..formals.optional {
            let slots = formals.optional_slots(index);
            let supplied = self.arguments.get(next).copied();
            if let Some(value) = supplied {
                self.slots[slots.value] = value;
                next += 1;
            }
            self.slots[slots.supplied] = Value::Bool(supplied.is_some());
        }
        Ok(next)
    }

    /// Binds the named section to the arguments from the index `next` on:
    /// while one is a keyword object, it and the argument after it supply
    /// the named formal of its name. Returns the index of the first
    /// argument it leaves. Formals without named formals have no named
    /// section, so it takes no argument and a keyword object stays an
    /// ordinary one.
    fn named(&mut self, mut next: usize) -> Result<usize, Error> {
        let formals = self.formals;
        if formals.named.is_empty() {
            return Ok(next);
        }
        let mut required_supplied = 0;
        while let Some(&keyword @ Value::Keyword(name)) = self.arguments.get(next) {
            let Some(&value) = self.arguments.get(next + 1) else {
                return Err(Error::keyword_argument_without_value(
                    self.operator,
                    keyword,
                ));
            };
            let Some(index) = formals.named.iter().position(|formal| formal.name == name) else {
                return Err(Error::unknown_keyword_argument(self.operator, keyword));
            };
            let slots = formals.named_slots(index);
            if let Value::Bool(true) = self.slots[slots.supplied] {
                return Err(Error::keyword_argument_given_twice(self.operator, keyword));
            }
            self.slots[slots.value] = value;
            self.slots[slots.supplied] = Value::Bool(true);
            required_supplied += usize::from(formals.named[index].required);
            next += 2;
        }
        if required_supplied < formals.required_named() {
            let (_, formal) = formals
                .named
                .iter()
                .enumerate()
                .find(|&(index, formal)| {
                    formal.required
                        && matches!(
                            self.slots[formals.named_slots(index).supplied],
                            Value::Bool(false)
                        )
                })
                .expect("a required named formal was left out");
            return Err(Error::missing_keyword_argument(
                self.operator,
                Value::Keyword(formal.name),
            ));
        }
        Ok(next)
    }
}
