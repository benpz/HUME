//! Control frames: how the VM carries out the builtins that call procedures
//! back and may end with a call in their own place, such as
//! `call-with-values`, `call/cc` and `dynamic-wind`, and the call of an
//! escape procedure. The frames of the exception builtins and the failing
//! frame are in `exception`.
//!
//! A control frame's slots are the call's arguments, then the Scheme values
//! the frame keeps. Above them lie a call's operator and arguments while it
//! runs, then the values it delivered. The activation holds the frame's
//! kind with the stage it has reached, which names what the next round
//! does, and the state the frame keeps that is no Scheme value: the dynamic
//! environment of its call, a driver's leaving state, the binding a
//! parameterize frame converts. Every stack slot holds a Scheme value.
//!
//! `call-with-values` keeps nothing past its producer and consumer. Its
//! first round calls the producer with no arguments, so the values it
//! delivers land right above the consumer; its second calls the consumer
//! with them in place of the frame. §6.10: "The continuation for the call
//! to consumer is the continuation of the call to call-with-values."
//!
//! A continuation frame's slots are `call/cc`'s procedure, then the escape
//! procedure its first round makes and calls the procedure with; its second
//! delivers the procedure's values. §6.10: the escape procedure "will
//! abandon whatever continuation is in effect at that later time and will
//! instead use the continuation that was in effect when the escape
//! procedure was created."
//!
//! A wind frame's slots are the before, thunk and after procedures, and its
//! activation keeps the dynamic environment of its call. Its rounds call
//! before, link the frame as the innermost wind and call thunk, restore
//! that environment and call after above the thunk's values, then deliver
//! those. §6.10: "The before and after thunks are called in the same
//! dynamic environment as the call to dynamic-wind."
//!
//! A driver that leaves winds, an escape frame, a failing frame, an exit
//! frame or a raise frame on its way to a guard, keeps a leaving state in
//! its activation: its floor if any, a frame such that every frame above it
//! and below the driver lies in an extent already left, and the driver that
//! was innermost when it joined the drivers. To leave a wind it makes the
//! wind its floor, unlinks it and calls its after above itself. An escape
//! frame's slots are the escape procedure's arguments. It leaves each wind
//! linked since its `call/cc`, then cuts both stacks back to the
//! continuation frame and delivers its arguments there, in the environment
//! of the `call/cc`. §6.10: after "is called whenever it exits that dynamic
//! extent", and of two, "the after associated with the second (inner) call
//! to dynamic-wind is called first".
//!
//! A `make-parameter` frame, for a call with a converter, has the initial
//! value and the converter as its slots. Its first round calls the converter
//! on the value, its second makes the parameter object of what the converter
//! returned. §4.2.6: "Initially, this value is the value of (converter
//! init)".
//!
//! A force frame's one slot is the promise it forces. Each round calls the
//! thunk of the promise's state, or delivers the value of a state already
//! forced. The round after a thunk's call settles the promise with its
//! value, or, for `delay-force`, makes the promise do what the promise the
//! thunk returned does and share its state, so a chain of `delay-force`
//! promises runs in this frame and the frame of one thunk at a time. §4.2.5:
//! "forcing the result of delay-force will in effect result in a tail call to
//! (force expression)".
//!
//! An exit frame's slot is the status object, `#t` when the call has no
//! argument. For `exit`, each round leaves a wind as a failing frame does,
//! so every after thunk runs innermost first in its wind's environment,
//! with no handler called. When no wind is linked, or at once for
//! `emergency-exit`, the frame flushes the open output ports and the run
//! ends with the exit of the status. §6.14: `exit` "Runs all outstanding
//! dynamic-wind after procedures, terminates the running program";
//! `emergency-exit` "Terminates the program without running any outstanding
//! dynamic-wind after procedures".
//!
//! A port frame's slots are its call's two arguments, the port or the name of
//! the file to open, then the procedure, and for `with-input-from-file` and
//! `with-output-to-file` the current-port parameter to bind. Before any call
//! it raises when the procedure is no procedure or the port no port, and opens
//! the file when it has a name, so a failure to open raises with no frame
//! started. A frame that opened a file holds the port in the slot that held
//! the name. Its first round calls the procedure with the
//! port, or starts a parameterize frame that binds the parameter to the port
//! around a call of the procedure with no arguments. Its second runs only
//! when that call returned: it closes the port and delivers the call's
//! values. An escape or a raise out of the call leaves the frame without
//! it, so the port stays open. §6.13.1: `call-with-port` "calls proc with
//! port as an argument. If proc returns, then the port is closed
//! automatically and the values yielded by proc are returned. If proc does
//! not return, then the port must not be closed automatically unless it is
//! possible to prove that the port will never again be used for a read or
//! write operation."
//!
//! A parameterize frame's slots are the thunk, then each parameter with its
//! value, and its activation keeps the dynamic environment of its call and,
//! while a converter's call runs, the binding it converts. Its rounds call
//! the converter of each binding whose parameter has one, in order, on the
//! binding's value, and store what it returns there. A last one links the
//! frame as the innermost bindings and calls the thunk, and a final one
//! restores that environment and delivers the thunk's values. So no binding
//! is in effect before every one is converted, and leaving calls no
//! converter. §4.2.6: "calls to the parameters return the results of
//! passing the corresponding values to the conversion procedure", and "the
//! previous values of the parameters are restored without passing them to
//! the conversion procedure".

