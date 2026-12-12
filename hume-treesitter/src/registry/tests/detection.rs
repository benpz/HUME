//! Which language a file is detected as.

use super::*;

#[test]
fn detect_language_by_extension() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("rust", &["rs"], &[], &[]).unwrap();
    let id = detect_at("/x/foo.rs", None, &reg);
    assert_eq!(id, reg.id_of("rust"));
    // A different extension must not detect.
    let no_match = detect_at("/x/foo.py", None, &reg);
    assert!(no_match.is_none());
}

#[test]
fn detect_language_by_glob() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("makefile", &[], &["Makefile", "GNUmakefile"], &[])
        .unwrap();
    let id = detect_at("/project/Makefile", None, &reg);
    assert_eq!(id, reg.id_of("makefile"));
    let no_match = detect_at("/project/other", None, &reg);
    assert!(no_match.is_none());
}

#[test]
fn a_glob_with_a_directory_matches_the_end_of_the_path() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("yaml", &["yaml"], &[], &[]).unwrap();
    reg.register_identity("gha", &[], &[".github/workflows/*.yaml"], &[])
        .unwrap();
    assert_eq!(
        detect_at("/repo/.github/workflows/ci.yaml", None, &reg),
        reg.id_of("gha")
    );
    assert_eq!(detect_at("/repo/ci.yaml", None, &reg), reg.id_of("yaml"));
}

#[test]
fn a_glob_matches_whole_path_components_only() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("git-config", &[], &[".git/config"], &[])
        .unwrap();
    assert_eq!(
        detect_at("/repo/.git/config", None, &reg),
        reg.id_of("git-config")
    );
    assert_eq!(detect_at("/repo/x.git/config", None, &reg), None);
}

/// A file opened through a symlink is detected by the path it was opened
/// as, then by the path the link resolves to.
#[test]
fn a_symlinked_file_is_detected_by_either_path() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("git-config", &[], &[".config/git/config"], &[])
        .unwrap();
    reg.register_identity("toml", &["toml"], &[], &[]).unwrap();
    assert_eq!(
        detect_linked(
            "/h/.config/git/config",
            "/h/dotfiles/git/config",
            None,
            &reg
        ),
        reg.id_of("git-config")
    );
    assert_eq!(
        detect_linked("/h/current", "/h/release.toml", None, &reg),
        reg.id_of("toml")
    );
}

#[test]
fn a_dotted_extension_matches_before_the_last_one() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("map", &["map"], &[], &[]).unwrap();
    reg.register_identity("json", &["json", "js.map"], &[], &[])
        .unwrap();
    assert_eq!(detect_at("/x/app.js.map", None, &reg), reg.id_of("json"));
    assert_eq!(detect_at("/x/app.css.map", None, &reg), reg.id_of("map"));
}

#[test]
fn a_dotfiles_leading_dot_does_not_start_an_extension() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("bash", &["bashrc"], &[], &[])
        .unwrap();
    assert_eq!(detect_at("/home/u/.bashrc", None, &reg), None);
    assert_eq!(detect_at("/home/u/x.bashrc", None, &reg), reg.id_of("bash"));
}

#[test]
fn detect_language_glob_beats_extension() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("typescript", &["ts"], &[], &[])
        .unwrap();
    reg.register_identity("tsconfig", &[], &["tsconfig.json", "*.config.json"], &[])
        .unwrap();
    reg.register_identity("json", &["json"], &[], &[]).unwrap();
    let id = detect_at("/x/tsconfig.json", None, &reg);
    assert_eq!(id, reg.id_of("tsconfig"));
    // A plain .json that no glob covers still detects as json.
    let plain = detect_at("/x/other.json", None, &reg);
    assert_eq!(plain, reg.id_of("json"));
}

#[test]
fn detect_language_glob_tiebreak_last_registered_wins() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("generic-json", &[], &["*.json"], &[])
        .unwrap();
    reg.register_identity("strict-json", &[], &["*.json"], &[])
        .unwrap();
    assert_eq!(
        detect_at("/x/config.json", None, &reg),
        reg.id_of("strict-json"),
    );

    let mut reg2 = LanguageRegistry::for_testing();
    reg2.register_identity("strict-json", &[], &["*.json"], &[])
        .unwrap();
    reg2.register_identity("generic-json", &[], &["*.json"], &[])
        .unwrap();
    assert_eq!(
        detect_at("/x/config.json", None, &reg2),
        reg2.id_of("generic-json"),
    );
}

/// A glob from a higher origin wins over a later, lower definition's glob
/// matching the same file.
#[test]
fn detect_language_glob_from_a_higher_origin_wins() {
    let mut reg = LanguageRegistry::for_testing();
    for (name, glob, by) in [
        ("mine", "Dockerfile.dev", ConfigOrigin::User),
        ("docker", "Dockerfile*", ConfigOrigin::Plugin),
    ] {
        applied(reg.register_identity_by(name, &[], &[glob], &[], by));
    }

    assert_eq!(
        detect_at("/x/Dockerfile.dev", None, &reg),
        reg.id_of("mine")
    );
}

