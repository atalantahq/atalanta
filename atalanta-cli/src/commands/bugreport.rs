// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! `atalanta bugreport`: packs a results directory, doctor output and suites
//! into one local zip for a GitHub issue. Nothing is sent over the network.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use atalanta_common::AtalantaError;
use atalanta_doctor::Options;
use chrono::Utc;
use clap::Args;
use serde_yaml::Value;
use zip::{write::FileOptions, CompressionMethod};

use crate::commands::usage;

const MAX_FILE_BYTES: u64 = 25 * 1024 * 1024;
const VIDEO_EXTENSIONS: &[&str] = &[".mp4", ".webm", ".mov", ".h264"];

#[derive(Args)]
pub struct BugreportArgs {
    /// Results directory from `atalanta run` [default: ./atalanta-results]
    results_dir: Option<PathBuf>,

    /// Suite file or folder to include (may be repeated; a folder adds every
    /// .yaml/.yml under it). `env:` values are replaced with "<removed>".
    #[arg(long)]
    suite: Vec<PathBuf>,

    /// Include video files (.mp4, .webm, .mov, .h264) from the results dir
    #[arg(long)]
    video: bool,

    /// Write the zip here [default: atalanta-bugreport-<UTC>.zip in cwd]
    #[arg(long)]
    out: Option<PathBuf>,

    /// Also print a new-issue URL (never opens it)
    #[arg(long)]
    issue: bool,

    /// Skip `atalanta doctor` and its doctor.json
    #[arg(long)]
    no_doctor: bool,
}

#[derive(Default)]
struct Packed {
    entries: Vec<(String, u64)>,
    skipped: Vec<(String, String)>,
}

pub async fn execute(args: BugreportArgs) -> anyhow::Result<i32> {
    let results_dir = match &args.results_dir {
        Some(p) if !p.is_dir() => return Err(usage(format!("{}: no such directory", p.display()))),
        Some(p) => p.clone(),
        None => PathBuf::from("atalanta-results"),
    };
    let out_path = args.out.clone().unwrap_or_else(|| {
        PathBuf::from(format!(
            "atalanta-bugreport-{}.zip",
            Utc::now().format("%Y%m%d-%H%M%S")
        ))
    });
    if out_path.exists() {
        return Err(usage(format!(
            "--out {} already exists: remove it or pick another path",
            out_path.display()
        )));
    }
    let mut suites = Vec::new();
    for s in &args.suite {
        suites.extend(collect_suite_files(s)?);
    }
    if !results_dir.is_dir() {
        println!("no results folder at {}", results_dir.display());
    }

    let temp_path = out_path.with_extension("zip.tmp");
    let packed = match build_zip(&temp_path, &results_dir, &suites, &args).await {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_file(&temp_path);
            return Err(e);
        }
    };
    if let Err(e) = fs::rename(&temp_path, &out_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(AtalantaError::io("renaming the bugreport zip", e).into());
    }

    let count = |prefix: &str| {
        packed
            .entries
            .iter()
            .filter(|(p, _)| p.starts_with(prefix))
            .count()
    };
    let size = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    println!(
        "{} results files, {} suites{}",
        count("results/"),
        count("suites/"),
        if args.no_doctor { "" } else { ", doctor.json" }
    );
    for (path, reason) in &packed.skipped {
        println!("  skipped {path}: {reason}");
    }
    println!("Wrote {} ({size} bytes)", out_path.display());
    println!("Nothing was uploaded. Look inside before you attach it to an issue.");
    if args.issue {
        let version = env!("CARGO_PKG_VERSION");
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        let title = format!("atalanta {version} on {os}/{arch}: ");
        let body = format!(
            "Atalanta {version} on {os}/{arch}.\n\nWhat happened:\n\n(attach the atalanta-bugreport zip)\n"
        );
        println!("New issue: {}", issue_url(&title, &body));
    }
    Ok(0)
}