use super::dynamic::{Continuation, DynamicEnv};
use super::exception::{Handler, Handling, RaiseStage, Raising, Toward};
use super::room::{Place, Start};
use super::stacks::{Activation, ControlIndex, View};
use super::{Failed, Site, Stop, Vm};
use crate::code::{Exit, Raise};
use crate::embedding::Natives;
use crate::error::{Error, ExitStatus, Halt};
use crate::heap::{Heap, NativeHandle, PromiseState};
use crate::native::{Carried, NativeCode};
use crate::ports::{self, Content, Direction};
use crate::printer::{PrintMode, Printing};
use crate::value::{Value, procedure};

mod parameters;
mod winding;

pub(super) use parameters::{MakingParameter, Parameterizing};
use winding::{AFTER, BEFORE, THUNK};
pub(super) use winding::{Capture, Leave, Leaving, LeavingState, Winding};

/// A call of a builtin that runs in a control frame, as
/// [`Vm::control_frame`] starts it.
#[derive(Clone, Copy)]
pub(super) enum ControlCall {
    CallWithValues,
    /// `with-exception-handler`, or the call of a `guard` form's body.
    Handler(Handler),
    /// A call of `raise`, `raise-continuable` or `error`, or an error the
    /// VM raises.
    Raise(Raise),
    /// `call/cc`.
    Continuation,
    /// A call of an escape procedure.
    Escape,
    /// `dynamic-wind`.
    Wind,
    /// `exit` or `emergency-exit`.
    Exit(Exit),
    /// `make-parameter` with a converter.
    MakeParameter,
    /// The call of a `parameterize` form's procedure.
    Parameterize,
    /// `call-with-port` and the procedures that call with a file.
    Port(PortCall),
    /// `force` of a promise that is not yet forced.
    Force,
}

impl ControlCall {
    /// Whether the frame is a driver, which calls a handler or an after
    /// thunk above frames it does not remove first and is admitted by
    /// [`Vm::admit_driver`].
    pub(super) fn drives(self) -> bool {
        match self {
            Self::Raise(_) | Self::Escape | Self::Exit(_) => true,
            Self::CallWithValues
            | Self::Handler(_)
            | Self::Continuation
            | Self::Wind
            | Self::MakeParameter
            | Self::Parameterize
            | Self::Port(_)
            | Self::Force => false,
        }
    }
}

/// A control frame's activation.
pub(super) struct Controlling {
    pub(super) control: Control,
    /// The call the frame took the place of, if any.
    pub(super) site: Option<Site>,
}

/// A running control frame: its activation, and the stack index its slots
/// start at.
#[derive(Clone, Copy)]
pub(super) struct ControlFrame {
    pub(super) control: ControlIndex,
    pub(super) base: usize,
}

