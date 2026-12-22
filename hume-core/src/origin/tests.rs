use super::*;

const ORIGINS: [ConfigOrigin; 3] = [
    ConfigOrigin::Bundled,
    ConfigOrigin::Plugin,
    ConfigOrigin::User,
];

fn level(origin: ConfigOrigin) -> u8 {
    match origin {
        ConfigOrigin::Bundled => 0,
        ConfigOrigin::Plugin => 1,
        ConfigOrigin::User => 2,
    }
}

/// The rule stated apart from `rank`'s own comparison: a write applies to an
/// empty slot or one its own level or a lower one set, and is shadowed by a
/// higher level.
fn expected(held: Option<ConfigOrigin>, by: ConfigOrigin) -> WriteOutcome {
    match held {
        Some(held) if level(held) > level(by) => WriteOutcome::Shadowed,
        _ => WriteOutcome::Applied,
    }
}

/// Every held origin (or none) and writing origin.
fn cases() -> impl Iterator<Item = (Option<ConfigOrigin>, ConfigOrigin)> {
    std::iter::once(None)
        .chain(ORIGINS.into_iter().map(Some))
        .flat_map(|held| ORIGINS.into_iter().map(move |by| (held, by)))
}

fn slot(held: Option<ConfigOrigin>) -> Ranked<&'static str> {
    Ranked {
        held: held.map(|by| ("old", by)),
    }
}

#[test]
fn rank_follows_the_rule_for_every_pair() {
    for (held, by) in cases() {
        assert_eq!(slot(held).rank(by), expected(held, by), "{held:?} {by:?}");
    }
}

#[test]
fn claim_records_the_origin_only_when_the_write_applies() {
    for (held, by) in cases() {
        let mut claim = slot(held).as_claim();

        let outcome = claim.claim(by);

        let want = expected(held, by);
        assert_eq!(outcome, want, "{held:?} {by:?}");
        assert_eq!(claim.by(), if want.is_applied() { Some(by) } else { held });
    }
}

#[test]
fn write_replaces_the_value_with_its_origin_only_when_it_applies() {
    for (held, by) in cases() {
        let mut slot = slot(held);

        let written = slot.write("new", by);

        let want = expected(held, by);
        assert_eq!(written.outcome, want, "{held:?} {by:?}");
        let (value, origin, displaced) = match (want.is_applied(), held) {
            (true, Some(_)) => ("new", Some(by), Some("old")),
            (true, None) => ("new", Some(by), None),
            (false, _) => ("old", held, None),
        };
        assert_eq!(written.displaced, displaced, "{held:?} {by:?}");
        assert_eq!(slot.by(), origin);
        assert_eq!(slot.get().copied(), origin.map(|_| value));
        assert_eq!(
            slot.held().map(|(value, by)| (*value, by)),
            origin.map(|by| (value, by))
        );
    }
}

#[test]
fn clear_empties_the_slot_only_when_it_applies() {
    for (held, by) in cases() {
        let mut slot = slot(held);

        let written = slot.clear(by);

        let want = expected(held, by);
        assert_eq!(written.outcome, want, "{held:?} {by:?}");
        let (origin, displaced) = match want.is_applied() {
            true => (None, held.map(|_| "old")),
            false => (held, None),
        };
        assert_eq!(written.displaced, displaced, "{held:?} {by:?}");
        assert_eq!(slot.by(), origin);
        assert_eq!(slot.get().copied(), origin.map(|_| "old"));
    }
}

#[test]
fn by_origin_iterates_highest_first_and_keeps_each_value_apart() {
    let mut layers = ByOrigin::<u8>::default();
    for origin in ORIGINS {
        *layers.get_mut(origin) = level(origin) + 10;
    }

    let seen: Vec<_> = layers
        .iter()
        .map(|(origin, value)| (origin, *value))
        .collect();

    assert_eq!(
        seen,
        [
            (ConfigOrigin::User, 12),
            (ConfigOrigin::Plugin, 11),
            (ConfigOrigin::Bundled, 10),
        ]
    );
}

#[test]
fn by_origin_set_reports_whether_a_higher_origin_hides_the_value() {
    let mut layers = ByOrigin::<Option<u8>>::default();

    assert!(!layers.set(ConfigOrigin::Plugin, Some(1)));
    assert!(!layers.set(ConfigOrigin::User, Some(2)));
    assert!(layers.set(ConfigOrigin::Bundled, Some(0)));
    assert!(layers.set(ConfigOrigin::Plugin, None));
    assert!(!layers.set(ConfigOrigin::User, None));

    let values: Vec<_> = layers.iter().map(|(_, value)| *value).collect();
    assert_eq!(values, [None, None, Some(0)]);
}

#[test]
fn by_origin_above_is_every_higher_origin_highest_first() {
    let mut layers = ByOrigin::<u8>::default();
    for origin in ORIGINS {
        *layers.get_mut(origin) = level(origin) + 10;
    }

    let above = |origin| layers.above(origin).copied().collect::<Vec<_>>();

    assert_eq!(above(ConfigOrigin::Bundled), [12, 11]);
    assert_eq!(above(ConfigOrigin::Plugin), [12]);
    assert_eq!(above(ConfigOrigin::User), Vec::<u8>::new());
}

#[test]
fn a_shadowed_write_is_described_by_its_operation_and_what_stays() {
    assert_eq!(
        shadowed_message("register-thing!", format_args!("'{}' thing", "x")),
        "register-thing!: a higher origin's 'x' thing applies"
    );
}

const BEHALVES: [Behalf; 4] = [
    Behalf::Own(ConfigOrigin::Bundled),
    Behalf::Own(ConfigOrigin::Plugin),
    Behalf::Own(ConfigOrigin::User),
    Behalf::Hand,
];

fn behalf_level(behalf: Behalf) -> u8 {
    match behalf {
        Behalf::Own(origin) => level(origin),
        Behalf::Hand => 3,
    }
}

#[test]
fn a_slot_ranked_by_behalf_puts_what_is_done_by_hand_above_every_origin() {
    for held in BEHALVES {
        for by in BEHALVES {
            let slot: Ranked<&str, Behalf> = Ranked {
                held: Some(("old", held)),
            };
            let want = if behalf_level(held) > behalf_level(by) {
                WriteOutcome::Shadowed
            } else {
                WriteOutcome::Applied
            };
            assert_eq!(slot.rank(by), want, "{held:?} {by:?}");
        }
    }
}

#[test]
fn a_registration_made_by_hand_ranks_as_the_users() {
    for origin in ORIGINS {
        assert_eq!(Behalf::Own(origin).origin(), origin);
    }
    assert_eq!(Behalf::Hand.origin(), ConfigOrigin::User);
}
