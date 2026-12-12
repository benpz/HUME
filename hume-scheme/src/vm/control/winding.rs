//! Continuations and `dynamic-wind`: capturing and escaping to a
//! continuation, and running the winds a jump leaves and reenters.

use super::*;

impl Vm {
    /// Runs one round of the running frame, a continuation frame at `stage`
    /// whose slots start at the stack index `base`.
    pub(super) fn continuation_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        stage: Capture,
    ) -> Result<(), Error> {
        match stage {
            Capture::Call => {
                let id = self.continuations;
                self.continuations += 1;
                let continuation = Continuation {
                    frame: self.stacks.frame_count() - 1,
                    id,
                    environment: self.environment,
                };
                let escape =
                    heap.alloc_native_slot(NativeCode::Carried(Carried::Escape(continuation)));
                self.stacks.controlling(control).control =
                    Control::Continuation(Capture::Return(id));
                let escape = Value::Native(escape);
                let procedure = self.stacks[base + PROCEDURE];
                self.stacks.extend([escape, procedure, escape]);
                self.call(heap, natives, 1, Place::Above)
            }
            Capture::Return(_) => {
                let count = self.stacks.height() - (base + CONTINUATION_SLOTS);
                self.finish(heap, count)
            }
        }
    }

    /// The escape procedure of the frame directly below the running frame,
    /// when that frame is a continuation frame, which then awaits the
    /// running frame's values.
    pub(in crate::vm) fn escape_below(&self) -> Option<Value> {
        let below = self.stacks.get(self.stacks.frame_count().checked_sub(2)?)?;
        match self.stacks.view(below) {
            View::Control(Controlling {
                control: Control::Continuation(Capture::Return(_)),
                ..
            }) => Some(self.stacks[below.base + ESCAPE]),
            _ => None,
        }
    }

    /// Runs one round of the running frame, an escape frame with `argc`
    /// arguments, whose slots start at the stack index `base`.
    pub(super) fn escape_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        argc: usize,
    ) -> Result<(), Error> {
        let Value::Native(escape) = self.stacks[base - 1] else {
            unreachable!("an escape frame's operator is its escape procedure");
        };
        let NativeCode::Carried(Carried::Escape(continuation)) = *heap.native(escape) else {
            unreachable!("an escape frame's operator is its escape procedure");
        };
        if self.leave_toward(heap, natives, control, continuation.environment.winds)? {
            return Ok(());
        }
        self.drop_frames(continuation.frame, base..base + argc);
        self.environment = continuation.environment;
        self.deliver(heap, argc)
    }

    /// The control of a driver of `kind` about to start as `start` admitted
    /// it, which joins [`Vm::leaving`] as the innermost driver.
    pub(in crate::vm) fn leave(&mut self, kind: Leave, start: &Start) -> Control {
        Control::Leave {
            kind,
            stage: Leaving::Start,
            leaving: self.join_leaving(self.index_of(start)),
        }
    }

    /// Makes the driver frame that leaves winds at the index `driver`, the
    /// running frame or the frame about to start there, the innermost
    /// driver, with no floor yet, and returns its leaving state.
    pub(in crate::vm) fn join_leaving(&mut self, driver: usize) -> LeavingState {
        let state = LeavingState {
            floor: None,
            previous: self.leaving,
        };
        self.leaving = Some(driver);
        state
    }

    /// The leaving state of the driver frame at the index `driver`.
    pub(in crate::vm) fn leaving_state(&self, driver: usize) -> LeavingState {
        let View::Control(controlling) = self.stacks.view(self.stacks.frame(driver)) else {
            unreachable!("a driver is a control frame");
        };
        controlling.control.leaving()
    }

    /// Makes the frame at the index `floor` the floor of the running frame,
    /// the driver that leaves winds whose kind names `control`.
    pub(in crate::vm) fn set_floor(&mut self, control: ControlIndex, floor: usize) {
        self.stacks.controlling(control).control.leaving_mut().floor = Some(floor);
    }

    /// Leaves the innermost linked wind for the running frame, the driver
    /// that leaves winds whose kind names `control`, unless the linked winds are `target`, those of
    /// where it goes. Returns whether it left one: then it has moved the
    /// frame to the stage that drops the after's value, made the wind its
    /// floor, restored the environment of the wind's call, which unlinks
    /// it, and called its after above the driver. §6.10: after "is called
    /// whenever it exits that dynamic extent".
    pub(in crate::vm) fn leave_toward(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        control: ControlIndex,
        target: Option<usize>,
    ) -> Result<bool, Error> {
        if self.environment.winds == target {
            return Ok(false);
        }
        let wind = self
            .environment
            .winds
            .expect("a driver leaves a wind only while one is linked");
        self.stacks.controlling(control).control.await_after();
        self.call_wind_thunk(heap, natives, control, wind, AFTER)?;
        Ok(true)
    }

    /// Enters again the wind frame at the index `wind` for the running
    /// frame, the driver that leaves winds whose kind names `control`: makes that wind its floor and
    /// calls its before above the driver in the environment of the wind's
    /// call. §6.10: before "is called whenever execution enters the dynamic
    /// extent of the call to thunk".
    pub(in crate::vm) fn reenter_wind(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        control: ControlIndex,
        wind: usize,
    ) -> Result<(), Error> {
        self.call_wind_thunk(heap, natives, control, wind, BEFORE)
    }

    /// Makes the wind frame at the index `wind` the floor of the running
    /// driver, whose kind names `control`, and calls the wind's procedure in `slot` above the driver, in
    /// the environment of the wind's call.
    fn call_wind_thunk(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        control: ControlIndex,
        wind: usize,
        slot: usize,
    ) -> Result<(), Error> {
        self.set_floor(control, wind);
        self.environment = self.saved_environment(wind);
        let thunk = self.stacks[self.stacks.frame(wind).base + slot];
        self.call_above(heap, natives, thunk, [])
    }

    /// The environment of the call of the wind, handler or parameterize
    /// frame at the index `frame`.
    pub(in crate::vm) fn saved_environment(&self, frame: usize) -> DynamicEnv {
        let View::Control(controlling) = self.stacks.view(self.stacks.frame(frame)) else {
            unreachable!("a saved environment is kept by a control frame");
        };
        controlling.control.environment()
    }

    /// Runs one round of the running frame, a wind frame at `stage` whose
    /// slots start at the stack index `base` and whose call's environment is
    /// `outer`.
    pub(super) fn wind_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        stage: Winding,
        outer: DynamicEnv,
    ) -> Result<(), Error> {
        let (next, called) = match stage {
            Winding::Before => (Winding::Enter, BEFORE),
            Winding::Enter => {
                self.stacks.pop();
                self.environment.winds = Some(self.stacks.frame_count() - 1);
                (Winding::Exit, THUNK)
            }
            Winding::Exit => {
                self.environment = outer;
                (Winding::Return, AFTER)
            }
            Winding::Return => {
                self.stacks.pop();
                let count = self.stacks.height() - (base + WIND_SLOTS);
                return self.finish(heap, count);
            }
        };
        self.stacks.controlling(control).control = Control::Wind { stage: next, outer };
        let procedure = self.stacks[base + called];
        self.call_above(heap, natives, procedure, [])
    }
}