/// A control frame's kind, with the stage it has reached and the state it
/// keeps.
pub(super) enum Control {
    CallWithValues(CallWithValues),
    /// `with-exception-handler`, or the call of a `guard` form's body.
    Handler {
        handler: Handler,
        stage: Handling,
        /// The dynamic environment of the frame's call.
        outer: DynamicEnv,
    },
    /// A raise: a call of `raise`, `raise-continuable` or `error`, or an
    /// error the VM raises.
    Raise(Raising),
    /// `call/cc`.
    Continuation(Capture),
    /// A driver that leaves winds and calls their afters before it goes
    /// on as its `kind` says.
    Leave {
        kind: Leave,
        stage: Leaving,
        leaving: LeavingState,
    },
    /// `dynamic-wind`.
    Wind {
        stage: Winding,
        /// The dynamic environment of the frame's call.
        outer: DynamicEnv,
    },
    /// `make-parameter` with a converter.
    MakeParameter(MakingParameter),
    /// The call of a `parameterize` form's procedure, with `bindings`
    /// bindings.
    Parameterize {
        stage: Parameterizing,
        bindings: usize,
        /// The dynamic environment of the frame's call.
        outer: DynamicEnv,
    },
    /// `call-with-port` and the procedures that call with a file.
    Port(PortCall, Porting),
    /// `force` of a promise that is not yet forced.
    Force(Forcing),
    /// A print in progress, which each round takes a part of to its port.
    Print(Box<Printing>),
}

impl Control {
    /// The dynamic environment of the call of the frame, a wind, handler or
    /// parameterize frame.
    fn environment(&self) -> DynamicEnv {
        match self {
            Control::Wind { outer, .. }
            | Control::Handler { outer, .. }
            | Control::Parameterize { outer, .. } => *outer,
            Control::CallWithValues(_)
            | Control::Raise(_)
            | Control::Continuation(_)
            | Control::Leave { .. }
            | Control::MakeParameter(_)
            | Control::Port(..)
            | Control::Print(_)
            | Control::Force(_) => {
                unreachable!("only a wind, handler or parameterize frame keeps an environment")
            }
        }
    }

    /// The leaving state of the frame, a driver among those in
    /// [`Vm::leaving`].
    fn leaving(&self) -> LeavingState {
        match self {
            Control::Leave { leaving, .. }
            | Control::Raise(Raising {
                stage:
                    RaiseStage::Leave(Toward { leaving, .. })
                    | RaiseStage::Select(Toward { leaving, .. })
                    | RaiseStage::Reenter(Toward { leaving, .. }),
                ..
            }) => *leaving,
            Control::CallWithValues(_)
            | Control::Handler { .. }
            | Control::Raise(Raising {
                stage: RaiseStage::Dispatch | RaiseStage::Handled,
                ..
            })
            | Control::Continuation(_)
            | Control::Wind { .. }
            | Control::MakeParameter(_)
            | Control::Parameterize { .. }
            | Control::Port(..)
            | Control::Print(_)
            | Control::Force(_) => {
                unreachable!("only a driver that leaves winds keeps a leaving state")
            }
        }
    }

    /// The leaving state of the frame, a driver that leaves winds.
    fn leaving_mut(&mut self) -> &mut LeavingState {
        match self {
            Control::Leave { leaving, .. }
            | Control::Raise(Raising {
                stage:
                    RaiseStage::Leave(Toward { leaving, .. })
                    | RaiseStage::Select(Toward { leaving, .. })
                    | RaiseStage::Reenter(Toward { leaving, .. }),
                ..
            }) => leaving,
            Control::CallWithValues(_)
            | Control::Handler { .. }
            | Control::Raise(Raising {
                stage: RaiseStage::Dispatch | RaiseStage::Handled,
                ..
            })
            | Control::Continuation(_)
            | Control::Wind { .. }
            | Control::MakeParameter(_)
            | Control::Parameterize { .. }
            | Control::Port(..)
            | Control::Print(_)
            | Control::Force(_) => {
                unreachable!("only a driver that leaves winds keeps a leaving state")
            }
        }
    }

