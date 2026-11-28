// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Turning a single action into a YAML step: `{ "tap": { ... } }`. Shared by
//! the explorer and the MCP recorder.

use anyhow::anyhow;
use atalanta_common::{Action, AtalantaError, Direction, Result, Selector};
use atalanta_core::env::escape;
use serde_yaml::Value;

/// One step mapping: `{ key: value }`.
pub fn one(key: &str, value: Value) -> Value {
    let mut m = serde_yaml::Mapping::new();
    m.insert(Value::String(key.to_string()), value);
    Value::Mapping(m)
}

/// A selector as its YAML map, escaped for suite interpolation.
pub fn selector_value(sel: &Selector) -> Value {
    Value::Mapping(crate::selector::selector_yaml(sel))
}

/// An action as a YAML step. `text` is already the ready-made text value
/// (explore maps its `ValueSlot` placeholder first; the MCP recorder builds
/// its secret/escaped literal itself). `None` for an inputText returns the
/// same Internal error explore returns today.
pub fn action_step(action: &Action, text: Option<Value>) -> Result<Value> {
    let step = |name: &str, arg: Value| one(name, arg);
    Ok(match action {
        Action::LaunchApp { clear_state, .. } => step(
            "launchApp",
            if *clear_state {
                one("clearState", Value::Bool(true))
            } else {
                Value::Mapping(serde_yaml::Mapping::new())
            },
        ),
        Action::Tap { selector } => step("tap", selector_value(selector)),
        Action::DoubleTap { selector } => step("doubleTap", selector_value(selector)),
        Action::LongPress {
            selector,
            duration_ms,
        } => {
            let mut pairs = serde_yaml::Mapping::new();
            pairs.insert("selector".into(), selector_value(selector));
            if let Some(ms) = duration_ms {
                pairs.insert("durationMs".into(), Value::Number((*ms).into()));
            }
            step("longPress", Value::Mapping(pairs))
        }
        Action::InputText { selector, .. } => {
            let text = match text {
                Some(text) => text,
                // A recorded input always has its slot; never fall back to
                // a raw value that could be a secret.
                None => {
                    return Err(internal(format!(
                        "inputText into {selector} has no value slot"
                    )))
                }
            };
            step(
                "inputText",
                Value::Mapping({
                    let mut m = serde_yaml::Mapping::new();
                    m.insert("selector".into(), selector_value(selector));
                    m.insert("text".into(), text);
                    m
                }),
            )
        }
        Action::ClearText { selector } => step("clearText", selector_value(selector)),
        Action::AssertVisible { selector } => step("assertVisible", selector_value(selector)),
        Action::AssertNotVisible { selector } => step("assertNotVisible", selector_value(selector)),
        // Everything the explored swipe had: a scroll inside a picker or a
        // lane stroke replayed as a whole-screen swipe tested a different
        // action (review 08 F4).
        Action::Swipe {
            direction,
            from,
            to,
            within,
        } if direction.is_some() || (from.is_some() && to.is_some()) => {
            let point = |(x, y): (i32, i32)| {
                Value::Mapping({
                    let mut m = serde_yaml::Mapping::new();
                    m.insert("x".into(), Value::Number(x.into()));
                    m.insert("y".into(), Value::Number(y.into()));
                    m
                })
            };
            let mut pairs = serde_yaml::Mapping::new();
            if let Some(d) = direction {
                pairs.insert(
                    "direction".into(),
                    Value::String(escape(match d {
                        Direction::Up => "up",
                        Direction::Down => "down",
                        Direction::Left => "left",
                        Direction::Right => "right",
                    })),
                );
            }
            if let (Some(a), Some(b)) = (from, to) {
                pairs.insert("from".into(), point(*a));
                pairs.insert("to".into(), point(*b));
            }
            if let Some(w) = within {
                pairs.insert("within".into(), selector_value(w));
            }
            step("swipe", Value::Mapping(pairs))
        }
        Action::ScrollUntilVisible {
            selector,
            direction,
            max_scrolls,
            within,
        } => {
            let mut pairs = serde_yaml::Mapping::new();
            pairs.insert("selector".into(), selector_value(selector));
            pairs.insert(
                "direction".into(),
                Value::String(escape(match direction {
                    Direction::Up => "up",
                    Direction::Down => "down",
                    Direction::Left => "left",
                    Direction::Right => "right",
                })),
            );
            pairs.insert("maxScrolls".into(), Value::Number((*max_scrolls).into()));
            if let Some(w) = within {
                pairs.insert("within".into(), selector_value(w));
            }
            step("scrollUntilVisible", Value::Mapping(pairs))
        }
        Action::PressKey { key } => step(
            "pressKey",
            Value::Mapping({
                let mut m = serde_yaml::Mapping::new();
                m.insert("key".into(), Value::String(key.name().into()));
                m
            }),
        ),
        Action::Wait { ms } => step(
            "wait",
            Value::Mapping({
                let mut m = serde_yaml::Mapping::new();
                m.insert("ms".into(), Value::Number((*ms).into()));
                m
            }),
        ),
        Action::GoBack => step("goBack", Value::Mapping(serde_yaml::Mapping::new())),
        Action::Drag { from, to, .. } => step(
            "drag",
            Value::Mapping({
                let mut m = serde_yaml::Mapping::new();
                m.insert("from".into(), selector_value(from));
                m.insert("to".into(), selector_value(to));
                m
            }),
        ),
        other => return Err(internal(format!("explore can't write {other:?} as a step"))),
    })
}

fn internal(msg: String) -> AtalantaError {
    AtalantaError::Internal(anyhow!(msg))
}
