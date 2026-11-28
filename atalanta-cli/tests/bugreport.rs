// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! `atalanta bugreport`: zip layout, redaction, skipping and error cases.

use std::env;
use std::fs;
use std::io::Read;
use std::path::PathBuf;

use zip::read::ZipArchive;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_atalanta"))
}

fn run(args: &[&str]) -> std::process::Output {
    let mut cmd = std::process::Command::new(bin());
    cmd.current_dir(std::env::temp_dir());
    cmd.args(args);
    cmd.output().unwrap()
}

use std::sync::atomic::{AtomicU64, Ordering};
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn make_tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "bugreport-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&d).unwrap();
    d
}

fn zip_entries(path: &PathBuf) -> Vec<String> {
    let f = fs::File::open(path).unwrap();
    let mut za = ZipArchive::new(f).unwrap();
    (0..za.len())
        .map(|i| za.by_index(i).unwrap().name().unwrap().to_string())
        .collect()
}

#[test]
fn d1_results_zip_entries() {
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(results.join("traces/x")).unwrap();
    fs::write(results.join("results.json"), "{}").unwrap();
    fs::write(results.join("failures.md"), "boom").unwrap();
    fs::write(results.join("traces/x/steps.json"), "[{}]").unwrap();
    fs::write(results.join("video.mp4"), b"video").unwrap();
    // sparse-ish big file > 25 MB
    let big = results.join("big.bin");
    let f = fs::File::create(&big).unwrap();
    f.set_len(26 * 1024 * 1024).unwrap();
    drop(f);

    let zip = dir.join("out.zip");
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--out",
        zip.to_str().unwrap(),
        results.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let entries = zip_entries(&zip);
    assert!(entries.contains(&"system.json".to_string()));
    assert!(!entries.contains(&"doctor.json".to_string()));
    assert!(entries.contains(&"results/results.json".to_string()));
    assert!(entries.contains(&"results/failures.md".to_string()));
    assert!(entries.contains(&"results/traces/x/steps.json".to_string()));
    assert!(!entries.contains(&"results/video.mp4".to_string()));
    assert!(!entries.contains(&"results/big.bin".to_string()));
    assert!(entries.contains(&"MANIFEST.txt".to_string()));

    let manifest = manifest_text(&zip);
    assert!(
        manifest.contains("results/video.mp4"),
        "video skipped: {manifest}"
    );
    assert!(
        manifest.contains("results/big.bin"),
        "big file skipped: {manifest}"
    );
    assert!(
        manifest.contains("over 25 MB"),
        "big file reason: {manifest}"
    );
    assert!(manifest.contains("video file"), "video reason: {manifest}");
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("Nothing was uploaded"), "disclaimer: {out}");
}

#[test]
fn env_files_are_left_out_and_suite_names_kept_apart() {
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(&results).unwrap();
    fs::write(results.join(".env"), "TOKEN=abc").unwrap();
    fs::write(results.join("ci.env"), "TOKEN=abc").unwrap();
    for sub in ["one", "two"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
        fs::write(dir.join(sub).join("login.yaml"), "name: x\n").unwrap();
    }

    let zip = dir.join("out.zip");
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--suite",
        dir.join("one").to_str().unwrap(),
        "--suite",
        dir.join("two").to_str().unwrap(),
        "--out",
        zip.to_str().unwrap(),
        results.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let entries = zip_entries(&zip);
    assert!(!entries.iter().any(|e| e.ends_with(".env")), "{entries:?}");
    assert!(entries.contains(&"suites/login.yaml".to_string()));
    assert!(entries.contains(&"suites/2-login.yaml".to_string()));
}

#[test]
fn the_home_folder_becomes_a_tilde() {
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(&results).unwrap();
    let home = "/Users/someone-private";
    fs::write(
        results.join("failures.md"),
        format!("{home}/app/login.yaml failed"),
    )
    .unwrap();

    let zip = dir.join("out.zip");
    let o = std::process::Command::new(bin())
        .current_dir(&dir)
        .env("HOME", home)
        .args(["bugreport", "--no-doctor", "--out"])
        .arg(&zip)
        .arg(&results)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(
        read_zip_entry(&zip, "results/failures.md"),
        "~/app/login.yaml failed"
    );
}

#[test]
fn d2_video_included_with_flag() {
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(&results).unwrap();
    fs::write(results.join("video.mp4"), b"video").unwrap();

    let zip = dir.join("out.zip");
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--video",
        "--out",
        zip.to_str().unwrap(),
        results.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let entries = zip_entries(&zip);
    assert!(entries.contains(&"results/video.mp4".to_string()));
}

#[test]
fn d3_suite_env_redaction() {
    let dir = make_tmp();
    let suites = dir.join("suites");
    fs::create_dir_all(&suites).unwrap();
    fs::write(
        suites.join("a.yaml"),
        "config:\n  env:\n    X: y\nenv:\n  API_KEY: s3cr3t\n",
    )
    .unwrap();

    let zip = dir.join("out.zip");
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--suite",
        suites.join("a.yaml").to_str().unwrap(),
        "--out",
        zip.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let suite_text = read_zip_entry(&zip, "suites/a.yaml");
    assert!(
        !suite_text.contains("s3cr3t"),
        "API_KEY redacted: {suite_text}"
    );
    assert!(
        !suite_text.contains(": y"),
        "nested env value redacted: {suite_text}"
    );
    assert!(
        suite_text.contains("<removed>"),
        "<removed> present: {suite_text}"
    );
}

#[test]
fn d4_errors() {
    // missing explicit RESULTS_DIR -> exit 2
    let missing = "/nonexistent-dir-xyz";
    let o = run(&["bugreport", "--no-doctor", missing]);
    assert!(!o.status.success());
    assert_eq!(o.status.code().unwrap(), 2);

    // existing --out -> exit 2
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(&results).unwrap();
    fs::write(results.join("results.json"), "{}").unwrap();
    let existing = dir.join("already.zip");
    fs::write(&existing, "x").unwrap();
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--out",
        existing.to_str().unwrap(),
        results.to_str().unwrap(),
    ]);
    assert!(!o.status.success());
    assert_eq!(o.status.code().unwrap(), 2);
}

#[test]
fn d5_issue_url() {
    let dir = make_tmp();
    let results = dir.join("atalanta-results");
    fs::create_dir_all(&results).unwrap();
    fs::write(results.join("results.json"), "{}").unwrap();

    let zip = dir.join("out.zip");
    let o = run(&[
        "bugreport",
        "--no-doctor",
        "--issue",
        "--out",
        zip.to_str().unwrap(),
        results.to_str().unwrap(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout);
    let url = out
        .lines()
        .find(|l| l.starts_with("New issue:"))
        .map(|l| l.strip_prefix("New issue: ").unwrap())
        .unwrap();
    assert!(
        url.starts_with("https://github.com/atalantahq/atalanta/issues/new?"),
        "url: {url}"
    );
    assert!(url.contains("%2F"), "url-encoded body: {url}");
}

fn manifest_text(zip: &PathBuf) -> String {
    let f = fs::File::open(zip).unwrap();
    let mut za = ZipArchive::new(f).unwrap();
    let mut e = za.by_name("MANIFEST.txt").unwrap();
    let mut s = String::new();
    e.read_to_string(&mut s).unwrap();
    s
}

fn read_zip_entry(zip: &PathBuf, name: &str) -> String {
    let f = fs::File::open(zip).unwrap();
    let mut za = ZipArchive::new(f).unwrap();
    let mut e = za.by_name(name).unwrap();
    let mut s = String::new();
    e.read_to_string(&mut s).unwrap();
    s
}
