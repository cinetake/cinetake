//! Validate actual localized patterns with isolated Fluent bundles.
//!
//! Message-specific reference arguments and resolver errors are checked without
//! changing the global translator. Selector controls distinguish formatting real
//! branch bodies from merely reaching synthetic branch tags.

use crate::{Bundle, Language, build_bundle};
use fluent_bundle::{FluentArgs, FluentResource};
use fluent_syntax::ast::Entry;

mod contract;
mod validator;

use contract::{Contract, collect_pattern, contracts};
use validator::{
    WITNESSES, args_for, assert_localized_pattern_formats, assert_selector_coverage, render,
};

#[test]
fn each_translation_preserves_its_messages_reference_arguments() {
    let reference = contracts(Language::English);
    for language in Language::ALL {
        for (id, localized) in contracts(language) {
            // The existing release gate handles absent messages. This check also
            // works when non-core languages deliberately lag during development.
            let expected = reference.get(&id).expect("covered by stale-key test");
            assert_eq!(
                localized.variables,
                expected.variables,
                "{}/{id}: callers supply the English message's arguments",
                language.code()
            );
        }
    }
}

#[test]
fn local_patterns_format_without_resolver_errors_across_plural_branches() {
    let reference = contracts(Language::English);
    for language in Language::ALL {
        let bundle = build_bundle(language);
        for (id, localized) in contracts(language) {
            let expected = reference.get(&id).unwrap();
            assert_localized_pattern_formats(&bundle, language, &id, expected, &localized);
        }
    }
}

#[test]
fn negative_control_exposes_a_missing_argument_only_in_the_plural_branch() {
    let source = "message = { $count ->\n    [one] Valid singular\n   *[other] { $typo }\n}\n";
    let mut bundle = Bundle::new_concurrent(vec!["en".parse().unwrap()]);
    bundle
        .add_resource(FluentResource::try_new(source.into()).unwrap())
        .unwrap();
    let mut args = FluentArgs::new();
    args.set("count", 1);
    assert!(render(&bundle, "message", &args).1.is_empty());
    args.set("count", 2);
    assert!(
        !render(&bundle, "message", &args).1.is_empty(),
        "a numeric-one-only loop misses this valid-syntax resolver failure"
    );
}

fn fixture_contract(source: &str) -> Contract {
    let resource = fluent_syntax::parser::parse(source).unwrap();
    let Entry::Message(message) = &resource.body[0] else {
        panic!("fixture must contain one message");
    };
    let mut contract = Contract::default();
    collect_pattern(message.value.as_ref().unwrap(), &mut contract);
    contract
}

fn assert_rejected(operation: impl FnOnce(), expected_reason: &str) {
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation))
        .expect_err("the shared validator must reject this pattern");
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .expect("validator reports a text assertion");
    assert!(
        message.contains(expected_reason),
        "unexpected rejection: {message}"
    );
}

#[test]
fn localized_only_selector_witnesses_expose_a_broken_nondefault_branch() {
    // The reference uses a plain numeric placeable, while Russian needs a
    // localized selector. Both contracts have exactly the same argument name.
    // A missing message reference in the nondefault branch must be exercised by
    // the actual message witness loop, not only by the separate branch-tag probe.
    let reference = fixture_contract("message = { $factor }× faster\n");
    let source = "message = { $factor ->\n    [few] { missing-branch-message }\n   *[other] Valid default\n}\n";
    let localized = fixture_contract(source);
    assert_eq!(reference.variables, localized.variables);
    assert!(reference.selectors.is_empty());
    assert_eq!(localized.selectors.len(), 1);
    assert_selector_coverage(Language::Russian, "message", &localized.selectors[0]);

    let mut bundle = Bundle::new_concurrent(vec!["ru".parse().unwrap()]);
    bundle
        .add_resource(FluentResource::try_new(source.into()).unwrap())
        .unwrap();
    let mut args = FluentArgs::new();
    args.set("factor", 3);
    assert!(
        !render(&bundle, "message", &args).1.is_empty(),
        "the fixture's numeric [few] branch contains a real resolver error"
    );
    assert_rejected(
        || {
            assert_localized_pattern_formats(
                &bundle,
                Language::Russian,
                "message",
                &reference,
                &localized,
            );
        },
        "missing-branch-message",
    );

    let valid = source.replace("{ missing-branch-message }", "Valid few");
    let mut valid_bundle = Bundle::new_concurrent(vec!["ru".parse().unwrap()]);
    valid_bundle
        .add_resource(FluentResource::try_new(valid).unwrap())
        .unwrap();
    assert_localized_pattern_formats(
        &valid_bundle,
        Language::Russian,
        "message",
        &reference,
        &localized,
    );
}

