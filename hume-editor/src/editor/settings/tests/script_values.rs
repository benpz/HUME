//! Setting values as a script reads and writes them.

use super::*;

/// Every script value type.
const SCRIPT_TYPES: [OptionType; 5] = [
    OptionType::Bool,
    OptionType::Int,
    OptionType::Str,
    OptionType::List,
    OptionType::Sections,
];

/// A script value of type `ty`.
fn script_value(ty: OptionType) -> OptionValue {
    match ty {
        OptionType::Bool => OptionValue::Bool(true),
        OptionType::Int => OptionValue::Int(1),
        OptionType::Str => OptionValue::Str("x".to_string()),
        OptionType::List => OptionValue::List(vec!["x".to_string()]),
        OptionType::Sections => OptionValue::Sections(StatuslineSections {
            left: Vec::new(),
            center: Vec::new(),
            right: Vec::new(),
        }),
    }
}

/// A setting takes a script value in the type it reads back as: its own
/// value written back is accepted, and a value of any other type is refused
/// naming both types.
#[test]
fn a_setting_takes_a_script_value_of_the_type_it_reads_back_as() {
    for key in TableKey::all() {
        let mut settings = default_settings();
        let own = read_global(key, &settings).value();
        let written = write_global(
            key,
            &OptionInput::Value(own.clone()),
            &mut settings,
            ConfigOrigin::User,
        );
        assert_eq!(written, Ok(true), "'{}' takes back {own:?}", key.name());
        let takes = own.option_type();
        for ty in SCRIPT_TYPES.into_iter().filter(|&ty| ty != takes) {
            let refused = write_global(
                key,
                &OptionInput::Value(script_value(ty)),
                &mut settings,
                ConfigOrigin::User,
            );
            assert_eq!(
                refused,
                Err(format!(
                    "invalid value for '{}': expected {}, got {}",
                    key.name(),
                    takes.name(),
                    ty.name()
                ))
            );
        }
    }
}

/// A script integer is held to the rule its text is.
#[test]
fn a_script_integer_is_checked_as_its_text_is() {
    for (key, n) in [
        ("scroll-margin", -1),
        ("jump-list-capacity", 0),
        ("indent-width", 0),
        ("indent-width", 256),
    ] {
        let write = |value: OptionInput| {
            write_global_for_test(key, &value, &mut default_settings(), ConfigOrigin::User)
        };
        let typed = write(OptionInput::Value(OptionValue::Int(n)));
        assert!(typed.is_err(), "{key}={n}");
        assert_eq!(typed, write(text(&n.to_string())), "{key}={n}");
    }
    let mut settings = default_settings();
    write_global_for_test(
        "indent-width",
        &OptionInput::Value(OptionValue::Int(8)),
        &mut settings,
        ConfigOrigin::User,
    )
    .unwrap();
    assert_eq!(settings.indent_width, 8);
}

/// A list or hashmap whose contents did not decode is refused as the wrong type
/// by a setting that takes another type, and with its own error by one that
/// takes its type.
#[test]
fn an_unreadable_value_is_refused_by_type_before_its_contents() {
    let unreadable = OptionInput::Unreadable {
        ty: OptionType::List,
        error: "item 2: expected a string".to_string(),
    };
    let write = |key| {
        write_global_for_test(
            key,
            &unreadable,
            &mut default_settings(),
            ConfigOrigin::User,
        )
    };
    insta::assert_snapshot!(
        write("indent-width").unwrap_err(),
        @"invalid value for 'indent-width': expected an integer, got a list of strings"
    );
    insta::assert_snapshot!(
        write("shell").unwrap_err(),
        @"invalid value for 'shell': item 2: expected a string"
    );
}

#[test]
fn a_foreign_value_is_refused_naming_it() {
    let err = write_global_for_test(
        "indent-style",
        &OptionInput::Foreign("the symbol 'soft".to_string()),
        &mut default_settings(),
        ConfigOrigin::User,
    )
    .unwrap_err();
    insta::assert_snapshot!(
        err,
        @"invalid value for 'indent-style': expected a string, got the symbol 'soft"
    );
}
