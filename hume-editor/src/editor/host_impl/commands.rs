//! `EditorHostImpl`'s command registry queries, synchronous native
//! dispatch, and script command registration.

use crate::editor::registry::{MappableCommand, ScriptCommand, Takes, TypedBody, TypedCommand};

use super::EditorHostImpl;
use hume_scripting::CommandProc;
use hume_scripting::host::{
    CallTarget, CommandDispatch, CommandHolder, CommandReads, CommandWrites, DispatchGroup,
    KeyCommand, KeyCommandReads, check_lazy_claim,
};

impl<'a> CommandReads for EditorHostImpl<'a> {
    fn command_holder(&self, name: &str) -> Option<CommandHolder> {
        self.state.config.registry.holder(name)
    }

    fn defined_command(&self, name: &str) -> Option<hume_scripting::CommandProc> {
        self.state.config.registry.script_proc(name)
    }

    /// The plugin owning `name`'s `Lazy` stub, mappable or typed alike.
    /// See [`crate::editor::registry::CommandRegistry::lazy_owner`].
    fn lazy_command_owner(&self, name: &str) -> Option<hume_scripting::attribution::EntryId> {
        self.state.config.registry.lazy_owner(name).cloned()
    }

    fn call_target(&self, name: &str) -> Result<CallTarget, String> {
        Ok(match self.state.config.registry.callable_by_script(name)? {
            MappableCommand::Native(_) => CallTarget::Native,
            MappableCommand::ScriptBacked(cmd) => CallTarget::Script(cmd.body.proc.clone()),
            MappableCommand::Lazy { plugin, .. } => CallTarget::Lazy(plugin.clone()),
        })
    }
}

impl<'a> KeyCommandReads for EditorHostImpl<'a> {
    fn key_commands(&self, buffer: hume_core::BufferId) -> Vec<KeyCommand> {
        self.state.config.key_commands(buffer, self.state.mode())
    }
}

impl<'a> CommandWrites for EditorHostImpl<'a> {
    fn register_command(&mut self, def: hume_scripting::ScriptCmdDef) -> Result<(), String> {
        CommandProc::Mappable(def.body.proc.clone())
            .check_define(&def.name, self.state.config.registry.holder(&def.name))?;
        self.state
            .config
            .registry
            .register(MappableCommand::ScriptBacked(ScriptCommand {
                name: def.name.into(),
                doc: def.doc.into(),
                body: def.body,
            }))
            .map_err(|reason| reason.to_string())
    }

    fn register_typed_command(
        &mut self,
        def: hume_scripting::ScriptTypedCmdDef,
    ) -> Result<(), String> {
        CommandProc::Typed(def.body.proc.clone())
            .check_define(&def.name, self.state.config.registry.holder(&def.name))?;
        if def
            .body
            .usage
            .as_deref()
            .is_some_and(|u| u.trim().is_empty())
        {
            return Err(format!(
                "`#:usage` of '{}' is blank: give the argument's notation, or #f",
                def.name
            ));
        }
        let arg_keyword = [
            ("#:usage", def.body.usage.is_some()),
            ("#:complete", def.body.completer.is_some()),
        ]
        .into_iter()
        .find_map(|(keyword, given)| given.then_some(keyword));
        if let Some(keyword) = arg_keyword
            && !Takes::of_script(&def.body).takes_arg()
        {
            return Err(format!(
                "`{keyword}` is for an argument, but the procedure of '{}' takes none",
                def.name
            ));
        }
        self.state
            .config
            .registry
            .register_typed(TypedCommand {
                name: def.name.into(),
                doc: def.doc.into(),
                aliases: &[],
                body: TypedBody::Script(def.body),
            })
            .map_err(|reason| reason.to_string())
    }

    fn unregister_commands_registered_in(
        &mut self,
        activation: &hume_scripting::attribution::EntryId,
    ) {
        self.state
            .config
            .registry
            .unregister_registered_in(activation);
    }