async fn build_zip(
    temp_path: &Path,
    results_dir: &Path,
    suites: &[PathBuf],
    args: &BugreportArgs,
) -> anyhow::Result<Packed> {
    let file = fs::File::create(temp_path)
        .map_err(|e| AtalantaError::io("creating the bugreport zip", e))?;
    let mut zip = zip::ZipWriter::new(file);
    let options: FileOptions<'_, '_, ()> =
        FileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut packed = Packed::default();
    let home = atalanta_common::host::home_dir()
        .to_string_lossy()
        .into_owned();
    let mut add = |zip: &mut zip::ZipWriter<fs::File>, name: String, data: &[u8]| {
        let data = match std::str::from_utf8(data) {
            Ok(text) if home.len() > 1 && text.contains(home.as_str()) => {
                std::borrow::Cow::Owned(text.replace(home.as_str(), "~").into_bytes())
            }
            _ => std::borrow::Cow::Borrowed(data),
        };
        zip.start_file(name.as_str(), options)?;
        zip.write_all(&data)?;
        packed.entries.push((name, data.len() as u64));
        anyhow::Ok(())
    };

    add(
        &mut zip,
        "system.json".into(),
        serde_json::to_string_pretty(&system_info())?.as_bytes(),
    )?;
    if !args.no_doctor {
        let report = atalanta_doctor::run_checks(&Options::default()).await;
        add(
            &mut zip,
            "doctor.json".into(),
            &serde_json::to_vec_pretty(&report)?,
        )?;
    }

    let mut skipped = Vec::new();
    if results_dir.is_dir() {
        let mut kept = Vec::new();
        walk_results(
            results_dir,
            results_dir,
            args.video,
            &mut kept,
            &mut skipped,
        )?;
        kept.sort();
        for rel in kept {
            let data = fs::read(results_dir.join(&rel))
                .map_err(|e| AtalantaError::io("reading a results file", e))?;
            add(&mut zip, format!("results/{}", zip_path(&rel)), &data)?;
        }
    }

    let mut names = HashSet::new();
    for suite in suites {
        let file_name = suite.file_name().unwrap_or_default().to_string_lossy();
        let mut name = format!("suites/{file_name}");
        // Two suites from different folders can share a file name.
        let mut n = 2;
        while !names.insert(name.clone()) {
            name = format!("suites/{n}-{file_name}");
            n += 1;
        }
        match redact_suite(suite) {
            Ok(text) => add(&mut zip, name, text.as_bytes())?,
            Err(e) => skipped.push((name, format!("not valid YAML: {e}"))),
        }
    }

    let mut manifest = String::from("section,path,size\n");
    for (path, size) in &packed.entries {
        manifest.push_str(&format!("entry,{path},{size}\n"));
    }
    for (path, reason) in &skipped {
        manifest.push_str(&format!("skipped,{path},{reason}\n"));
    }
    manifest.push_str("This zip was written locally: nothing was uploaded or sent anywhere.\n");
    zip.start_file("MANIFEST.txt", options)?;
    zip.write_all(manifest.as_bytes())?;
    zip.finish()
        .map_err(|e| AtalantaError::io("writing the bugreport zip", e))?;
    packed.skipped = skipped;
    Ok(packed)
}

fn system_info() -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "command": std::env::args().collect::<Vec<_>>().join(" "),
        "timestamp": Utc::now().to_rfc3339(),
    })
}

fn walk_results(
    dir: &Path,
    base: &Path,
    video: bool,
    kept: &mut Vec<PathBuf>,
    skipped: &mut Vec<(String, String)>,
) -> anyhow::Result<()> {
    for entry in
        fs::read_dir(dir).map_err(|e| AtalantaError::io("reading the results folder", e))?
    {
        let entry = entry.map_err(|e| AtalantaError::io("reading the results folder", e))?;
        let path = entry.path();
        let ft = entry
            .file_type()
            .map_err(|e| AtalantaError::io("reading the results folder", e))?;
        if ft.is_dir() {
            walk_results(&path, base, video, kept, skipped)?;
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let rel = path.strip_prefix(base).unwrap_or(&path).to_path_buf();
        let lower = rel.to_string_lossy().to_lowercase();
        let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let reason = if is_env_file(&path) {
            Some("env file, never included".to_string())
        } else if lower.ends_with(".lock") {
            Some("lock file".to_string())
        } else if !video && VIDEO_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
            Some("video file (pass --video to include)".to_string())
        } else if len > MAX_FILE_BYTES {
            Some(format!("over 25 MB ({len} bytes)"))
        } else {
            None
        };
        match reason {
            Some(r) => skipped.push((format!("results/{}", zip_path(&rel)), r)),
            None => kept.push(rel),
        }
    }
    Ok(())
}

fn zip_path(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn is_env_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == ".env" || n.ends_with(".env"))
}

fn collect_suite_files(path: &Path) -> anyhow::Result<Vec<PathBuf>> {
    if !path.exists() {
        return Err(usage(format!("{}: no such file or folder", path.display())));
    }
    if path.is_file() {
        return Ok(if is_env_file(path) {
            Vec::new()
        } else {
            vec![path.to_path_buf()]
        });
    }
    let mut out = Vec::new();
    walk_suite_folder(path, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk_suite_folder(dir: &Path, out: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    for entry in fs::read_dir(dir).map_err(|e| AtalantaError::io("reading a suite folder", e))? {
        let path = entry
            .map_err(|e| AtalantaError::io("reading a suite folder", e))?
            .path();
        if path.is_dir() {
            walk_suite_folder(&path, out)?;
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        ) {
            out.push(path);
        }
    }
    Ok(())
}

fn redact_suite(path: &Path) -> anyhow::Result<String> {
    let text =
        fs::read_to_string(path).map_err(|e| AtalantaError::io("reading a suite file", e))?;
    let mut doc: Value = serde_yaml::from_str(&text)?;
    redact_env_values(&mut doc);
    Ok(serde_yaml::to_string(&doc)?)
}

fn redact_env_values(doc: &mut Value) {
    match doc {
        Value::Mapping(m) => {
            for (k, v) in m.iter_mut() {
                match (k.as_str(), v) {
                    (Some("env"), Value::Mapping(env)) => {
                        for val in env.values_mut() {
                            *val = Value::String("<removed>".into());
                        }
                    }
                    (_, v) => redact_env_values(v),
                }
            }
        }
        Value::Sequence(seq) => seq.iter_mut().for_each(redact_env_values),
        _ => {}
    }
}

fn issue_url(title: &str, body: &str) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    format!(
        "https://github.com/atalantahq/atalanta/issues/new?title={}&body={}",
        enc(title),
        enc(body)
    )
}