    /// Moves the frame, a driver that leaves winds, to the stage that drops
    /// the value of the after it calls next.
    fn await_after(&mut self) {
        match self {
            Control::Leave { stage, .. } => *stage = Leaving::After,
            Control::Raise(raising) => raising.advance(RaiseStage::Leave),
            Control::CallWithValues(_)
            | Control::Handler { .. }
            | Control::Continuation(_)
            | Control::Wind { .. }
            | Control::MakeParameter(_)
            | Control::Parameterize { .. }
            | Control::Port(..)
            | Control::Print(_)
            | Control::Force(_) => unreachable!("only a driver that leaves winds calls an after"),
        }
    }
}

/// Which builtin a port frame is the call of.
#[derive(Clone, Copy)]
pub(super) enum PortCall {
    /// `call-with-port`: the first argument is the port.
    Given,
    /// `call-with-input-file` or `call-with-output-file`: the first
    /// argument names the file whose port, opened in that direction, the
    /// procedure is called with.
    Opened(Direction),
    /// `with-input-from-file` or `with-output-to-file`: as `Opened`, and
    /// the procedure is called with no arguments while the frame's third
    /// slot, a current-port parameter, is bound to the port.
    Bound(Direction),
}

impl PortCall {
    /// How many slots the frame has.
    fn slots(self) -> usize {
        match self {
            Self::Given | Self::Opened(_) => PORT_SLOTS,
            Self::Bound(_) => BOUND_SLOTS,
        }
    }
}

/// The stage of a port frame.
#[derive(Clone, Copy)]
pub(super) enum Porting {
    /// The next round calls the procedure.
    Call,
    /// The procedure's call is running, or its values lie above the frame's
    /// slots: the next round closes the port and delivers them.
    Return,
}

/// The slot of the value a print frame prints.
const PRINTED: usize = 0;

/// The slot of the port a print frame prints to.
const PRINTED_TO: usize = 1;

/// The slot of a port frame's port, which holds the file name until the
/// frame opens the file.
const PORT: usize = 0;
/// The slot of a port frame's procedure.
const CALLED: usize = 1;
/// How many slots a port frame that binds nothing has.
const PORT_SLOTS: usize = 2;
/// The slot of the current-port parameter a port frame binds.
const BOUND: usize = 2;
/// How many slots a port frame that binds a parameter has.
const BOUND_SLOTS: usize = 3;

/// The slot of an exit frame's status object.
const STATUS: usize = 0;

/// The stage of a force frame.
#[derive(Clone, Copy)]
pub(super) enum Forcing {
    /// The next round is the frame's first.
    Step,
    /// The call of the promise's thunk is running, or its value lies on
    /// top: the next round settles the promise with it, as the thunk's
    /// value when `chains` is false, and as the promise to force in its
    /// place when it is true. A force of the same promise inside the thunk
    /// may have changed the promise's state since the call.
    Update { chains: bool },
}

/// The slot of a force frame's promise.
const FORCED: usize = 0;

/// The stage of a `call-with-values` frame.
#[derive(Clone, Copy)]
pub(super) enum CallWithValues {
    /// The next round calls the producer.
    Produce,
    /// The producer's call is running, or its values lie above the
    /// consumer: the next round calls the consumer with them.
    Consume,
}

/// The slot of `call-with-values`'s producer.
const PRODUCER: usize = 0;
/// The slot of `call-with-values`'s consumer.
const CONSUMER: usize = 1;
/// How many slots a `call-with-values` frame has.
const CALL_WITH_VALUES_SLOTS: usize = 2;

/// The slot of `make-parameter`'s initial value.
const INIT: usize = 0;
/// The slot of `make-parameter`'s converter.
const CONVERTER: usize = 1;

/// The slot of a parameterize frame's thunk.
const BODY: usize = 0;

/// The slot of the parameter of the binding `binding` of a parameterize
/// frame, whose value is the next slot. For the frame's count of bindings,
/// it is its count of slots.
fn parameter_slot(binding: usize) -> usize {
    1 + 2 * binding
}

