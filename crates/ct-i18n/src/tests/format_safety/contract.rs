//! Per-message and per-attribute caller contracts, independent of global locale.

use crate::Language;
use fluent_syntax::ast::{
    CallArguments, Entry, Expression, InlineExpression, Pattern, PatternElement, VariantKey,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Contract {
    pub(super) variables: BTreeSet<String>,
    pub(super) selectors: Vec<Selector>,
}

pub(super) struct Selector {
    pub(super) argument: String,
    pub(super) variants: Vec<(String, bool)>,
}

pub(super) fn collect_pattern(pattern: &Pattern<&str>, out: &mut Contract) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            collect_expression(expression, out);
        }
    }
}

fn collect_arguments(arguments: &CallArguments<&str>, out: &mut Contract) {
    for value in &arguments.positional {
        collect_inline(value, out);
    }
    for argument in &arguments.named {
        collect_inline(&argument.value, out);
    }
}

fn collect_inline(value: &InlineExpression<&str>, out: &mut Contract) {
    match value {
        InlineExpression::VariableReference { id } => {
            out.variables.insert(id.name.to_owned());
        }
        InlineExpression::Placeable { expression } => collect_expression(expression, out),
        InlineExpression::FunctionReference { arguments, .. } => collect_arguments(arguments, out),
        InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => collect_arguments(arguments, out),
        _ => {}
    }
}

fn collect_expression(expression: &Expression<&str>, out: &mut Contract) {
    match expression {
        Expression::Inline(value) => collect_inline(value, out),
        Expression::Select { selector, variants } => {
            collect_inline(selector, out);
            // Current resources use numeric variable selectors. Refuse to claim
            // coverage if a new selector kind needs different witness generation.
            let InlineExpression::VariableReference { id } = selector else {
                panic!("add witnesses for the new selector kind: {selector:?}");
            };
            out.selectors.push(Selector {
                argument: id.name.to_owned(),
                variants: variants
                    .iter()
                    .map(|variant| {
                        let key = match &variant.key {
                            VariantKey::Identifier { name } => (*name).to_owned(),
                            VariantKey::NumberLiteral { value } => (*value).to_owned(),
                        };
                        (key, variant.default)
                    })
                    .collect(),
            });
            for variant in variants {
                collect_pattern(&variant.value, out);
            }
        }
    }
}

pub(super) fn contracts(language: Language) -> BTreeMap<String, Contract> {
    let mut result = BTreeMap::new();
    for (_, source) in language.sources() {
        let resource = fluent_syntax::parser::parse(*source).expect("covered by parser test");
        for entry in resource.body {
            if let Entry::Message(message) = entry {
                if let Some(value) = message.value {
                    let mut contract = Contract::default();
                    collect_pattern(&value, &mut contract);
                    assert!(
                        result
                            .insert(message.id.name.to_owned(), contract)
                            .is_none()
                    );
                }
                for attribute in message.attributes {
                    let mut contract = Contract::default();
                    collect_pattern(&attribute.value, &mut contract);
                    let id = format!("{}.{}", message.id.name, attribute.id.name);
                    assert!(result.insert(id, contract).is_none());
                }
            }
        }
    }
    result
}
