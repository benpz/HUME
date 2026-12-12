//! Parameter objects: making one, reading it, and `parameterize`.

use super::*;

impl Vm {
    /// Raises `not a parameter` about the first of the `bindings` parameters
    /// of the parameterize frame whose slots start at the stack index `base`
    /// that is no parameter object.
    pub(super) fn check_parameters(
        &self,
        heap: &Heap,
        base: usize,
        bindings: usize,
    ) -> Result<(), Error> {
        for binding in 0..bindings {
            let parameter = self.stacks[base + parameter_slot(binding)];
            let is_parameter = matches!(
                parameter,
                Value::Native(native)
                    if matches!(heap.native(native), NativeCode::Carried(Carried::Parameter { .. }))
            );
            if !is_parameter {
                return Err(Error::not_a_parameter(parameter));
            }
        }
        Ok(())
    }

    /// The value of the parameter object `parameter` where it is called: the
    /// value of its innermost binding in the dynamic environment, last
    /// binding of a parameterize first, else its own. §4.2.6: the
    /// parameter object "returns the value associated with the parameter
    /// object".
    pub(in crate::vm) fn read_parameter(&mut self, heap: &Heap, parameter: NativeHandle) -> Value {
        let mut link = self.environment.parameters;
        while let Some(index) = link {
            let frame = self.stacks.frame(index);
            let View::Control(&Controlling {
                control:
                    Control::Parameterize {
                        bindings, outer, ..
                    },
                ..
            }) = self.stacks.view(frame)
            else {
                unreachable!("the parameter bindings are linked through parameterize frames");
            };
            for binding in (0..bindings).rev() {
                #[cfg(test)]
                {
                    self.stats.parameter_steps += 1;
                }
                let at = frame.base + parameter_slot(binding);
                if matches!(self.stacks[at], Value::Native(bound) if bound == parameter) {
                    return self.stacks[at + 1];
                }
            }
            link = outer.parameters;
        }
        let NativeCode::Carried(Carried::Parameter { value, .. }) = *heap.native(parameter) else {
            unreachable!("a parameter read is of a parameter object");
        };
        value
    }

    /// Runs one round of the running frame, a `make-parameter` frame at
    /// `stage` whose slots start at the stack index `base`.
    pub(super) fn make_parameter_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        stage: MakingParameter,
    ) -> Result<(), Error> {
        match stage {
            MakingParameter::Call => {
                self.stacks.controlling(control).control =
                    Control::MakeParameter(MakingParameter::Make);
                let (converter, init) = (self.stacks[base + CONVERTER], self.stacks[base + INIT]);
                self.call_above(heap, natives, converter, [init])
            }
            MakingParameter::Make => {
                let value = self.stacks.pop();
                let converter = self.stacks[base + CONVERTER];
                let parameter = heap.alloc_parameter(value, Some(converter));
                self.stacks.end_with(Value::Native(parameter));
                Ok(())
            }
        }
    }

    /// Runs one round of the running frame, a parameterize frame of
    /// `bindings` bindings at `stage` whose slots start at the stack index
    /// `base` and whose call's environment is `outer`.
    pub(super) fn parameterize_round(
        &mut self,
        heap: &mut Heap,
        natives: &mut dyn Natives,
        ControlFrame { control, base }: ControlFrame,
        stage: Parameterizing,
        bindings: usize,
        outer: DynamicEnv,
    ) -> Result<(), Error> {
        let next = match stage {
            Parameterizing::Convert => 0,
            Parameterizing::Converted { binding } => {
                let converted = self.stacks.pop();
                self.stacks[base + parameter_slot(binding) + 1] = converted;
                binding + 1
            }
            Parameterizing::Return => {
                self.environment = outer;
                let count = self.stacks.height() - (base + parameter_slot(bindings));
                return self.finish(heap, count);
            }
        };
        for binding in next..bindings {
            let at = base + parameter_slot(binding);
            let Value::Native(parameter) = self.stacks[at] else {
                unreachable!("a parameterize frame binds parameter objects");
            };
            let NativeCode::Carried(Carried::Parameter {
                converter: Some(converter),
                ..
            }) = *heap.native(parameter)
            else {
                continue;
            };
            self.stacks.controlling(control).control = Control::Parameterize {
                stage: Parameterizing::Converted { binding },
                bindings,
                outer,
            };
            let value = self.stacks[at + 1];
            return self.call_above(heap, natives, converter, [value]);
        }
        self.stacks.controlling(control).control = Control::Parameterize {
            stage: Parameterizing::Return,
            bindings,
            outer,
        };
        self.environment.parameters = Some(self.stacks.frame_count() - 1);
        let thunk = self.stacks[base + BODY];
        self.call_above(heap, natives, thunk, [])
    }
}

/// The stage of a `make-parameter` frame.
#[derive(Clone, Copy)]
pub(in crate::vm) enum MakingParameter {
    /// The next round calls the converter on the initial value.
    Call,
    /// The converter's call is running, or its value lies on top: the next
    /// round makes the parameter object with it.
    Make,
}

/// The stage of a parameterize frame.
#[derive(Clone, Copy)]
pub(in crate::vm) enum Parameterizing {
    /// The next round is the frame's first.
    Convert,
    /// The call of the converter of the binding `binding` is running, or
    /// its value lies on top: the next round stores it as that binding's
    /// value and goes on.
    Converted { binding: usize },
    /// The thunk's call is running, or its values lie above the frame's
    /// slots: the next round restores the environment of the frame's call
    /// and delivers them.
    Return,
}
