//! Whose code made a registration, and the one rule that ranks two writes to
//! the same slot.
//!
//! A store keeps a value per key (a key binding, an option, a language, a
//! server registration) in a [`Ranked`] slot, or the origin alone in a
//! [`Claim`] when the value lives elsewhere. Every write goes through
//! [`Ranked::write`], [`Ranked::clear`] or [`Claim::claim`], which rank it
//! against the held origin. [`ConfigOrigin`] has no ordering, so no store compares origins
//! itself. [`ByOrigin`] keeps one value per origin for a store whose lower
//! layers stay visible when a higher one is cleared.
//!
//! A buffer's own options rank by [`Behalf`] instead, which puts what the
//! user does by hand above every origin.

use std::fmt;

/// Whose code made a registration, lowest first: the user's beats a plugin's,
/// and either beats HUME's bundled data, whichever arrives first.
///
/// An origin comes from the code that is running: `init.scm`, the user's
/// language scripts and the procs they define are the user's, a plugin's own
/// body is a plugin's, and a command or hook runs as whoever it was started
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigOrigin {
    /// HUME's runtime files: `languages.scm`, the per-language data files,
    /// the rest of `runtime/scheme`, and the language scripts HUME ships.
    Bundled,
    Plugin,
    /// `init.scm`, the user's language scripts, and the procs they define.
    User,
}

/// What a write did to the slot it was ranked against.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Applied,
    /// The slot holds a value from a higher origin.
    Shadowed,
}

impl WriteOutcome {
    pub fn is_applied(self) -> bool {
        self == Self::Applied
    }
}

/// What a store reports for a [`WriteOutcome::Shadowed`] write: `op` is the
/// call that made it, `subject` the held value that stays in force.
pub fn shadowed_message(op: &str, subject: impl fmt::Display) -> String {
    format!("{op}: a higher origin's {subject} applies")
}

impl ConfigOrigin {
    /// Every origin, lowest first: the declaration order, which
    /// [`Self::level`] numbers.
    const LOWEST_FIRST: [Self; 3] = [Self::Bundled, Self::Plugin, Self::User];

    const fn level(self) -> u8 {
        self as u8
    }
}

/// Whom a piece of code runs for, lowest first: its author, when it runs on
/// its own, or the user, when the user ran it by hand. A buffer's own
/// options rank by it, so a value set by hand outranks one a file, a hook or
/// a language script set, whichever arrives first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behalf {
    /// Code that runs on its own: a file as it loads, a hook handler, a
    /// language script. It ranks as its origin.
    Own(ConfigOrigin),
    /// A command run from a key or the `:` prompt, a replay of one, and what
    /// that command set up to run later.
    Hand,
}

impl Behalf {
    /// The origin a registration made on this behalf ranks as: the user's
    /// for a command the user ran, whoever wrote it.
    pub const fn origin(self) -> ConfigOrigin {
        match self {
            Self::Own(origin) => origin,
            Self::Hand => ConfigOrigin::User,
        }
    }
}

mod level {
    /// The level of a [`Rank`](super::Rank). The module is private, so
    /// `Ranked::rank` is the one reader of a level.
    pub trait Level: Copy {
        fn level(self) -> u8;
    }
}
use level::Level;

/// What a [`Ranked`] slot ranks writes by: [`ConfigOrigin`], or [`Behalf`]
/// for a buffer's own options.
pub trait Rank: Level {}

impl Rank for ConfigOrigin {}
impl Rank for Behalf {}

impl Level for ConfigOrigin {
    fn level(self) -> u8 {
        ConfigOrigin::level(self)
    }
}

impl Level for Behalf {
    fn level(self) -> u8 {
        match self {
            Self::Own(origin) => origin.level(),
            Self::Hand => ConfigOrigin::User.level() + 1,
        }
    }
}

// `LOWEST_FIRST` is the declaration order, ending at `User`.
const _: () = {
    let mut level = 0;
    while level < ConfigOrigin::LOWEST_FIRST.len() {
        assert!(ConfigOrigin::LOWEST_FIRST[level] as usize == level);
        level += 1;
    }
    assert!(ConfigOrigin::LOWEST_FIRST.len() == ConfigOrigin::User as usize + 1);
};

