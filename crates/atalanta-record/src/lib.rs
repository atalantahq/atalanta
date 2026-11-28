// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Atalanta's recorded-step model: selector ranking and the suite YAML writer.
//!
//! One writer of the same YAML, shared by the explorer, the MCP recorder and
//! the inspector console: [`step::action_step`], [`selector::selector_yaml`],
//! [`suite::suite`] and [`suite::flow_line`]. The ranker (`rank`) is the
//! console's selector generator, moved here unchanged from
//! `crates/atalanta-inspector/src/selector_gen.rs`.

pub mod rank;
pub mod selector;
pub mod step;
pub mod suite;
