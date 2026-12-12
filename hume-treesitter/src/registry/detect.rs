//! Which language a file is in, from its path and its first line.

use super::*;

/// The two absolute paths a file is detected by: the path as it was opened,
/// symlinks kept, and the path with symlinks resolved. They differ for a
/// file opened through a symlink, such as a config file linked from a
/// dotfiles repository.
#[derive(Clone, Copy, Debug)]
pub struct DetectPaths<'a> {
    pub as_opened: &'a AbsolutePath,
    pub resolved: &'a AbsolutePath,
}

/// Detect the language for a buffer given its paths and its text.
///
/// Priority: the path as opened, then the resolved path, each by glob and
/// then by file extension; then the shebang on the text's first line. Of
/// several languages listing a glob, extension or interpreter, those from
/// the highest origin decide. The shebang also decides between languages
/// that share an extension. Returns the language id, or `None` if
/// unrecognised.
pub fn detect_language(
    paths: Option<DetectPaths>,
    text: &Rope,
    registry: &LanguageRegistry,
) -> Option<LanguageId> {
    let line = shebang_line(text);
    let shebang = line.as_deref().and_then(shebang_program);
    paths
        .and_then(|paths| {
            detect_path(paths.as_opened, shebang, registry).or_else(|| {
                (paths.resolved != paths.as_opened)
                    .then(|| detect_path(paths.resolved, shebang, registry))
                    .flatten()
            })
        })
        .or_else(|| registry.by_interpreter(shebang?))
}

/// `path`'s language by glob, then by file extension, with `shebang` the
/// program its `#!` line runs.
fn detect_path(
    path: &AbsolutePath,
    shebang: Option<&str>,
    registry: &LanguageRegistry,
) -> Option<LanguageId> {
    registry.by_glob(path).or_else(|| {
        let name = path.file_name()?.to_str()?;
        registry.by_file_name(name, shebang)
    })
}

/// The longest `#!` line Linux reads, in bytes.
const SHEBANG_LINE_MAX_BYTES: usize = 256;

/// `text`'s first line when it is a `#!` line, up to its `\n` or the last
/// whole char within [`SHEBANG_LINE_MAX_BYTES`].
fn shebang_line(text: &Rope) -> Option<String> {
    if text.get_slice(..2)? != "#!" {
        return None;
    }
    let mut line = String::new();
    for ch in text.chars() {
        if ch == '\n' || line.len() + ch.len_utf8() > SHEBANG_LINE_MAX_BYTES {
            break;
        }
        line.push(ch);
    }
    Some(line)
}

/// The env(1) options, GNU and BSD, whose operand is the next word.
const ENV_OPTIONS_WITH_OPERAND: &[&str] = &[
    "-u", "--unset", "-C", "--chdir", "-a", "--argv0", "-P", "-L", "-U",
];

/// The name of the program a `#!` line runs: the last component of its
/// interpreter's path or, for `env`, of the command `env` runs, past env's
/// options and `NAME=value` assignments. `-S` takes no operand of its own,
/// since its words are the command line.
fn shebang_program(line: &str) -> Option<&str> {
    let mut words = line.strip_prefix("#!")?.split_whitespace();
    let mut program = last_component(words.next()?);
    if program == "env" {
        let mut skip_operand = false;
        let command = words.find(|word| {
            if std::mem::take(&mut skip_operand) {
                return false;
            }
            skip_operand = ENV_OPTIONS_WITH_OPERAND.contains(word);
            !word.starts_with('-') && !word.contains('=')
        })?;
        program = last_component(command);
    }
    Some(program)
}

/// `path`'s last component, split on both separators: a `#!` line is text
/// in a file, not a path on this host.
fn last_component(path: &str) -> &str {
    path.rsplit_once(['/', '\\']).map_or(path, |(_, name)| name)
}