/// A slot: the value it holds, if any, and the origin of the write that set
/// it. A write from the held origin or a higher one replaces the value.
///
/// A write to an empty slot always applies, so
/// `map.entry(key).or_default().write(..)` never leaves an empty entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ranked<T, O = ConfigOrigin> {
    held: Option<(T, O)>,
}

/// The origin of a value the store keeps elsewhere.
pub type Claim<O = ConfigOrigin> = Ranked<(), O>;

/// What a write or a clear did, and the value it took out of the slot.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written<T> {
    pub outcome: WriteOutcome,
    /// The value the slot held before an applied write; `None` when the
    /// write did not apply or the slot was empty.
    pub displaced: Option<T>,
}

impl<T, O: Rank> Ranked<T, O> {
    /// What a write from `by` would do to this slot.
    pub fn rank(&self, by: O) -> WriteOutcome {
        match &self.held {
            Some((_, held)) if held.level() > by.level() => WriteOutcome::Shadowed,
            _ => WriteOutcome::Applied,
        }
    }

    /// Stores `value` from `by` unless the slot's origin outranks the write.
    pub fn write(&mut self, value: T, by: O) -> Written<T> {
        let outcome = self.rank(by);
        let displaced = match outcome {
            WriteOutcome::Applied => self.held.replace((value, by)).map(|(old, _)| old),
            WriteOutcome::Shadowed => None,
        };
        Written { outcome, displaced }
    }

    /// Empties the slot unless its origin outranks `by`.
    pub fn clear(&mut self, by: O) -> Written<T> {
        let outcome = self.rank(by);
        let displaced = match outcome {
            WriteOutcome::Applied => self.take(),
            WriteOutcome::Shadowed => None,
        };
        Written { outcome, displaced }
    }

    pub fn get(&self) -> Option<&T> {
        self.held.as_ref().map(|(value, _)| value)
    }

    /// The origin of the write that set the held value.
    pub fn by(&self) -> Option<O> {
        self.held.as_ref().map(|&(_, by)| by)
    }

    /// The held value and the origin of the write that set it.
    pub fn held(&self) -> Option<(&T, O)> {
        self.held.as_ref().map(|(value, by)| (value, *by))
    }

    /// Empties the slot whatever its origin: a reset, not a ranked write.
    pub fn take(&mut self) -> Option<T> {
        self.held.take().map(|(value, _)| value)
    }

    /// This slot's origin, without its value.
    pub fn as_claim(&self) -> Claim<O> {
        Ranked {
            held: self.by().map(|by| ((), by)),
        }
    }
}

impl<O: Rank> Claim<O> {
    /// Records `by` as the slot's origin when a write from it applies.
    pub fn claim(&mut self, by: O) -> WriteOutcome {
        self.write((), by).outcome
    }
}

impl<T, O> Default for Ranked<T, O> {
    fn default() -> Self {
        Self { held: None }
    }
}

/// One `T` per origin, indexed by its level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByOrigin<T>([T; ConfigOrigin::LOWEST_FIRST.len()]);

impl<T> ByOrigin<T> {
    pub fn get(&self, origin: ConfigOrigin) -> &T {
        &self.0[usize::from(origin.level())]
    }

    pub fn get_mut(&mut self, origin: ConfigOrigin) -> &mut T {
        &mut self.0[usize::from(origin.level())]
    }

    /// Every origin's value, highest origin first.
    pub fn iter(&self) -> impl Iterator<Item = (ConfigOrigin, &T)> {
        ConfigOrigin::LOWEST_FIRST
            .into_iter()
            .rev()
            .map(|origin| (origin, self.get(origin)))
    }

    /// Every origin's value, to change in place.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut()
    }

    /// The values of every origin above `origin`, highest first.
    pub fn above(&self, origin: ConfigOrigin) -> impl Iterator<Item = &T> {
        self.iter()
            .take_while(move |(layer, _)| *layer != origin)
            .map(|(_, value)| value)
    }
}

impl<T> ByOrigin<Option<T>> {
    /// Sets (`Some`) or clears (`None`) `origin`'s value, leaving the other
    /// origins'. Returns whether a higher origin's value hides it.
    pub fn set(&mut self, origin: ConfigOrigin, value: Option<T>) -> bool {
        *self.get_mut(origin) = value;
        self.above(origin).any(Option::is_some)
    }
}

#[cfg(test)]
mod tests;