#[test]
fn formatter_witnesses_exercise_literal_only_numeric_branches() {
    let reference = fixture_contract("message = { $count } entries\n");
    let source = "message = { $count ->\n    [42] { missing-literal-branch }\n   *[other] Valid default\n}\n";
    let localized = fixture_contract(source);
    assert_eq!(reference.variables, localized.variables);
    assert_eq!(localized.selectors.len(), 1);
    // The branch-tag probe already reaches [42]. Replacing the original branch
    // body with a tag must not stand in for formatting that body's references.
    assert_selector_coverage(Language::English, "message", &localized.selectors[0]);
    let mut bundle = Bundle::new_concurrent(vec!["en".parse().unwrap()]);
    bundle
        .add_resource(FluentResource::try_new(source.into()).unwrap())
        .unwrap();
    assert!(
        !render(&bundle, "message", &args_for(&reference, &localized, 42.0))
            .1
            .is_empty(),
        "the valid-syntax [42] body contains a real Fluent resolver error"
    );
    assert_rejected(
        || {
            assert_localized_pattern_formats(
                &bundle,
                Language::English,
                "message",
                &reference,
                &localized,
            );
        },
        "missing-literal-branch",
    );

    let valid = source.replace("{ missing-literal-branch }", "Valid forty-two");
    let mut valid_bundle = Bundle::new_concurrent(vec!["en".parse().unwrap()]);
    valid_bundle
        .add_resource(FluentResource::try_new(valid).unwrap())
        .unwrap();
    assert_localized_pattern_formats(
        &valid_bundle,
        Language::English,
        "message",
        &reference,
        &localized,
    );
}

#[test]
fn formatter_rejects_multiple_or_nested_selectors_until_cartesian_coverage_exists() {
    let reference = fixture_contract("message = { $count } / { $total }\n");
    let fixtures = [
        (
            "multiple",
            concat!(
                "message =\n",
                "    { $count ->\n",
                "        [one] First\n",
                "       *[other] Later\n",
                "    } { $total ->\n",
                "        [one] Single\n",
                "       *[other] Several\n",
                "    }\n",
            ),
        ),
        (
            "nested",
            concat!(
                "message = { $count ->\n",
                "    [one] { $total ->\n",
                "        [one] One pair\n",
                "       *[other] One outer, several inner\n",
                "    }\n",
                "   *[other] Several outer\n",
                "}\n",
            ),
        ),
    ];
    for (shape, source) in fixtures {
        let localized = fixture_contract(source);
        assert_eq!(reference.variables, localized.variables);
        assert_eq!(
            localized.selectors.len(),
            2,
            "valid {shape} selector fixture"
        );
        let mut bundle = Bundle::new_concurrent(vec!["en".parse().unwrap()]);
        bundle
            .add_resource(FluentResource::try_new(source.into()).unwrap())
            .unwrap();
        // Both patterns and every individual selector are valid. The problem is
        // the missing cross-product of independent argument values, not syntax.
        for number in WITNESSES {
            assert!(
                render(
                    &bundle,
                    "message",
                    &args_for(&reference, &localized, number)
                )
                .1
                .is_empty()
            );
        }
        for selector in &localized.selectors {
            assert_selector_coverage(Language::English, "message", selector);
        }
        assert_rejected(
            || {
                assert_localized_pattern_formats(
                    &bundle,
                    Language::English,
                    "message",
                    &reference,
                    &localized,
                );
            },
            "Cartesian witness coverage",
        );
    }
}