#[test]
fn detect_language_by_shebang() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("python", &["py"], &[], &["python"])
        .unwrap();
    let id = detect_at("/x/script", Some("#!/usr/bin/env python3"), &reg);
    assert_eq!(id, reg.id_of("python"));
    // Some other shebang must not match.
    let no_match = detect_at("/x/script", Some("#!/bin/bash"), &reg);
    assert!(no_match.is_none());
}

#[test]
fn detect_language_shebang_direct_path() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("bash", &["sh"], &[], &["bash"])
        .unwrap();
    // Extension wins over shebang.
    let id = detect_at("/x/run.sh", Some("#!/bin/bash"), &reg);
    assert_eq!(id, reg.id_of("bash"));
    // Without extension, shebang is used.
    let id2 = detect_at("/x/run", Some("#!/bin/bash"), &reg);
    assert_eq!(id2, reg.id_of("bash"));
}

/// `perl` and `prolog` both claim `pl`, each with its own shebang, and
/// `python` has its shebang.
fn perl_and_prolog() -> LanguageRegistry {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("perl", &["pl"], &[], &["perl"])
        .unwrap();
    reg.register_identity("prolog", &["pl"], &[], &["swipl"])
        .unwrap();
    reg.register_identity("python", &["py"], &[], &["python"])
        .unwrap();
    reg
}

/// The shebang decides between bundled languages and between the user's.
#[test]
fn the_shebang_decides_an_extension_several_languages_share() {
    let mut users = LanguageRegistry::for_testing();
    for (name, interpreter) in [("perl", "perl"), ("prolog", "swipl")] {
        applied(users.register_identity_by(name, &["pl"], &[], &[interpreter], ConfigOrigin::User));
    }
    for reg in [perl_and_prolog(), users] {
        let swipl = detect_at("/x/t.pl", Some("#!/usr/bin/env swipl"), &reg);
        let perl = detect_at("/x/t.pl", Some("#!/usr/bin/perl"), &reg);
        assert_eq!(swipl, reg.id_of("prolog"));
        assert_eq!(perl, reg.id_of("perl"));
    }
}

#[test]
fn a_shared_extension_without_a_deciding_shebang_is_one_of_its_languages() {
    let reg = perl_and_prolog();
    let claimants = [reg.id_of("perl"), reg.id_of("prolog")];
    for first_line in [Some("#!/usr/bin/env python3"), Some("print 1;"), None] {
        let id = detect_at("/x/sölve.pl", first_line, &reg);
        assert!(
            id.is_some() && claimants.contains(&id),
            "{first_line:?}: {id:?}"
        );
    }
}

#[test]
fn a_higher_origins_language_gets_a_shared_extension_whatever_the_shebang() {
    for by in [ConfigOrigin::User, ConfigOrigin::Plugin] {
        let mut reg = perl_and_prolog();
        assert_eq!(define(&mut reg, "mine", "pl", by), WriteOutcome::Applied);
        let id = detect_at("/x/t.pl", Some("#!/usr/bin/env swipl"), &reg);
        assert_eq!(id, reg.id_of("mine"), "{by:?}");
    }
}

/// The shebang decides a shared extension through any language its
/// interpreter names, not only the one an extensionless script opens as.
#[test]
fn the_shebang_decides_an_extension_through_any_language_naming_its_interpreter() {
    let mut reg = perl_and_prolog();
    applied(reg.register_identity_by("perl-tests", &["t"], &[], &["perl"], ConfigOrigin::User));

    let id = detect_at("/x/x.pl", Some("#!/usr/bin/perl"), &reg);
    assert_eq!(id, reg.id_of("perl"));
}

#[test]
fn a_longer_extension_wins_over_a_shorter_shared_one() {
    let mut reg = perl_and_prolog();
    reg.register_identity("perl-test", &["t.pl"], &[], &[])
        .unwrap();
    let id = detect_at("/x/a.t.pl", Some("#!/usr/bin/env swipl"), &reg);
    assert_eq!(id, reg.id_of("perl-test"));
}

#[test]
fn a_glob_wins_over_a_shared_extension() {
    let mut reg = perl_and_prolog();
    reg.register_identity("latexmk", &[], &["latexmkrc.pl"], &[])
        .unwrap();
    let id = detect_at("/x/latexmkrc.pl", Some("#!/usr/bin/env swipl"), &reg);
    assert_eq!(id, reg.id_of("latexmk"));
}

