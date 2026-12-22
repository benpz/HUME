use hume_core::{ConfigOrigin, WriteOutcome};

use super::*;
use crate::attribution::{Owner, PluginId, Provenance};
use crate::{Rooted, ScriptValue};

/// Every origin, lowest first.
const ORIGINS: [ConfigOrigin; 3] = [
    ConfigOrigin::Bundled,
    ConfigOrigin::Plugin,
    ConfigOrigin::User,
];

fn rank(origin: ConfigOrigin) -> usize {
    ORIGINS
        .iter()
        .position(|&listed| listed == origin)
        .expect("ORIGINS lists every origin")
}

/// A formatter that stands for `label`, handed over by code of `origin`.
fn formatter(label: i64, origin: ConfigOrigin) -> Callback {
    let owner = match origin {
        ConfigOrigin::Bundled => Owner::Core,
        ConfigOrigin::Plugin => Owner::Plugin(EntryId::main(PluginId::Core("fmt".to_owned()))),
        ConfigOrigin::User => Owner::User,
    };
    let callback = Callback::new(
        Rooted::for_test(ScriptValue::Int(label)),
        Provenance::own(owner),
    );
    assert_eq!(callback.provenance().behalf, hume_core::Behalf::Own(origin));
    callback
}

/// The store ranks two registrations for one language by their origins,
/// whichever comes first, and keeps the later of two from one origin.
#[test]
fn the_higher_origins_formatter_stays_in_every_order_of_two_registrations() {
    for first in ORIGINS {
        for second in ORIGINS {
            let case = format!("{first:?} then {second:?}");
            let mut formatters = TextFormatters::default();
            assert_eq!(
                formatters.register("lang", formatter(1, first), None),
                WriteOutcome::Applied,
                "{case}"
            );
            let outcome = formatters.register("lang", formatter(2, second), None);

            let shadowed = rank(second) < rank(first);
            let (expected_outcome, kept) = if shadowed {
                (WriteOutcome::Shadowed, 1)
            } else {
                (WriteOutcome::Applied, 2)
            };
            assert_eq!(outcome, expected_outcome, "{case}");
            let held = formatters
                .get("lang")
                .expect("the language has a formatter")
                .proc()
                .read_for_test();
            assert_eq!(held, ScriptValue::Int(kept), "{case}");
        }
    }
}
