use super::ops::write_global_for_test;
use super::*;
use crate::editor::tests::default_settings;
use hume_core::{ConfigOrigin, DiagSeverity, OptionType, OptionValue, StatuslineSections};
use hume_editing::text::LineEnding;
use hume_platform::path::AbsolutePath;

/// `key`'s value as `get-option` reads it, or as `get-buffer-option` does
/// with `overrides`. `None` for a key with no value there.
fn read_key(
    key: &str,
    settings: &EditorSettings,
    overrides: Option<&BufferOverrides>,
) -> Option<OptionValue> {
    let setting = SettingKey::named(key)?;
    match overrides {
        None => setting
            .global()
            .map(|key| read_global(key, settings).value()),
        Some(overrides) => match setting.buffer()? {
            BufferTarget::Override(key) => Some(read_buffer(key, settings, overrides).value()),
            BufferTarget::Intrinsic(_) => None,
        },
    }
}

fn text(value: &str) -> OptionInput {
    OptionInput::Text(value.to_string())
}

fn words(items: &[&str]) -> OptionInput {
    OptionInput::Value(OptionValue::List(
        items.iter().map(|w| w.to_string()).collect(),
    ))
}

/// [`write_buffer`] for the setting a raw `key` names.
fn write_buffer_named(
    key: &str,
    value: &OptionInput,
    overrides: &mut BufferOverrides,
    by: Behalf,
) -> Result<bool, String> {
    let Some(BufferTarget::Override(key)) = SettingKey::named(key).and_then(SettingKey::buffer)
    else {
        return Err(format!("'{key}' has no buffer override"));
    };
    write_buffer(key, value, overrides, by)
}

fn global(key: &str, value: &str) -> Result<EditorSettings, String> {
    let mut s = default_settings();
    write_global_for_test(key, &text(value), &mut s, ConfigOrigin::User)?;
    Ok(s)
}

fn buffer(key: &str, value: &str) -> Result<BufferOverrides, String> {
    let mut ov = BufferOverrides::default();
    write_buffer_named(key, &text(value), &mut ov, Behalf::Own(ConfigOrigin::User))?;
    Ok(ov)
}

mod paths;
mod resolution;
mod script_values;
mod value_parsing;
mod write_buffer;
mod write_global;