    fn register_lazy_commands(
        &mut self,
        plugin: &hume_scripting::attribution::EntryId,
        commands: &[String],
        typed_commands: &[String],
    ) -> Result<(), String> {
        use hume_scripting::command_name::{check_mappable, check_typed};
        let registry = &mut self.state.config.registry;
        // Every name is checked before any is registered, so a refused
        // declaration claims nothing.
        for name in commands {
            check_mappable(name)?;
            check_lazy_claim(name, registry.holder(name))?;
        }
        for name in typed_commands {
            check_typed(name)?;
            check_lazy_claim(name, registry.holder(name))?;
        }
        for name in commands {
            registry.register(MappableCommand::Lazy {
                name: name.as_str().into(),
                plugin: plugin.clone(),
            })?;
        }
        for name in typed_commands {
            registry.register_typed(TypedCommand {
                name: name.clone().into(),
                // No doc for a not-yet-loaded stub, mirroring `MappableCommand::Lazy`,
                // which carries no doc field at all (`MappableCommand::doc()`
                // answers `""` for it too).
                doc: std::borrow::Cow::Borrowed(""),
                aliases: &[],
                body: TypedBody::Lazy(plugin.clone()),
            })?;
        }
        Ok(())
    }

    fn unregister_lazy_stubs_of(&mut self, plugin: &hume_scripting::attribution::EntryId) {
        self.state.config.registry.unregister_lazy_stubs_of(plugin);
    }
}

impl<'a> CommandDispatch for EditorHostImpl<'a> {
    fn run_command_sync(
        &mut self,
        name: &str,
        pane: hume_core::PaneHandle,
        hume_scripting::host::NativeCall {
            count,
            extend,
            register,
            arg,
        }: hume_scripting::host::NativeCall,
    ) -> Result<bool, String> {
        let cmd = self.state.config.registry.callable_by_script(name)?.clone();
        let MappableCommand::Native(cmd) = cmd else {
            return Err(format!(
                "{name} is not a native command; use call! instead of call-native!"
            ));
        };
        // `count` came from `parse_native_args`, which decodes a script-side
        // count of 0 to `Count::UNTYPED`, the script's way of asking for "as if no
        // count was typed" (move-down/move-up read this as visual-line
        // movement instead of buffer-line movement).
        let ctx = crate::editor::dispatch::CmdCtx {
            count,
            register,
            extend,
        };
        // Resolve `cmd` against `pane`, per `cmd`'s own body; see
        // `commands::BoundCommand::resolve`.
        let bound = match crate::editor::commands::BoundCommand::resolve(
            self.state, self.view, cmd, pane, arg,
        ) {
            Ok(bound) => bound,
            // A missing operand is refused too: a script passes the operand
            // it got from `on-next-char!` or `prompt!`, as reading it here
            // would return before the command ran, so the script's next call
            // would run first.
            Err(e) => return Err(format!("'{name}': {e}")),
        };
        if bound.plans_paste() {
            self.state
                .refuse_paste_while_one_waits()
                .map_err(|e| format!("'{name}': {}", e.message()))?;
        }
        // Delegate to the shared pipeline: all bookkeeping (paste session, jump
        // list, dot-repeat) lives there so the sync path is identical to the
        // keypress path, except that a target other than the focused pane
        // skips the focus-bound steps.
        let outcome = crate::editor::commands::run(self.state, self.view, bound, ctx);
        let Ok(paste) = outcome else {
            return Ok(false);
        };
        // Finished by the `%finish-paste!` after the script's `call!`.
        self.state.park_paste(paste);
        Ok(true)
    }

    fn queue_command_as_key(
        &mut self,
        pane: hume_scripting::host::FocusedHandle,
        name: &str,
    ) -> Result<(), String> {
        let pane = self.focused(pane)?.handle(self.view);
        let registry = &self.state.config.registry;
        let cmd = registry.get_mappable(name).ok_or_else(|| {
            registry
                .unknown_command_message(name, crate::editor::dispatch::unknown_command_text(name))
        })?;
        let name = cmd.name().clone();
        self.state
            .push_work(crate::editor::event::PendingWork::CommandAsKey { pane, name });
        Ok(())
    }
}

impl<'a> DispatchGroup for EditorHostImpl<'a> {
    fn open_dispatch_group(&mut self) {
        let previous = self.state.selection_group.replace(Vec::new());
        assert!(previous.is_none(), "script sessions never nest");
    }

    fn close_dispatch_group(&mut self) {
        self.state.close_selection_group();
    }
}
