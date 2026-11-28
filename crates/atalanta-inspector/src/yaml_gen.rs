// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! The console's step snippets and saved flows, written by `atalanta-record`.
//! A snippet is one flow-style list item (`- tap: { text: "Pay", index: 1 }`)
//! that the UI shows and later sends back to `/api/flow/save`.

use atalanta_common::types::{Action, Direction, Selector};
use atalanta_record::step::{action_step, one};
use atalanta_record::suite::{flow_line, suite};
use serde_yaml::Value;

fn snippet(action: Action, text: Option<Value>) -> String {
    flow_line(&action_step(&action, text).expect("the console's steps all have a YAML form"))
}

pub fn tap_yaml(selector: &Selector) -> String {
    snippet(
        Action::Tap {
            selector: selector.clone(),
        },
        None,
    )
}

/// The typed text is escaped like any recorded string: a suite fills
/// `${NAME}` when it loads, and typed text never reads a variable.
pub fn type_text_yaml(selector: &Selector, text: &str) -> String {
    snippet(
        Action::InputText {
            selector: selector.clone(),
            text: String::new(),
        },
        Some(atalanta_core::env::escape(text).into()),
    )
}

pub fn swipe_yaml(direction: &str) -> String {
    let direction = match direction {
        "up" => Direction::Up,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "right" => Direction::Right,
        other => return flow_line(&one("swipe", one("direction", other.into()))),
    };
    snippet(
        Action::Swipe {
            direction: Some(direction),
            from: None,
            to: None,
            within: None,
        },
        None,
    )
}

pub fn assert_visible_yaml(selector: &Selector) -> String {
    snippet(
        Action::AssertVisible {
            selector: selector.clone(),
        },
        None,
    )
}

/// A complete, runnable suite with one test made of the recorded steps. Each
/// step is a list item (`- tap: …`) or a bare step (`tap: …`); one that isn't
/// a single valid step is refused.
pub fn flow_yaml(name: &str, app_id: &str, step_yamls: &[String]) -> Result<String, String> {
    let steps = step_yamls
        .iter()
        .enumerate()
        .map(|(i, y)| {
            let bad = |why: String| format!("Step {}: {why}", i + 1);
            match serde_yaml::from_str::<Value>(y)
                .map_err(|e| bad(format!("not valid YAML: {e}")))?
            {
                Value::Sequence(mut items) if items.len() == 1 => Ok(items.remove(0)),
                step @ Value::Mapping(_) => Ok(step),
                _ => Err(bad("must be exactly one step".into())),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(suite(app_id, name, &[], steps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atalanta_common::types::Relation;

    /// S1/S2: role, name and state selectors are written as the DSL keys
    /// and parse back to the same selector.
    #[test]
    fn role_name_and_state_selectors_round_trip() {
        let sel = Selector::Compound(vec![
            Selector::Role("checkbox".into()),
            Selector::Name("Remember \"me\"".into()),
            Selector::Checked(false),
            Selector::Enabled(true),
        ]);
        let yaml = flow_yaml("recorded", "com.app", &[tap_yaml(&sel)]).unwrap();
        let suite = atalanta_core::parser::parse_suite_from_str(&yaml).unwrap();
        match &suite.tests[0].steps[0].action {
            atalanta_common::Action::Tap { selector } => assert_eq!(selector, &sel, "{yaml}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn saved_flows_parse_whether_steps_come_as_list_items_or_bare() {
        let yaml = flow_yaml(
            "recorded",
            "com.app",
            &[
                "- launchApp: {}".into(),
                "tap: { text: \"Battery\" }".into(),
                "inputText:\n  selector: { id: \"q\" }\n  text: \"hi\"".into(),
            ],
        )
        .unwrap();
        let suite = atalanta_core::parser::parse_suite_from_str(&yaml).unwrap();
        assert_eq!(suite.tests[0].steps.len(), 3, "{yaml}");
    }

    #[test]
    fn a_recorded_flow_is_a_suite_that_parses() {
        let pay = Selector::Index {
            selector: Box::new(Selector::Compound(vec![
                Selector::Text("Pay \"now\"".into()),
                Selector::ClassName("Button".into()),
            ])),
            index: 1,
        };
        let edit = Selector::Relative {
            target: Box::new(Selector::Text("Edit".into())),
            relation: Relation::Below,
            anchor: Box::new(Selector::Text("Shipping".into())),
        };
        let yaml = flow_yaml(
            "checkout: café",
            "com.example",
            &[
                tap_yaml(&pay),
                type_text_yaml(&Selector::Id("email".into()), "a@b.c"),
                assert_visible_yaml(&edit),
                swipe_yaml("up"),
            ],
        )
        .unwrap();
        let suite = atalanta_core::parser::parse_suite_from_str(&yaml)
            .unwrap_or_else(|e| panic!("{e}\n{yaml}"));
        assert_eq!(suite.tests[0].name, "checkout: café");
        assert_eq!(suite.tests[0].steps.len(), 4);
        match &suite.tests[0].steps[0].action {
            atalanta_common::types::Action::Tap { selector } => assert_eq!(selector, &pay),
            other => panic!("{other:?}"),
        }
        match &suite.tests[0].steps[2].action {
            atalanta_common::types::Action::AssertVisible { selector } => {
                assert_eq!(selector, &edit)
            }
            other => panic!("{other:?}"),
        }
    }
    /// V1: a label with a control character or a Unicode line break (a
    /// copied-in U+2028 is common in web text) must come back from the
    /// suite parser as itself: YAML folds a raw NEL/LS/PS inside a quoted
    /// scalar into a space and refuses other control characters.
    #[test]
    fn labels_with_control_and_line_break_characters_round_trip() {
        for text in [
            "Foo\u{2028}Bar",
            "Foo\u{2029}Bar",
            "Foo\u{85}Bar",
            "Foo\u{7}Bar",
            "tab\there",
            "\u{1b}[0m",
        ] {
            let sel = Selector::Text(text.into());
            let yaml = flow_yaml("n", "com.app", &[tap_yaml(&sel)]).unwrap();
            let suite = atalanta_core::parser::parse_suite_from_str(&yaml)
                .unwrap_or_else(|e| panic!("{text:?}: {e}\n{yaml}"));
            match &suite.tests[0].steps[0].action {
                atalanta_common::types::Action::Tap { selector } => {
                    assert_eq!(selector, &sel, "{text:?}\n{yaml}")
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn snippets_for_plain_selectors_keep_their_shape() {
        let pay = Selector::Text("Pay".into());
        let login = Selector::Id("login".into());
        let twin = Selector::Index {
            selector: Box::new(Selector::Text("Buy".into())),
            index: 1,
        };
        assert_eq!(tap_yaml(&pay), r#"- tap: { text: "Pay" }"#);
        assert_eq!(tap_yaml(&twin), r#"- tap: { text: "Buy", index: 1 }"#);
        assert_eq!(
            assert_visible_yaml(&login),
            r#"- assertVisible: { id: "login" }"#
        );
        assert_eq!(
            type_text_yaml(&login, "hi"),
            r#"- inputText: { selector: { id: "login" }, text: "hi" }"#
        );
        assert_eq!(swipe_yaml("up"), r#"- swipe: { direction: "up" }"#);
    }

    #[test]
    fn a_step_that_is_not_one_valid_step_is_refused() {
        for bad in ["- tap: { text: \"a\" ", "- tap: {}\n- tap: {}", "just text"] {
            assert!(flow_yaml("n", "a", &[bad.to_string()]).is_err(), "{bad}");
        }
    }
}
