// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! A selector as a YAML mapping, shared by the three places that write suite
//! steps. `selector_yaml` escapes strings for suite interpolation
//! (`${NAME}` → `$${NAME}`); `selector_plain` leaves them as-is for tool
//! arguments, which nothing interpolates.

use atalanta_common::types::Selector;
use atalanta_core::env::escape;
use serde_yaml::{Mapping, Value};

/// A selector as a suite writes it (`{id: ok}`, `{text: Buy, index: 1}`).
/// Its strings are escaped for interpolation: a suite fills `${NAME}` in
/// every string when it loads, so an app label `Pay ${amount}` is written
/// `Pay $${amount}`, still matches that label, and reads no variable.
pub fn selector_yaml(s: &Selector) -> Mapping {
    let mut m = Mapping::new();
    fill(&mut m, s, true);
    m
}

/// A selector's values as-is (used for tool arguments, which nothing
/// interpolates).
pub fn selector_plain(s: &Selector) -> Mapping {
    let mut m = Mapping::new();
    fill(&mut m, s, false);
    m
}

/// One shared fill: escaped when `esc` (a suite string), raw otherwise.
fn fill(m: &mut Mapping, s: &Selector, esc: bool) {
    let mut put = |k: &str, v: Value| {
        m.insert(Value::String(k.to_string()), v);
    };
    let value = |v: &str| {
        if esc {
            escape(v).into()
        } else {
            v.into()
        }
    };
    match s {
        Selector::Id(v) => put("id", value(v)),
        Selector::Text(v) => put("text", value(v)),
        Selector::TextContains(v) => put("textContains", value(v)),
        Selector::TextMatches(v) => put("textMatches", value(v)),
        Selector::IdMatches(v) => put("idMatches", value(v)),
        Selector::AccessibilityId(v) => put("accessibilityId", value(v)),
        Selector::ClassName(v) => put("className", value(v)),
        Selector::Css(v) => put("css", value(v)),
        Selector::XPath(v) => put("xpath", value(v)),
        Selector::Role(v) => put("role", value(v)),
        Selector::Name(v) => put("name", value(v)),
        Selector::Checked(b) => put("checked", Value::Bool(*b)),
        Selector::Focused(b) => put("focused", Value::Bool(*b)),
        Selector::Selected(b) => put("selected", Value::Bool(*b)),
        Selector::Enabled(b) => put("enabled", Value::Bool(*b)),
        Selector::Index { selector, index } => {
            fill(m, selector, esc);
            m.insert(
                Value::String("index".to_string()),
                Value::Number((*index as u64).into()),
            );
        }
        Selector::Compound(parts) => {
            for p in parts {
                fill(m, p, esc);
            }
        }
        Selector::Relative {
            target,
            relation,
            anchor,
        } => {
            fill(m, target, esc);
            let mut a = Mapping::new();
            fill(&mut a, anchor, esc);
            m.insert(Value::String(relation.to_string()), Value::Mapping(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suite_strings_are_escaped_and_tool_arguments_are_not() {
        let sel = Selector::Text("Pay ${AMOUNT}".into());
        let get = |m: Mapping| m.get("text").and_then(Value::as_str).unwrap().to_string();
        assert_eq!(get(selector_yaml(&sel)), "Pay $${AMOUNT}");
        assert_eq!(get(selector_plain(&sel)), "Pay ${AMOUNT}");
    }
}
