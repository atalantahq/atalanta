// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! SARIF 2.1.0 for the accessibility audit: the findings in the tests'
//! warnings (`config.accessibility.audit`), one result each. Written even
//! when there are none.

use std::path::Path;

use atalanta_common::a11y::{self, Severity};
use atalanta_common::{AtalantaError, Result, SuiteResult};
use serde_json::{json, Value};

/// Write a SARIF 2.1.0 report for `result` to `path`.
pub fn write_sarif(result: &SuiteResult, path: &str) -> Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AtalantaError::io("failed to create report directory", e))?;
    }

    let mut rules: Vec<&'static str> = Vec::new();
    let mut results = Vec::new();
    for t in &result.tests {
        for f in t.warnings.iter().filter_map(|w| a11y::parse_line(w)) {
            let index = rules.iter().position(|r| *r == f.rule).unwrap_or_else(|| {
                rules.push(f.rule);
                rules.len() - 1
            });
            let mut doc = json!({
                "ruleId": f.rule,
                "ruleIndex": index,
                "level": level(f.severity),
                "message": { "text": f.text },
                "properties": { "test": t.test_name, "wcag": f.wcag },
            });
            if let Some(src) = t.source.as_ref().filter(|s| !s.file.is_empty()) {
                doc["locations"] = json!([{
                    "physicalLocation": {
                        "artifactLocation": { "uri": src.file },
                        "region": { "startLine": src.line.max(1) },
                    }
                }]);
            }
            results.push(doc);
        }
    }
    let rules: Vec<Value> = rules.into_iter().map(rule_doc).collect();

    let doc = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "atalanta",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/atalantahq/atalanta",
                    "rules": rules,
                }
            },
            "results": results,
        }],
    });

    let bytes = serde_json::to_vec_pretty(&doc).unwrap_or_default();
    atalanta_common::fsutil::write_atomic(Path::new(path), &bytes)
        .map_err(|e| AtalantaError::io(format!("failed to write SARIF report at {path}"), e))
}

fn rule_doc(id: &str) -> Value {
    let severity = a11y::RULES
        .iter()
        .find(|(r, _)| *r == id)
        .map_or(Severity::Warning, |(_, s)| *s);
    let tags: Vec<String> = std::iter::once("accessibility".to_string())
        .chain(a11y::wcag(id).iter().map(|c| format!("wcag-{c}")))
        .collect();
    json!({
        "id": id,
        "shortDescription": { "text": id },
        "defaultConfiguration": { "level": level(severity) },
        "properties": { "tags": tags },
    })
}

fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atalanta_common::{SourcePos, TestResult};
    use std::time::Duration;

    fn suite(tests: Vec<TestResult>) -> SuiteResult {
        SuiteResult {
            total: tests.len(),
            passed: 0,
            failed: 0,
            skipped: 0,
            retried: 0,
            duration: Duration::ZERO,
            tests,
            shard_index: None,
            shard_total: None,
        }
    }

    fn test_with(source: Option<SourcePos>, warnings: Vec<String>) -> TestResult {
        TestResult {
            test_name: "t".into(),
            status: atalanta_common::TestStatus::Passed,
            duration: Duration::ZERO,
            steps: Vec::new(),
            retries: 0,
            error_message: None,
            screenshots: Vec::new(),
            resource_peak: None,
            warnings,
            infrastructure_failure: false,
            failed_attempts: Vec::new(),
            source,
            trace: None,
            device: None,
            quarantined: None,
            from_cache: false,
            tags: Vec::new(),
            internal_error: false,
            verification: Vec::new(),
            attachments: Vec::new(),
        }
    }

    fn render(tests: Vec<TestResult>) -> Value {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "vel-sarif-{}-{}.json",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        write_sarif(&suite(tests), path.to_str().unwrap()).unwrap();
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn sarif_report_shape() {
        let warned = test_with(
            Some(SourcePos::new("tests/app.yaml", 12, 1)),
            vec![
                "accessibility: warning target-size: Button \"Info\" at 100,0 30x30: below 44x44 pt. Fix: make it at least 44x44 pt (WCAG 2.5.8)".into(),
                "accessibility: error name-missing: Button \"Submit\" at 200,0 60x44: an interactive element has no name. Fix: set an accessibilityLabel (WCAG 4.1.2)".into(),
                // unrelated warning: not an a11y finding.
                "healed selector".into(),
            ],
        );
        let clean = test_with(None, Vec::new());
        let doc = render(vec![warned, clean]);

        assert_eq!(doc["version"], "2.1.0");
        assert!(doc["$schema"].as_str().unwrap().contains("sarif"));
        let run = &doc["runs"][0];
        let driver = &run["tool"]["driver"];
        assert_eq!(driver["name"], "atalanta");
        assert_eq!(driver["version"], env!("CARGO_PKG_VERSION"));
        assert!(driver["informationUri"].is_string());

        let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0]["id"], "target-size");
        assert_eq!(rules[1]["id"], "name-missing");
        assert_eq!(rules[0]["defaultConfiguration"]["level"], "warning");
        assert_eq!(rules[1]["defaultConfiguration"]["level"], "error");
        assert_eq!(
            rules[0]["properties"]["tags"],
            json!(["accessibility", "wcag-2.5.8"])
        );
        assert_eq!(
            rules[1]["properties"]["tags"],
            json!(["accessibility", "wcag-4.1.2"])
        );

        let results = run["results"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["ruleId"], "target-size");
        assert_eq!(results[0]["ruleIndex"], 0);
        assert_eq!(results[0]["level"], "warning");
        assert_eq!(results[1]["ruleId"], "name-missing");
        assert_eq!(results[1]["ruleIndex"], 1);
        assert_eq!(results[1]["level"], "error");
        assert!(results[0]["message"]["text"].is_string());
        assert_eq!(results[0]["properties"]["test"], "t");
        assert_eq!(results[0]["properties"]["wcag"], json!(["2.5.8"]));

        let loc = &results[0]["locations"][0];
        assert_eq!(
            loc["physicalLocation"]["artifactLocation"]["uri"],
            "tests/app.yaml"
        );
        assert_eq!(loc["physicalLocation"]["region"]["startLine"], 12);
    }

    #[test]
    fn no_findings_writes_empty_results_and_rules() {
        let doc = render(vec![test_with(None, Vec::new())]);
        let run = &doc["runs"][0];
        assert_eq!(run["tool"]["driver"]["rules"].as_array().unwrap().len(), 0);
        assert_eq!(run["results"].as_array().unwrap().len(), 0);
        assert_eq!(doc["version"], "2.1.0");
    }

    #[test]
    fn test_without_source_has_no_locations_key() {
        let warned = test_with(None, vec!["accessibility: warning target-size: Button \"x\" at 0,0 20x20: below 44x44 pt. Fix: make it at least 44x44 pt (WCAG 2.5.8)".into()]);
        let doc = render(vec![warned]);
        let results = &doc["runs"][0]["results"].as_array().unwrap();
        assert!(!results[0].as_object().unwrap().contains_key("locations"));
    }

    #[test]
    fn repeated_text_in_one_test_is_not_deduped() {
        let w: String = "accessibility: warning target-size: Button \"x\" at 0,0 20x20: below 44x44 pt. Fix: make it at least 44x44 pt (WCAG 2.5.8)".into();
        let doc = render(vec![test_with(None, vec![w.clone(), w])]);
        let results = &doc["runs"][0]["results"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(
            doc["runs"][0]["tool"]["driver"]["rules"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}
