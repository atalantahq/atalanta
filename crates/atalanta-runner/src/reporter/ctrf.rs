// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! CTRF 0.3.0: a single `<artifacts>/ctrf-report.json` describing the whole
//! suite (https://ctrf.io), checked against its published JSON schema.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use atalanta_common::{AtalantaError, Result, SuiteResult, TestResult, TestStatus};
use chrono::Utc;
use serde_json::{json, Value};

use super::junit::build_failure_body;

/// Write a CTRF 0.3.0 report for `result` to `path`.
pub fn write_ctrf(result: &SuiteResult, path: &str) -> Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AtalantaError::io("failed to create report directory", e))?;
    }

    let stop = now_ms();
    let start = stop.saturating_sub(result.duration.as_millis() as u64);

    let mut tests = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    let mut flaky = 0usize;
    let mut test_start = start;
    for t in &result.tests {
        let test_stop = test_start.saturating_add(t.duration.as_millis() as u64);
        tests.push(test_doc(t, test_start, test_stop));
        match t.status {
            TestStatus::Passed => passed += 1,
            TestStatus::Retried => {
                passed += 1;
                flaky += 1;
            }
            TestStatus::Failed => failed += 1,
            TestStatus::Skipped => skipped += 1,
        }
        test_start = test_stop;
    }

    let doc = json!({
        "reportFormat": "CTRF",
        "specVersion": "0.3.0",
        "generatedBy": "atalanta",
        "timestamp": Utc::now().to_rfc3339(),
        "results": {
            "tool": {
                "name": "atalanta",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "summary": {
                "tests": result.tests.len(),
                "passed": passed,
                "failed": failed,
                "skipped": skipped,
                "pending": 0,
                "other": 0,
                "start": start,
                "stop": stop,
                "duration": result.duration.as_millis(),
                "flaky": flaky,
            },
            "tests": tests,
        },
    });

    let bytes = serde_json::to_vec_pretty(&doc).unwrap_or_default();
    atalanta_common::fsutil::write_atomic(Path::new(path), &bytes)
        .map_err(|e| AtalantaError::io(format!("failed to write CTRF report at {path}"), e))
}