/// Only the first line is read for a shebang, and a long interpreter path
/// stays whole.
#[test]
fn the_shebang_is_read_from_the_whole_first_line() {
    let reg = interpreters();
    let shebang = "#!/nix/store/0123456789abcdfghijklmnpqrsvwxyz-python3-3.12.4/bin/python3";
    let paths = DetectPaths {
        as_opened: &AbsolutePath::rooted("/x/run"),
        resolved: &AbsolutePath::rooted("/x/run"),
    };
    let text = Rope::from_str(&format!("{shebang}\n#!/usr/bin/lua\n"));
    assert_eq!(
        detect_language(Some(paths), &text, &reg),
        reg.id_of("python")
    );
}

/// `python` and `lua` registered, as the bundled data names them.
fn interpreters() -> LanguageRegistry {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("python", &[], &[], &["python"])
        .unwrap();
    reg.register_identity("lua", &[], &[], &["lua"]).unwrap();
    reg
}

#[test]
fn a_version_after_the_interpreter_name_is_ignored() {
    let reg = interpreters();
    for line in [
        "#!/usr/bin/python3.12",
        "#!/usr/bin/env python3",
        "#! /usr/bin/python3",
    ] {
        assert_eq!(
            detect_at("/x/run", Some(line), &reg),
            reg.id_of("python"),
            "{line}"
        );
    }
    assert_eq!(
        detect_at("/x/run", Some("#!/usr/bin/lua5.4"), &reg),
        reg.id_of("lua")
    );
}

#[test]
fn env_options_and_assignments_before_the_command_are_skipped() {
    let reg = interpreters();
    for line in [
        "#!/usr/bin/env -S python3 -u",
        "#!/usr/bin/env PYTHONDONTWRITEBYTECODE=1 python3",
        "#!/usr/bin/env -u PYTHONPATH python3",
        "#!/usr/bin/env --chdir /tmp python3",
        "#!/usr/bin/env -i -- python3",
        "#!/usr/bin/env /usr/local/bin/python3",
        "#!/usr/bin/env -L root python3",
        "#!/usr/bin/env -U root/daemon python3",
    ] {
        assert_eq!(
            detect_at("/x/run", Some(line), &reg),
            reg.id_of("python"),
            "{line}"
        );
    }
}

#[test]
fn an_interpreter_named_with_its_version_beats_the_unversioned_name() {
    let mut reg = interpreters();
    reg.register_identity("python2", &[], &[], &["python2"])
        .unwrap();
    assert_eq!(
        detect_at("/x/run", Some("#!/usr/bin/python2"), &reg),
        reg.id_of("python2")
    );
    assert_eq!(
        detect_at("/x/run", Some("#!/usr/bin/python3"), &reg),
        reg.id_of("python")
    );
}

#[test]
fn a_minor_version_falls_back_to_a_major_versioned_name_first() {
    let mut reg = interpreters();
    reg.register_identity("python3", &[], &[], &["python3"])
        .unwrap();
    reg.register_identity("perl5", &[], &[], &["perl5"])
        .unwrap();
    for line in ["#!/usr/bin/python3.12", "#!/usr/bin/env python3.12"] {
        assert_eq!(
            detect_at("/x/run", Some(line), &reg),
            reg.id_of("python3"),
            "{line}"
        );
    }
    assert_eq!(
        detect_at("/x/run", Some("#!/usr/bin/perl5.36.0"), &reg),
        reg.id_of("perl5")
    );
    assert_eq!(
        detect_at("/x/run", Some("#!/usr/bin/lua5.4"), &reg),
        reg.id_of("lua")
    );
}

#[test]
fn a_backslash_separated_interpreter_path_detects_by_its_last_name() {
    let reg = interpreters();
    assert_eq!(
        detect_at("/x/run", Some(r"#!C:\Python312\python"), &reg),
        reg.id_of("python")
    );
}

#[test]
fn a_bare_version_is_no_interpreter_name() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("python", &[], &[], &["python"])
        .unwrap();
    assert_eq!(detect_at("/x/run", Some("#!/usr/bin/3.12"), &reg), None);
}

#[test]
fn detect_language_no_match() {
    let reg = LanguageRegistry::for_testing();
    assert!(detect_at("/x/foo.xyz", None, &reg).is_none());
    assert!(detect_language(None, &Rope::new(), &reg).is_none());
}

/// Extensions are matched case-sensitively, so `"c"` and `"C"` map to
/// distinct languages: `foo.c` detects as `c`, `foo.C` detects as `cpp`.
///
/// Folding extensions to lowercase would send both files to cpp, the
/// later-registered language.
#[test]
fn extension_matching_is_case_sensitive() {
    let mut reg = LanguageRegistry::for_testing();
    reg.register_identity("c", &["c"], &[], &[]).unwrap();
    reg.register_identity("cpp", &["C"], &[], &[]).unwrap();
    assert_eq!(detect_at("/x/foo.c", None, &reg), reg.id_of("c"),);
    assert_eq!(detect_at("/x/foo.C", None, &reg), reg.id_of("cpp"),);
    // Sanity: unrelated extension is still None.
    assert!(detect_at("/x/foo.rs", None, &reg).is_none());
}
