// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Features that ship but haven't run on a device yet (docs/STATUS.md).
//! `atalanta run` and `validate` warn once for each one a suite uses.

use atalanta_common::config::Framework;
use atalanta_common::{Action, Key, Platform, Selector, TestSuite};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Experimental {
    pub feature: &'static str,
    pub note: &'static str,
}

const SIM_ONLY: &str =
    "run on emulators and simulators only, not yet on a real device (docs/STATUS.md)";

pub fn experimental_features(suite: &TestSuite) -> Vec<Experimental> {
    let config = &suite.config;
    let ios = matches!(config.platform, Some(Platform::Ios));
    let steps = || {
        suite
            .tests
            .iter()
            .flat_map(|t| &t.steps)
            .chain(suite.flows.iter().flat_map(|f| &f.steps))
            .map(|s| &s.action)
    };
    let mut found = Vec::new();
    let mut flag = |on: bool, feature: &'static str, note: &'static str| {
        if on {
            found.push(Experimental { feature, note });
        }
    };
    flag(
        config.screenshots.freeze_status_bar,
        "freezeStatusBar",
        "run on an Android emulator and iOS simulators only; real iPhones have no status bar override",
    );
    flag(
        config.performance.enabled,
        "config.performance (memory check)",
        SIM_ONLY,
    );
    flag(
        matches!(config.sync.mode, atalanta_common::SyncMode::Native),
        "sync.mode: native (in-app sync probe)",
        SIM_ONLY,
    );
    flag(
        config.framework == Some(Framework::ReactNative),
        "framework: react_native",
        SIM_ONLY,
    );
    flag(
        config.framework == Some(Framework::Flutter),
        "framework: flutter",
        SIM_ONLY,
    );
    flag(
        ios && steps().any(|a| matches!(a, Action::PressKey { key: Key::Back })),
        "pressKey: back on iOS",
        SIM_ONLY,
    );
    flag(
        ios && steps().any(targets_picker),
        "iOS picker wheels",
        SIM_ONLY,
    );
    flag(
        config.web.as_ref().and_then(|w| w.browser)
            == Some(atalanta_common::test_types::WebBrowser::Firefox),
        "web.browser: firefox",
        "new: headless Firefox on macOS and Linux only; no mocks, network wait, cross-origin frames or video yet",
    );
    flag(
        setting_on(config.settings.as_ref(), "ios", "allowWifiRunner"),
        "ios.allowWifiRunner",
        "run on an iPhone over Wi-Fi only up to the runner's launch",
    );
    found
}

/// `settings: { ios: { allowWifiRunner: … } }` or the flat
/// `settings: { ios.allowWifiRunner: … }`, as true, 1, "1" or "true".
fn setting_on(settings: Option<&serde_json::Value>, group: &str, key: &str) -> bool {
    let Some(map) = settings.and_then(|s| s.as_object()) else {
        return false;
    };
    let value = map
        .get(&format!("{group}.{key}"))
        .or_else(|| map.get(group)?.get(key));
    match value {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64() == Some(1),
        Some(serde_json::Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn targets_picker(action: &Action) -> bool {
    fn picker(sel: &Selector) -> bool {
        match sel {
            Selector::ClassName(c) => c.to_ascii_lowercase().contains("picker"),
            Selector::Compound(all) => all.iter().any(picker),
            Selector::Relative { target, anchor, .. } => picker(target) || picker(anchor),
            Selector::Index { selector, .. } => picker(selector),
            _ => false,
        }
    }
    match action {
        Action::Tap { selector }
        | Action::InputText { selector, .. }
        | Action::AssertVisible { selector }
        | Action::ScrollUntilVisible { selector, .. }
        | Action::Swipe {
            within: Some(selector),
            ..
        } => picker(selector),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn features(config: &str, steps: &str) -> Vec<&'static str> {
        let yaml = format!(
            "appId: com.example\nconfig:\n{config}\ntests:\n- name: t\n  steps:\n    - launchApp: {{ appId: com.example }}\n{steps}"
        );
        let suite = crate::parse_suite_from_str(&yaml).expect("suite parses");
        experimental_features(&suite)
            .into_iter()
            .map(|e| e.feature)
            .collect()
    }

    #[test]
    fn experimental_none_for_a_plain_suite() {
        assert!(features("  platform: android", "").is_empty());
    }

    #[test]
    fn experimental_config_features_are_reported_once_in_order() {
        assert_eq!(
            features(
                "  performance:\n    enabled: true\n  screenshots:\n    freezeStatusBar: true",
                "    - launchApp: { appId: com.example }\n"
            ),
            ["freezeStatusBar", "config.performance (memory check)"]
        );
        assert_eq!(
            features("  sync:\n    mode: native", ""),
            ["sync.mode: native (in-app sync probe)"]
        );
        assert_eq!(features("  framework: flutter", ""), ["framework: flutter"]);
        assert_eq!(
            features("  framework: react_native", ""),
            ["framework: react_native"]
        );
    }

    #[test]
    fn experimental_back_key_only_on_ios() {
        let back = "    - pressKey: { key: back }\n    - pressKey: { key: back }\n";
        assert!(features("  platform: android", back).is_empty());
        assert_eq!(features("  platform: ios", back), ["pressKey: back on iOS"]);
    }

    #[test]
    fn experimental_wifi_runner_nested_or_flat() {
        for settings in [
            "  settings:\n    ios:\n      allowWifiRunner: true",
            "  settings:\n    ios.allowWifiRunner: \"1\"",
        ] {
            assert_eq!(features(settings, ""), ["ios.allowWifiRunner"]);
        }
        assert!(features("  settings:\n    ios:\n      allowWifiRunner: false", "").is_empty());
    }

    #[test]
    fn experimental_firefox() {
        assert_eq!(
            features("  platform: web\n  web:\n    browser: firefox", ""),
            ["web.browser: firefox"]
        );
        assert!(features("  platform: web\n  web:\n    browser: chromium", "").is_empty());
    }
}