fn test_doc(t: &TestResult, start: u64, stop: u64) -> Value {
    let status = match t.status {
        TestStatus::Passed | TestStatus::Retried => "passed",
        TestStatus::Failed => "failed",
        TestStatus::Skipped => "skipped",
    };
    let mut test = json!({
        "name": t.test_name,
        "status": status,
        "duration": t.duration.as_millis(),
        "start": start,
        "stop": stop,
    });
    if let Some(src) = &t.source {
        if !src.file.is_empty() {
            test["filePath"] = json!(src.file);
            test["line"] = json!(src.line);
            let stem = Path::new(&src.file)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
            if let Some(stem) = stem {
                // The schema wants at least one item.
                test["suite"] = json!(vec![stem]);
            }
        }
    }
    if t.status == TestStatus::Failed {
        if let Some(msg) = &t.error_message {
            test["message"] = json!(msg);
        }
        test["trace"] = json!(build_failure_body(t));
    }
    if !t.tags.is_empty() {
        test["tags"] = json!(t.tags);
    }
    test["retries"] = json!(t.retries);
    if t.status == TestStatus::Retried {
        test["flaky"] = json!(true);
    }
    test
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn suite(tests: Vec<TestResult>) -> SuiteResult {
        SuiteResult {
            total: tests.len(),
            passed: 0,
            failed: 0,
            skipped: 0,
            retried: 0,
            duration: Duration::from_secs(1),
            tests,
            shard_index: None,
            shard_total: None,
        }
    }

    fn render(tests: Vec<TestResult>) -> Value {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "vel-ctrf-{}-{}.json",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        write_ctrf(&suite(tests), path.to_str().unwrap()).unwrap();
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn ctrf_report_constants_and_summary() {
        let mut failed =
            TestResult::failed("login", "expected 200".into(), Duration::from_millis(100));
        failed.source = Some(atalanta_common::SourcePos::new("tests/app.yaml", 5, 1));
        failed.steps.push(atalanta_common::StepResult {
            step_index: 1,
            action_name: "openScreen".into(),
            status: atalanta_common::StepStatus::Failed,
            duration: Duration::ZERO,
            screenshot: None,
            error_message: Some("expected 200".into()),
            resource_delta: None,
            settle_ms: None,
            source: None,
        });
        let mut retried =
            TestResult::failed("checkout", "timeout".into(), Duration::from_millis(200));
        retried.status = TestStatus::Retried;
        retried.retries = 1;
        let skipped = TestResult::skipped("later", "depends on login");
        let passed = TestResult {
            status: TestStatus::Passed,
            ..TestResult::failed("home", String::new(), Duration::from_millis(50))
        };
        let doc = render(vec![passed.clone(), failed, skipped, retried]);

        assert_eq!(doc["reportFormat"], "CTRF");
        assert_eq!(doc["specVersion"], "0.3.0");
        assert_eq!(doc["generatedBy"], "atalanta");
        assert!(doc["timestamp"].as_str().is_some());

        let summary = &doc["results"]["summary"];
        assert_eq!(summary["tests"], 4);
        assert_eq!(summary["passed"], 2);
        assert_eq!(summary["failed"], 1);
        assert_eq!(summary["skipped"], 1);
        assert_eq!(summary["pending"], 0);
        assert_eq!(summary["other"], 0);
        assert_eq!(summary["flaky"], 1);
        assert!(summary["start"].is_u64());
        assert!(summary["stop"].is_u64());
        assert!(summary["duration"].is_u64());
        let start = summary["start"].as_u64().unwrap();
        let stop = summary["stop"].as_u64().unwrap();
        assert!(stop >= start);

        let by = |n: &str| {
            doc["results"]["tests"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == n)
                .unwrap()
                .clone()
        };
        assert_eq!(by("login")["status"], "failed");
        assert_eq!(by("home")["status"], "passed");
        assert_eq!(by("checkout")["status"], "passed");
        assert_eq!(by("checkout")["flaky"], true);
        assert_eq!(by("checkout")["retries"], 1);
        assert_eq!(by("later")["status"], "skipped");
        // `message` only on the failed test.
        assert_eq!(by("login")["message"], "expected 200");
        assert!(by("home")["message"].is_null());
        assert!(by("checkout")["message"].is_null());
        assert!(by("later")["message"].is_null());
        // `trace` on the failed test.
        assert!(by("login")["trace"].as_str().is_some());
        assert!(by("login")["trace"].as_str().unwrap().contains("Step"));
        assert!(by("checkout")["trace"].is_null());
        // source fields on the test that has one.
        assert_eq!(by("login")["filePath"], "tests/app.yaml");
        assert_eq!(by("login")["line"], 5);
        assert_eq!(by("login")["suite"], json!(vec!["app"]));
    }

    #[test]
    fn every_test_and_summary_key_is_present() {
        let doc = render(vec![
            TestResult::failed("a", "x".into(), Duration::from_millis(10)),
            TestResult {
                status: TestStatus::Passed,
                ..TestResult::failed("b", String::new(), Duration::from_millis(20))
            },
            TestResult::skipped("c", "why"),
        ]);
        let summary = &doc["results"]["summary"];
        for key in [
            "tests", "passed", "failed", "skipped", "pending", "other", "start", "stop",
        ] {
            assert!(
                summary[key].is_u64(),
                "{key} missing or not an integer: {summary}"
            );
        }
        for t in doc["results"]["tests"].as_array().unwrap() {
            assert!(t["name"].is_string());
            assert!(t["status"].is_string());
            assert!(
                t["duration"].is_u64(),
                "{} has no integer duration",
                t["name"]
            );
        }
    }

    #[test]
    fn test_without_source_has_no_suite_or_filepath() {
        let doc = render(vec![TestResult::failed("a", "x".into(), Duration::ZERO)]);
        let t = &doc["results"]["tests"][0];
        assert!(!t.as_object().unwrap().contains_key("suite"));
        assert!(!t.as_object().unwrap().contains_key("filePath"));
        assert!(!t.as_object().unwrap().contains_key("line"));
    }

    #[test]
    fn suite_takes_the_file_stem() {
        let mut t = TestResult::failed("a", "x".into(), Duration::ZERO);
        t.source = Some(atalanta_common::SourcePos::new(
            "tests/ios/login.yaml",
            3,
            1,
        ));
        let doc = render(vec![t]);
        assert_eq!(doc["results"]["tests"][0]["suite"], json!(vec!["login"]));
    }
}