impl Controlling {
    /// Whether the call the frame awaits may deliver any number of values,
    /// not one alone.
    pub(super) fn takes_any_count(&self) -> bool {
        match self.control {
            Control::CallWithValues(CallWithValues::Consume)
            | Control::Handler {
                stage: Handling::Return,
                ..
            }
            | Control::Raise(Raising {
                stage: RaiseStage::Handled,
                ..
            })
            | Control::Continuation(Capture::Return(_))
            | Control::Wind {
                stage: Winding::Exit,
                ..
            }
            | Control::Parameterize {
                stage: Parameterizing::Return,
                ..
            }
            | Control::Port(_, Porting::Return) => true,
            Control::Force(Forcing::Update { .. }) => false,
            Control::Wind {
                stage: Winding::Enter | Winding::Return,
                ..
            }
            | Control::Raise(Raising {
                stage: RaiseStage::Leave(_) | RaiseStage::Select(_) | RaiseStage::Reenter(_),
                ..
            })
            | Control::MakeParameter(MakingParameter::Make)
            | Control::Parameterize {
                stage: Parameterizing::Converted { .. },
                ..
            }
            | Control::Leave {
                stage: Leaving::After,
                ..
            } => false,
            Control::CallWithValues(CallWithValues::Produce)
            | Control::Handler {
                stage: Handling::Call,
                ..
            }
            | Control::Raise(Raising {
                stage: RaiseStage::Dispatch,
                ..
            })
            | Control::Continuation(Capture::Call)
            | Control::Wind {
                stage: Winding::Before,
                ..
            }
            | Control::Leave {
                stage: Leaving::Start,
                ..
            }
            | Control::MakeParameter(MakingParameter::Call)
            | Control::Parameterize {
                stage: Parameterizing::Convert,
                ..
            }
            | Control::Port(_, Porting::Call)
            | Control::Force(Forcing::Step)
            | Control::Print(_) => {
                unreachable!("a control frame awaits no call before a round that makes one")
            }
        }
    }
}

impl Vm {
    /// The control frame of `call`, whose `argc` arguments lie on top of
    /// the stack, after pushing the values it keeps, as `start` admitted
    /// it. `site` is the call, when the frame takes the place of the frame
    /// that made it. Raises when an argument the builtin calls is no
    /// procedure, before any call. A driver that leaves winds joins the
    /// drivers as it starts.
    pub(super) fn control_frame(
        &mut self,
        heap: &mut Heap,
        call: ControlCall,
        argc: usize,
        site: Option<Site>,
        start: Start,
    ) -> Result<(), Error> {
        let base = self.stacks.height() - argc;
        let control = match call {
            ControlCall::CallWithValues => {
                self.check_procedures(base, &[PRODUCER, CONSUMER])?;
                Control::CallWithValues(CallWithValues::Produce)
            }
            ControlCall::Handler(handler) => self.install_handler(base, handler)?,
            ControlCall::Raise(raise) => {
                self.raise_frame(raise, site, start);
                return Ok(());
            }
            ControlCall::Continuation => Control::Continuation(Capture::Call),
            ControlCall::Escape => self.leave(Leave::Escape { argc }, &start),
            ControlCall::Wind => {
                self.check_procedures(base, &[BEFORE, THUNK, AFTER])?;
                Control::Wind {
                    stage: Winding::Before,
                    outer: self.environment,
                }
            }
            ControlCall::MakeParameter => Control::MakeParameter(MakingParameter::Call),
            ControlCall::Force => Control::Force(Forcing::Step),
            ControlCall::Parameterize => {
                let bindings = (argc - 1) / 2;
                self.check_parameters(heap, base, bindings)?;
                Control::Parameterize {
                    stage: Parameterizing::Convert,
                    bindings,
                    outer: self.environment,
                }
            }
            ControlCall::Port(call) => {
                self.prepare_port(heap, base, call)?;
                Control::Port(call, Porting::Call)
            }
            ControlCall::Exit(exit) => self.leave(Leave::Exit(exit), &start),
        };
        let activation = Activation::Control(Controlling { control, site });
        self.start(base, activation, start);
        Ok(())
    }