/// The stage of a continuation frame.
#[derive(Clone, Copy)]
pub(in crate::vm) enum Capture {
    /// The next round makes the escape procedure and calls the procedure
    /// with it.
    Call,
    /// The procedure's call is running, or its values lie above the
    /// frame's slots: the next round delivers them. The frame's escape
    /// procedure names it by this number.
    Return(u64),
}

/// The stage of a wind frame.
#[derive(Clone, Copy)]
pub(in crate::vm) enum Winding {
    /// The next round calls before.
    Before,
    /// Before's call is running, or its value lies on top: the next round
    /// links the frame as the innermost wind and calls thunk.
    Enter,
    /// Thunk's call is running, or its values lie above the frame's slots:
    /// the next round restores the environment of the frame's call and
    /// calls after.
    Exit,
    /// After's call is running, or its value lies on top: the next round
    /// delivers thunk's values.
    Return,
}

/// What a driver that leaves winds does once it has left them.
#[derive(Clone, Copy)]
pub(in crate::vm) enum Leave {
    /// A call of an escape procedure with `argc` arguments.
    Escape { argc: usize },
    /// The end of a run for a raise no handler took, while a wind is
    /// linked.
    Failing,
    /// `exit` or `emergency-exit`.
    Exit(Exit),
}

/// The stage of a driver that leaves winds.
#[derive(Clone, Copy)]
pub(in crate::vm) enum Leaving {
    /// The next round is the frame's first.
    Start,
    /// An after's call is running, or its value lies on top: the next
    /// round drops it.
    After,
}

/// The leaving state of a driver: the wind frame it left last, if any,
/// so the frames above it and below the driver are extents already left,
/// and the driver that was innermost in [`Vm::leaving`] when it joined.
#[derive(Clone, Copy)]
pub(in crate::vm) struct LeavingState {
    pub(in crate::vm) floor: Option<usize>,
    pub(in crate::vm) previous: Option<usize>,
}

/// The slot of `call/cc`'s procedure.
const PROCEDURE: usize = 0;

/// The slot of a continuation frame's escape procedure.
const ESCAPE: usize = 1;

/// How many slots a continuation frame has.
const CONTINUATION_SLOTS: usize = 2;

/// The slot of `dynamic-wind`'s before.
pub(super) const BEFORE: usize = 0;

/// The slot of `dynamic-wind`'s thunk.
pub(super) const THUNK: usize = 1;

/// The slot of `dynamic-wind`'s after.
pub(super) const AFTER: usize = 2;

/// How many slots a wind frame has.
const WIND_SLOTS: usize = 3;
