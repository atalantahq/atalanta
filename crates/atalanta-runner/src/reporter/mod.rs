// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

pub mod allure;
pub mod ctrf;
pub mod failures;
pub mod github;
pub mod html;
pub mod json;
pub mod junit;
pub mod metrics;
pub mod sarif;

/// `repeat 2, step 1` from a row name or trace label such as
/// `tap (repeat 2, step 1)`: the steps of a `repeat:` body share the
/// repeat's index.
pub(crate) fn repeat_tag(text: &str) -> Option<&str> {
    let rest = &text[text.rfind("(repeat ")? + 1..];
    Some(&rest[..rest.find(')')?])
}

/// The step's number as reports print it: `3`, or `3.2` for the second step
/// of the repeat at step 3.
pub(crate) fn step_number(index: usize, text: &str) -> String {
    match repeat_tag(text).and_then(|t| t.rsplit_once("step ")) {
        Some((_, k)) => format!("{}.{k}", index + 1),
        None => (index + 1).to_string(),
    }
}