    /// Raises `not a procedure` about the value of the first of `slots`
    /// of the frame whose slots start at the stack index `base` that holds
    /// no procedure.
    pub(super) fn check_procedures(&self, base: usize, slots: &[usize]) -> Result<(), Error> {
        slots
            .iter()
            .try_for_each(|slot| procedure(self.stacks[base + slot]).map(drop))
    }

    /// Runs one round of `frame`, the running frame.
    pub(super) fn control_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        frame: ControlFrame,
    ) -> Result<(), Stop> {
        let ControlFrame { control, base } = frame;
        match self.stacks.controlling(control).control {
            Control::CallWithValues(CallWithValues::Produce) => {
                self.stacks.controlling(control).control =
                    Control::CallWithValues(CallWithValues::Consume);
                let producer = self.stacks[base + PRODUCER];
                Ok(self.call_above(heap, natives, producer, [])?)
            }
            Control::CallWithValues(CallWithValues::Consume) => {
                let count = self.stacks.height() - (base + CALL_WITH_VALUES_SLOTS);
                Ok(self.call(heap, natives, count, Place::InPlace)?)
            }
            Control::Handler {
                handler,
                stage,
                outer,
            } => Ok(self.handler_round(heap, natives, frame, handler, stage, outer)?),
            Control::Raise(Raising {
                raise,
                stage,
                raised_in,
                ..
            }) => self.raise_round(heap, natives, frame, raise, stage, raised_in),
            Control::Continuation(stage) => {
                Ok(self.continuation_round(heap, natives, frame, stage)?)
            }
            Control::Wind { stage, outer } => {
                Ok(self.wind_round(heap, natives, frame, stage, outer)?)
            }
            Control::Leave { kind, stage, .. } => {
                if let Leaving::After = stage {
                    self.stacks.pop();
                }
                match kind {
                    Leave::Escape { argc } => Ok(self.escape_round(heap, natives, frame, argc)?),
                    Leave::Failing => self.failing_round(heap, natives, frame),
                    Leave::Exit(exit) => self.exit_round(heap, natives, frame, exit),
                }
            }
            Control::MakeParameter(stage) => {
                Ok(self.make_parameter_round(heap, natives, frame, stage)?)
            }
            Control::Parameterize {
                stage,
                bindings,
                outer,
            } => Ok(self.parameterize_round(heap, natives, frame, stage, bindings, outer)?),
            Control::Port(call, stage) => Ok(self.port_round(heap, natives, frame, call, stage)?),
            Control::Force(stage) => Ok(self.force_round(heap, natives, frame, stage)?),
            Control::Print(_) => Ok(self.print_round(heap, frame)?),
        }
    }

    /// Prints the value below the top value of the stack, its port, in
    /// `mode`, for a call made where `place` says, once the ceiling admits
    /// a print frame there: a round of the print at once, after which the
    /// unspecified value takes the place of the call when the print has
    /// ended, as a native's value does, and the print frame for the rounds
    /// left otherwise. A print the ceiling refuses writes nothing, however
    /// short. None of the four prints is a direct call, so each runs here,
    /// and the safe point and the interrupt check run between two rounds of
    /// one that goes on.
    pub(super) fn print(
        &mut self,
        heap: &mut Heap,
        mode: PrintMode,
        argc: usize,
        place: Place,
    ) -> Result<(), Error> {
        let start = self.admit(place)?;
        let base = self.stacks.height() - argc;
        let port = self.stacks[base + PRINTED_TO];
        let mut printing = Printing::new(heap, self.stacks[base + PRINTED], mode);
        if ports::print_round(heap, port, &mut printing)? {
            self.finish_native(base - 1, Value::Unspecified, place);
            return Ok(());
        }
        let site = self.site_at(heap, place);
        let control = Control::Print(Box::new(printing));
        self.start(
            base,
            Activation::Control(Controlling { control, site }),
            start,
        );
        Ok(())
    }

    /// Takes the next part of the print of a print frame whose slots start
    /// at the stack index `base` to its port, and ends the frame once the
    /// print has ended.
    fn print_round(
        &mut self,
        heap: &mut Heap,
        ControlFrame { control, base }: ControlFrame,
    ) -> Result<(), Error> {
        let port = self.stacks[base + PRINTED_TO];
        let Control::Print(printing) = &mut self.stacks.controlling(control).control else {
            unreachable!("a print round runs a print frame");
        };
        if ports::print_round(heap, port, printing)? {
            self.stacks.end_with(Value::Unspecified);
        }
        Ok(())
    }

    /// Checks the arguments of a port frame whose slots start at the stack
    /// index `base`, and opens the file when `call` names one, leaving the
    /// port in the slot of the name.
    fn prepare_port(&mut self, heap: &mut Heap, base: usize, call: PortCall) -> Result<(), Error> {
        self.check_procedures(base, &[CALLED])?;
        let direction = match call {
            PortCall::Given => {
                let port = self.stacks[base + PORT];
                return ports::check_port(port);
            }
            PortCall::Opened(direction) | PortCall::Bound(direction) => direction,
        };
        let name = self.stacks[base + PORT];
        let port = ports::open_file(heap, name, direction, Content::Textual)?;
        self.stacks[base + PORT] = port;
        Ok(())
    }

    /// Runs one round of the running frame, a port frame of `call` at
    /// `stage` whose slots start at the stack index `base`.
    fn port_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        call: PortCall,
        stage: Porting,
    ) -> Result<(), Error> {
        let port = self.stacks[base + PORT];
        if let Porting::Return = stage {
            let Value::Port(port) = port else {
                unreachable!("a port frame holds a port");
            };
            let count = self.stacks.height() - (base + call.slots());
            ports::close(heap, port)?;
            return self.finish(heap, count);
        }
        self.stacks.controlling(control).control = Control::Port(call, Porting::Return);
        let called = self.stacks[base + CALLED];
        if let PortCall::Bound(_) = call {
            // The parameterize frame's operator slot holds a placeholder,
            // which its values replace when it ends.
            let parameter = self.stacks[base + BOUND];
            self.stacks.extend([port, called, parameter, port]);
            let start = self.admit(Place::Above)?;
            return self.control_frame(heap, ControlCall::Parameterize, 3, None, start);
        }
        self.call_above(heap, natives, called, [port])
    }

    /// Runs one round of the running frame, an exit frame of `exit` whose
    /// slots start at the stack index `base`.
    fn exit_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        exit: Exit,
    ) -> Result<(), Stop> {
        if let Exit::Exit = exit
            && self.leave_toward(heap, natives, control, None)?
        {
            return Ok(());
        }
        let status = match self.stacks[base + STATUS] {
            Value::Bool(true) => ExitStatus::Success,
            Value::Fixnum(code) => ExitStatus::Code(code),
            _ => ExitStatus::Failure,
        };
        heap.flush_ports();
        Err(Stop::Fail(Failed(Halt::Exit(status))))
    }

    /// Runs one round of the running frame, a force frame at `stage` whose
    /// one slot, at the stack index `base`, is the promise being forced.
    fn force_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        stage: Forcing,
    ) -> Result<(), Error> {
        let Value::Promise(promise) = self.stacks[base + FORCED] else {
            unreachable!("a force frame holds a promise");
        };
        if let Forcing::Update { chains } = stage {
            let result = self.stacks.pop();
            if !matches!(heap.promise_state(promise), PromiseState::Forced(_)) {
                match (chains, result) {
                    (true, Value::Promise(chained)) => heap.promise_update(promise, chained),
                    (true, _) => return Err(Error::not_a_promise(result)),
                    (false, _) => heap.set_promise_state(promise, PromiseState::Forced(result)),
                }
            }
        }
        let (thunk, chains) = match heap.promise_state(promise) {
            PromiseState::Forced(value) => {
                self.stacks.end_with(value);
                return Ok(());
            }
            PromiseState::Delay(thunk) => (thunk, false),
            PromiseState::DelayForce(thunk) => (thunk, true),
        };
        self.stacks.controlling(control).control = Control::Force(Forcing::Update { chains });
        self.call_above(heap, natives, thunk, [])
    }
}
