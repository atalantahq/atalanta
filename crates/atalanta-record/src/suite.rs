// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! A whole suite, and a step as the one line the console shows.

use serde_yaml::{Mapping, Value};

/// A suite with one test. `tags` is left out when empty.
pub fn suite(app_id: &str, name: &str, tags: &[&str], steps: Vec<Value>) -> String {
    let mut test = Mapping::new();
    test.insert("name".into(), name.into());
    if !tags.is_empty() {
        test.insert(
            "tags".into(),
            Value::Sequence(tags.iter().map(|t| (*t).into()).collect()),
        );
    }
    test.insert("steps".into(), Value::Sequence(steps));
    let mut root = Mapping::new();
    root.insert("appId".into(), app_id.into());
    root.insert("tests".into(), Value::Sequence(vec![Value::Mapping(test)]));
    serde_yaml::to_string(&Value::Mapping(root)).unwrap_or_default()
}

/// A step as one list item in flow style: `- tap: { text: "Pay", index: 1 }`.
pub fn flow_line(step: &Value) -> String {
    match step {
        Value::Mapping(m) if m.len() == 1 => {
            let (k, v) = m.iter().next().expect("one entry");
            format!("- {}: {}", key(k), flow(v))
        }
        other => format!("- {}", flow(other)),
    }
}

fn flow(v: &Value) -> String {
    match v {
        Value::Mapping(m) if m.is_empty() => "{}".into(),
        Value::Mapping(m) => {
            let items: Vec<String> = m
                .iter()
                .map(|(k, v)| format!("{}: {}", key(k), flow(v)))
                .collect();
            format!("{{ {} }}", items.join(", "))
        }
        Value::Sequence(seq) => {
            format!("[{}]", seq.iter().map(flow).collect::<Vec<_>>().join(", "))
        }
        Value::String(s) => double_quoted(s),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        Value::Tagged(t) => format!("{} {}", t.tag, flow(&t.value)),
    }
}

fn key(k: &Value) -> String {
    match k {
        Value::String(s) => s.clone(),
        other => flow(other),
    }
}

fn double_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Other control characters (and NEL, U+2028/9) are not
            // printable YAML: written raw they fail to load or fold into
            // a space, so the saved selector would no longer match.
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::action_step;
    use atalanta_common::{Action, Direction, Relation, Selector};

    fn text(t: &str) -> Selector {
        Selector::Text(t.into())
    }

    #[test]
    fn flow_lines_load_back_as_the_same_step() {
        let twin = Selector::Index {
            selector: Box::new(text("Buy")),
            index: 1,
        };
        let scoped = Selector::Relative {
            target: Box::new(text("Delete")),
            relation: Relation::ChildOf,
            anchor: Box::new(Selector::Id("row_3".into())),
        };
        let actions = [
            Action::Tap { selector: twin },
            Action::Tap { selector: scoped },
            Action::AssertVisible {
                selector: text("Line\u{2028}two \"quoted\" ${HOME}"),
            },
            Action::ScrollUntilVisible {
                selector: text("Terms"),
                direction: Direction::Down,
                max_scrolls: 10,
                within: None,
            },
        ];
        for a in &actions {
            let step = action_step(a, None).unwrap();
            let line = flow_line(&step);
            assert!(!line.contains('\n'), "{line}");
            let back: Vec<Value> = serde_yaml::from_str(&line).unwrap();
            assert_eq!(back, vec![step], "{line}");
        }
        let typed = action_step(
            &Action::InputText {
                selector: Selector::Id("email".into()),
                text: String::new(),
            },
            Some("a@b.c".into()),
        )
        .unwrap();
        let back: Vec<Value> = serde_yaml::from_str(&flow_line(&typed)).unwrap();
        assert_eq!(back, vec![typed]);
    }

    #[test]
    fn a_suite_loads_with_the_suite_parser() {
        let steps = vec![
            action_step(
                &Action::Tap {
                    selector: text("Pay"),
                },
                None,
            )
            .unwrap(),
            action_step(
                &Action::AssertVisible {
                    selector: text("Paid"),
                },
                None,
            )
            .unwrap(),
        ];
        let yaml = suite("com.example", "pay", &["recorded"], steps);
        let parsed = atalanta_core::parser::parse_suite_from_str(&yaml).unwrap();
        assert_eq!(parsed.tests.len(), 1);
        assert_eq!(parsed.tests[0].steps.len(), 2);
        assert!(yaml.find("tags").unwrap() < yaml.find("steps").unwrap());
    }
}
