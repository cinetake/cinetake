//! Format real patterns and independently verify selector branch reachability.

use crate::{Bundle, Language};
use fluent_bundle::{FluentArgs, FluentError, FluentResource};
use std::collections::BTreeSet;

use super::contract::{Contract, Selector};

pub(super) const WITNESSES: [f64; 12] = [
    0.0,
    1.0,
    2.0,
    3.0,
    5.0,
    11.0,
    21.0,
    22.0,
    101.0,
    1_000_000.0,
    1.5,
    0.5,
];

pub(super) fn args_for(
    reference: &Contract,
    localized: &Contract,
    number: f64,
) -> FluentArgs<'static> {
    let mut args = FluentArgs::new();
    for name in &reference.variables {
        // Counts exercise plural selection. Other placeholders receive realistic
        // strings, including punctuation that must not be parsed as Fluent input.
        let numeric = matches!(
            name.as_str(),
            "count"
                | "found"
                | "expected"
                | "index"
                | "number"
                | "done"
                | "total"
                | "width"
                | "height"
                | "size"
                | "x"
                | "y"
                | "value"
        ) || reference
            .selectors
            .iter()
            .chain(&localized.selectors)
            .any(|selector| selector.argument == *name);
        if numeric {
            args.set(name.clone(), number);
        } else {
            args.set(name.clone(), format!("sample-{name}: path/é漢字"));
        }
    }
    args
}

fn witnesses<'a>(selectors: impl Iterator<Item = &'a Selector>) -> Vec<f64> {
    let mut numbers = WITNESSES.to_vec();
    for selector in selectors {
        for (key, _) in &selector.variants {
            if let Ok(number) = key.parse::<f64>() {
                assert!(number.is_finite(), "selector literal must be finite: {key}");
                numbers.push(number);
            }
        }
    }
    numbers.sort_by(f64::total_cmp);
    numbers.dedup_by(|left, right| *left == *right);
    numbers
}

pub(super) fn render(
    bundle: &Bundle,
    id: &str,
    args: &FluentArgs<'_>,
) -> (String, Vec<FluentError>) {
    let (message_id, attribute) = id
        .split_once('.')
        .map_or((id, None), |(id, attr)| (id, Some(attr)));
    let message = bundle
        .get_message(message_id)
        .expect("local message; no English fallback");
    let pattern = match attribute {
        Some(name) => message.get_attribute(name).unwrap().value(),
        None => message.value().unwrap(),
    };
    let mut errors = Vec::new();
    let text = bundle
        .format_pattern(pattern, Some(args), &mut errors)
        .into_owned();
    (text, errors)
}

pub(super) fn assert_selector_coverage(language: Language, id: &str, selector: &Selector) {
    // Replace branch text only, preserving the locale, selector and variant keys.
    // Branch tags prove that the witness matrix actually reaches every declared
    // category, rather than merely formatting 'one' without errors in each locale.
    let mut source = format!("probe = {{ ${} ->\n", selector.argument);
    for (index, (key, default)) in selector.variants.iter().enumerate() {
        source.push_str(&format!(
            "    {}[{key}] branch-{index}\n",
            if *default { "*" } else { "" }
        ));
    }
    source.push_str("}\n");
    let mut bundle = Bundle::new_concurrent(vec![language.code().parse().unwrap()]);
    bundle.set_use_isolating(false);
    bundle
        .add_resource(FluentResource::try_new(source).unwrap())
        .unwrap();
    let mut witnessed = BTreeSet::new();
    for number in witnesses(std::iter::once(selector)) {
        let mut args = FluentArgs::new();
        args.set(selector.argument.clone(), number);
        let (text, errors) = render(&bundle, "probe", &args);
        assert!(
            errors.is_empty(),
            "{}/{id}: plural probe {number}: {errors:?}",
            language.code()
        );
        witnessed.insert(text);
    }
    let expected: BTreeSet<_> = (0..selector.variants.len())
        .map(|index| format!("branch-{index}"))
        .collect();
    assert_eq!(
        witnessed,
        expected,
        "{}/{id}: extend witnesses for uncovered plural branches",
        language.code()
    );
}

// Negative controls exercise the same validator as the shipped locale patterns.
pub(super) fn assert_localized_pattern_formats(
    bundle: &Bundle,
    language: Language,
    id: &str,
    expected: &Contract,
    localized: &Contract,
) {
    // A single list of shared numeric values is not the cross-product needed for
    // independent or nested selectors. Reject these shapes until that exists.
    assert!(
        expected.selectors.len() <= 1 && localized.selectors.len() <= 1,
        "{}/{id}: multiple or nested selectors need Cartesian witness coverage",
        language.code()
    );
    for number in witnesses(expected.selectors.iter().chain(&localized.selectors)) {
        let args = args_for(expected, localized, number);
        let (text, errors) = render(bundle, id, &args);
        assert!(
            errors.is_empty(),
            "{}/{id}, witness {number}: {errors:?}",
            language.code()
        );
        assert!(
            !text.trim().is_empty(),
            "{}/{id}: empty output",
            language.code()
        );
    }
    for selector in &localized.selectors {
        assert_selector_coverage(language, id, selector);
    }
}
