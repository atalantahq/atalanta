// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! `atalanta heal`: review the selectors that self-healing fixed during
//! passing tests, and accept them into the suite or discard them.
//!
//! A heal makes a test pass, but must not stay invisible: this lists each
//! one in the suite's own selector form (`text: "Log in"` → `text: "Sign
//! in"`) and `--accept` rewrites the YAML in place, keeping comments and
//! layout, after checking the result still parses.

use atalanta_core::healing::HealedMapping;
use clap::Args;
use colored::Colorize;

/// The healed-selector log written by the last run.
pub(crate) const HEALED_FILE: &str = ".atalanta/healed-selectors.json";

#[derive(Args)]
pub struct HealArgs {
    /// Suite YAML the heals belong to
    #[arg(short, long, default_value = "atalanta.yaml")]
    config: String,

    /// Write the proposed selectors into the suite
    #[arg(long, conflicts_with_all = ["discard", "reject"])]
    accept: bool,

    /// Drop the pending heals without changing the suite
    #[arg(long, conflicts_with = "reject")]
    discard: bool,

    /// Drop one pending heal and never propose it again: its number in
    /// the listing (1, 2, …) or its original selector (`text="Log in"` or
    /// `text: "Log in"`); `all` rejects every pending heal. The (selector,
    /// heal) pair goes into `.atalanta/heal-rejected.json`, where runs from
    /// this directory read it
    #[arg(long, value_name = "N|SELECTOR|all")]
    reject: Option<String>,

    /// Healed-selector log written by the last run
    #[arg(long, default_value = HEALED_FILE)]
    file: String,
}

pub fn execute(args: HealArgs) -> anyhow::Result<i32> {
    let mappings: Vec<HealedMapping> = match std::fs::read_to_string(&args.file) {
        Ok(text) => serde_json::from_str(&text)?,
        Err(_) => {
            println!(
                "{} No healed selectors to review ({} not found)",
                "=>".cyan().bold(),
                args.file
            );
            return Ok(0);
        }
    };
    if let Some(which) = &args.reject {
        // Where the healer reads it (m6: it was written beside `--file`,
        // which the healer never looks at).
        return reject(&args.file, mappings, which, &rejected_path());
    }
    if args.discard {
        std::fs::remove_file(&args.file)?;
        println!(
            "{} Discarded {} healed selector(s)",
            "=>".cyan().bold(),
            mappings.len()
        );
        return Ok(0);
    }

    let yaml =
        std::fs::read_to_string(&args.config).map_err(|e| usage_err!("{}: {e}", args.config))?;
    // Only the lines of steps are edited: a flow `id:`, a test name or any
    // other `key: value` equal to the old value stays as it is (VEL-032).
    let in_steps = step_lines(&yaml)?;
    let (yaml, listing, applied, manual) = apply_heals(&yaml, &in_steps, &mappings);
    for line in listing {
        println!("{line}");
    }

    if !args.accept {
        println!(
            "\n{} {applied} can be applied, {manual} need a manual edit. \
             Run with --accept to write them, --discard to drop them, or --reject <N> to drop \
             one for good.",
            "=>".cyan().bold()
        );
        return Ok(0);
    }
    if applied == 0 {
        println!("{} Nothing to write", "=>".cyan().bold());
        return Ok(0);
    }
    check_rewritten(&yaml)?;
    std::fs::write(&args.config, yaml)?;
    std::fs::remove_file(&args.file)?;
    println!(
        "{} Wrote {applied} healed selector(s) to {}",
        "=>".cyan().bold(),
        args.config
    );
    Ok(0)
}

/// The denylist, at the one path the healer reads
/// (`atalanta_core::healing::REJECTED_FILE`, relative to where runs start).
fn rejected_path() -> std::path::PathBuf {
    std::path::PathBuf::from(atalanta_core::healing::REJECTED_FILE)
}

/// `--reject <which>`: move the named heals from the log at `file` to the
/// denylist at `denylist`; the others stay pending.
fn reject(
    file: &str,
    mappings: Vec<HealedMapping>,
    which: &str,
    denylist: &std::path::Path,
) -> anyhow::Result<i32> {
    let pairs = pick(&mappings, which)?;
    let (gone, kept): (Vec<HealedMapping>, Vec<HealedMapping>) = mappings
        .into_iter()
        .partition(|m| pairs.contains(&(m.original_selector.clone(), m.healed_selector.clone())));
    let added = atalanta_core::healing::reject_heals(denylist, &gone)?;
    if kept.is_empty() {
        std::fs::remove_file(file)?;
    } else {
        std::fs::write(file, serde_json::to_string_pretty(&kept)?)?;
    }
    for (from, to) in &pairs {
        println!("  {} {from} → {to}", "✗".red());
    }
    println!(
        "{} Rejected {} healed selector(s) ({added} new in {}); they won't be proposed again. \
         {} still pending",
        "=>".cyan().bold(),
        pairs.len(),
        denylist.display(),
        kept.len()
    );
    Ok(0)
}

/// The pending heals once each, in log order: the listing's numbering.
fn unique(mappings: &[HealedMapping]) -> Vec<&HealedMapping> {
    let mut seen = std::collections::HashSet::new();
    mappings
        .iter()
        .filter(|m| seen.insert((m.original_selector.clone(), m.healed_selector.clone())))
        .collect()
}

/// Every unique heal applied to `yaml` (step lines only): the rewritten
/// YAML, the listing `atalanta heal` prints, and the applied and manual
/// counts.
fn apply_heals(
    yaml: &str,
    in_steps: &[bool],
    mappings: &[HealedMapping],
) -> (String, Vec<String>, usize, usize) {
    let mut out = yaml.to_string();
    let mut listing = Vec::new();
    let mut applied = 0;
    let mut manual = 0;
    for (i, m) in unique(mappings).into_iter().enumerate() {
        let no = i + 1;
        let test = m.test.as_deref().unwrap_or("?");
        match m.rewrite() {
            Some((key, old, new)) => {
                let (updated, n) = replace_in_steps(&out, in_steps, &key, &old, &new);
                listing.push(format!(
                    "  {no}. {} {key}: {old:?} → {key}: {new:?}  ({:.0}% match, test \"{test}\"{})",
                    if n > 0 { "✓".green() } else { "?".yellow() },
                    m.confidence * 100.0,
                    if n == 0 {
                        ", not found in the suite".to_string()
                    } else if n > 1 {
                        format!(", {n} places")
                    } else {
                        String::new()
                    }
                ));
                if n > 0 {
                    out = updated;
                    applied += 1;
                }
            }
            None => {
                manual += 1;
                listing.push(format!(
                    "  {no}. {} {} → {}  ({:.0}% match, test \"{test}\"): edit by hand",
                    "?".yellow(),
                    m.original_selector,
                    m.healed_selector,
                    m.confidence * 100.0
                ));
            }
        }
    }
    (out, listing, applied, manual)
}

/// A git-style unified diff of `old` and `new` for the file at `path`, with
/// three lines of context. The heal rewrite edits text inside lines only, so
/// the two are compared line by line.
pub fn unified_diff(path: &str, old: &str, new: &str) -> String {
    const CONTEXT: usize = 3;
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    debug_assert_eq!(old_lines.len(), new_lines.len());
    let changed: Vec<usize> = (0..old_lines.len())
        .filter(|&i| old_lines[i] != new_lines[i])
        .collect();
    let Some(&first) = changed.first() else {
        return String::new();
    };
    let mut hunks = vec![(first, first)];
    for &i in &changed[1..] {
        let last = hunks.last_mut().expect("one hunk at least");
        if i - last.1 <= 2 * CONTEXT {
            last.1 = i;
        } else {
            hunks.push((i, i));
        }
    }
    let mut out = format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n");
    let mut line = |sign: char, text: &str| {
        out.push(sign);
        out.push_str(text);
        if !text.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
    };
    for (first, last) in hunks {
        let lo = first.saturating_sub(CONTEXT);
        let hi = (last + CONTEXT + 1).min(old_lines.len());
        line(
            '@',
            &format!("@ -{},{n} +{},{n} @@\n", lo + 1, lo + 1, n = hi - lo),
        );
        for i in lo..hi {
            if old_lines[i] == new_lines[i] {
                line(' ', old_lines[i]);
            } else {
                line('-', old_lines[i]);
                line('+', new_lines[i]);
            }
        }
    }
    out
}

/// Write `healed.patch` into `artifacts_dir` from the healed log, for the
/// tests of this run only. Returns the patch path and how many selectors it
/// rewrites, or `Ok(None)` when there is nothing to write (missing log, no
/// entries for these tests, nothing applied, or the rewrite wouldn't validate).
///
/// It does not modify the suite or the heal log.
pub fn write_patch(
    config: &str,
    tests: &[&str],
    artifacts_dir: &str,
    log: &std::path::Path,
) -> anyhow::Result<Option<(std::path::PathBuf, usize)>> {
    let log_text = match std::fs::read_to_string(log) {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };
    let mappings: Vec<HealedMapping> = match serde_json::from_str(&log_text) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    if mappings.is_empty() {
        return Ok(None);
    }
    let wanted: Vec<HealedMapping> = mappings
        .into_iter()
        .filter(|m| m.test.as_deref().is_some_and(|t| tests.contains(&t)))
        .collect();
    if wanted.is_empty() {
        return Ok(None);
    }

    let yaml = std::fs::read_to_string(config).map_err(|e| usage_err!("{}: {e}", config))?;
    let in_steps = step_lines(&yaml)?;
    let (rewritten, _, applied, _) = apply_heals(&yaml, &in_steps, &wanted);
    if applied == 0 {
        return Ok(None);
    }
    check_rewritten(&rewritten).map_err(|e| anyhow::anyhow!("{e}"))?;

    let diff_path = rel_path_for_diff(config);
    let diff = unified_diff(&diff_path, &yaml, &rewritten);

    let patch_path = std::path::Path::new(artifacts_dir).join("healed.patch");
    std::fs::create_dir_all(artifacts_dir)?;
    std::fs::write(&patch_path, &diff)?;
    Ok(Some((patch_path, applied)))
}

/// The path used in the diff header: relative to the root of the git work
/// tree that contains `config` (walking its ancestors for a `.git` entry,
/// file or dir), otherwise relative to the current directory, forward slashes.
fn rel_path_for_diff(config: &str) -> String {
    let canonical =
        std::fs::canonicalize(config).unwrap_or_else(|_| std::path::PathBuf::from(config));
    let mut dir = canonical
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    let mut root = None;
    loop {
        if dir.join(".git").exists() {
            root = Some(dir.clone());
            break;
        }
        if !dir.pop() {
            break;
        }
    }
    let base = root.unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let rel = canonical
        .strip_prefix(&base)
        .unwrap_or(&canonical)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().replace('\\', "/"))
        .collect::<Vec<_>>()
        .join("/");
    if rel.is_empty() {
        config.replace('\\', "/")
    } else {
        rel
    }
}

/// The (selector, heal) pairs `--reject <which>` names: a listing number,
/// an original selector in either form, or `all`.
fn pick(mappings: &[HealedMapping], which: &str) -> anyhow::Result<Vec<(String, String)>> {
    let which = which.trim();
    let list = unique(mappings);
    let pair = |m: &HealedMapping| (m.original_selector.clone(), m.healed_selector.clone());
    if which == "all" {
        return Ok(list.into_iter().map(pair).collect());
    }
    if let Ok(n) = which.parse::<usize>() {
        return match list.get(n.wrapping_sub(1)) {
            Some(m) => Ok(vec![pair(m)]),
            None => anyhow::bail!(
                "--reject {n}: there are {} pending heal(s); run `atalanta heal` to list them",
                list.len()
            ),
        };
    }
    let named: Vec<_> =
        list.into_iter()
            .filter(|m| {
                m.original_selector == which
                    || atalanta_core::healing::parse_simple_selector(&m.original_selector)
                        .is_some_and(|(key, old)| {
                            which == format!("{key}: {old:?}") || which == format!("{key}: {old}")
                        })
            })
            .map(pair)
            .collect();
    if named.is_empty() {
        anyhow::bail!(
            "--reject {which:?}: no pending heal of that selector; run `atalanta heal` to list \
             them, and reject one by its number"
        );
    }
    Ok(named)
}

/// The rewritten suite must still parse, validate and resolve its flows;
/// otherwise nothing is written and the heal log is kept.
fn check_rewritten(yaml: &str) -> anyhow::Result<()> {
    let suite = atalanta_core::parser::parse_suite_from_str(yaml)
        .and_then(|suite| atalanta_core::validate_suite(&suite).map(|()| suite))
        .and_then(|suite| atalanta_core::resolve_flows(&suite))
        .map_err(|e| {
            anyhow::anyhow!("the rewritten suite would not be valid; nothing written: {e}")
        });
    suite.map(|_| ())
}

/// For each line of `yaml` (0-based), whether it belongs to a step of a test
/// or a flow: the step's own line and the lines indented deeper than it
/// below it.
fn step_lines(yaml: &str) -> anyhow::Result<Vec<bool>> {
    let suite = atalanta_core::parser::parse_suite_from_str(yaml)?;
    let lines: Vec<&str> = yaml.lines().collect();
    let mut mask = vec![false; lines.len()];
    let indent = |l: &str| l.len() - l.trim_start().len();
    let steps = suite
        .tests
        .iter()
        .flat_map(|t| &t.steps)
        .chain(suite.flows.iter().flat_map(|f| &f.steps));
    for step in steps {
        let Some(first) = step.source.as_ref().map(|s| s.line.saturating_sub(1)) else {
            continue;
        };
        let Some(line) = lines.get(first) else {
            continue;
        };
        let base = indent(line);
        mask[first] = true;
        for (i, l) in lines.iter().enumerate().skip(first + 1) {
            if !l.trim().is_empty() && indent(l) <= base {
                break;
            }
            mask[i] = true;
        }
    }
    Ok(mask)
}

/// `replace_selector_value` on the lines `in_steps` marks only.
fn replace_in_steps(
    yaml: &str,
    in_steps: &[bool],
    key: &str,
    old: &str,
    new: &str,
) -> (String, usize) {
    let mut out = String::with_capacity(yaml.len());
    let mut count = 0;
    for (i, line) in yaml.split_inclusive('\n').enumerate() {
        if in_steps.get(i).copied().unwrap_or(false) {
            let (l, n) = replace_selector_value(line, key, old, new);
            out.push_str(&l);
            count += n;
        } else {
            out.push_str(line);
        }
    }
    (out, count)
}

/// Replace `key: old` with `key: "new"` wherever `old` is written quoted
/// (either quote) or bare. Returns the text and the number of replacements.
fn replace_selector_value(yaml: &str, key: &str, old: &str, new: &str) -> (String, usize) {
    let replacement = format!("{key}: {}", quote(new));
    let mut out = yaml.to_string();
    let mut count = 0;
    for written in [
        format!("{key}: {}", quote(old)),
        format!("{key}: '{}'", old.replace('\'', "''")),
    ] {
        count += out.matches(&written).count();
        out = out.replace(&written, &replacement);
    }
    // Bare scalars end at `,`, `}` or the end of the line.
    let bare = format!("{key}: {old}");
    let mut result = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(at) = rest.find(&bare) {
        let after = &rest[at + bare.len()..];
        let ends = after.is_empty()
            || after.starts_with([',', '}', '\n', '\r'])
            || after
                .trim_start_matches(' ')
                .starts_with(['#', '}', ',', '\n']);
        result.push_str(&rest[..at]);
        if ends {
            result.push_str(&replacement);
            count += 1;
        } else {
            result.push_str(&bare);
        }
        rest = after;
    }
    result.push_str(rest);
    (result, count)
}

fn quote(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--config` naming a suite that is not there is a usage error (2),
    /// not an internal one (5).
    #[test]
    fn a_missing_suite_is_a_usage_error() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("healed.json");
        std::fs::write(&log, "[]").unwrap();
        let e = execute(HealArgs {
            config: dir.path().join("nope.yaml").display().to_string(),
            accept: false,
            discard: false,
            reject: None,
            file: log.display().to_string(),
        })
        .unwrap_err();
        assert_eq!(super::super::exit_code_for(&e), 2, "{e}");
    }

    #[test]
    fn replaces_quoted_and_bare_forms_only_as_whole_values() {
        let yaml = "\
steps:
  - tap: { text: \"Log in\" }   # entry
  - tap: { text: 'Log in' }
  - assertVisible:
      text: Log in
  - tap: { text: \"Log in now\" }
";
        let (out, n) = replace_selector_value(yaml, "text", "Log in", "Sign in");
        assert_eq!(n, 3, "{out}");
        assert!(out.contains("{ text: \"Sign in\" }   # entry"));
        assert!(out.contains("      text: \"Sign in\"\n"));
        assert!(
            out.contains("text: \"Log in now\""),
            "a longer value is left alone"
        );
    }

    /// D-7: `--reject <which>` turns one pending heal into a denylist entry
    /// the healer reads, and keeps the others pending (m6).
    #[test]
    fn reject_denies_only_the_named_heal() {
        let dir = std::env::temp_dir().join(format!("atalanta-heal-reject-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("healed-selectors.json");
        let heal = |from: &str, to: &str| {
            format!(
                r#"{{"original_selector":"text=\"{from}\"","healed_selector":"text=\"{to}\"",
                "confidence":0.9,"matched_attributes":{{"platform_id":"b","label":null,
                "text":"{to}","element_type":"Button","bounds":[0,0,1,1]}},
                "healed_at":"now","test":"t"}}"#
            )
        };
        let text = format!(
            "[{},{},{}]",
            heal("Log in", "Sign in"),
            heal("Pay", "Pay now"),
            heal("Log in", "Sign in")
        );
        std::fs::write(&log, &text).unwrap();
        let mappings = |p: &std::path::Path| -> Vec<HealedMapping> {
            serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
        };
        let deny = dir.join("deny.json");
        let file = log.to_string_lossy().into_owned();
        // By number: the second in the listing (duplicates listed once).
        reject(&file, mappings(&log), "2", &deny).unwrap();
        let denied = atalanta_core::healing::load_rejected(&deny);
        assert_eq!(denied.len(), 1);
        assert_eq!(denied[0].original_selector, r#"text="Pay""#);
        assert_eq!(mappings(&log).len(), 2, "the others stay pending");
        // By selector, in the suite's form: both copies go.
        assert!(reject(&file, mappings(&log), "text: \"Nope\"", &deny).is_err());
        reject(&file, mappings(&log), "text: \"Log in\"", &deny).unwrap();
        assert!(!log.exists(), "nothing left pending");
        assert_eq!(atalanta_core::healing::load_rejected(&deny).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
        // Always where the healer reads it, whatever `--file` says.
        assert_eq!(
            rejected_path(),
            std::path::PathBuf::from(atalanta_core::healing::REJECTED_FILE)
        );
    }

    /// VEL-032: an `id` heal `login` -> `login_button` must not rename the
    /// flow `login` (or anything else outside steps), and the result must
    /// still validate.
    #[test]
    fn accept_edits_only_steps_and_leaves_flow_ids_alone() {
        let yaml = "\
appId: com.example.app
flows:
  - id: login
    steps:
      - tap: { id: login }
tests:
  - name: t
    steps:
      - runFlow: login
      - assertVisible:
          id: login
";
        let mask = step_lines(yaml).unwrap();
        let (out, n) = replace_in_steps(yaml, &mask, "id", "login", "login_button");
        assert_eq!(n, 2, "{out}");
        assert!(out.contains("  - id: login\n"), "flow id renamed:\n{out}");
        assert!(out.contains("- tap: { id: \"login_button\" }"), "{out}");
        assert!(out.contains("          id: \"login_button\"\n"), "{out}");
        assert!(out.contains("- runFlow: login"), "{out}");
        check_rewritten(&out).unwrap();
        // The old whole-file replace renamed the flow and broke the suite.
        let (broken, _) = replace_selector_value(yaml, "id", "login", "login_button");
        assert!(check_rewritten(&broken).is_err());
    }

    #[test]
    fn unified_diff_of_a_one_line_change() {
        let old = "a\nb\nc\nd\ne\n";
        let new = "a\nb\nX\nd\ne\n";
        let diff = unified_diff("suite.yaml", old, new);
        let expected = concat!(
            "diff --git a/suite.yaml b/suite.yaml\n",
            "--- a/suite.yaml\n",
            "+++ b/suite.yaml\n",
            "@@ -1,5 +1,5 @@\n",
            " a\n",
            " b\n",
            "-c\n",
            "+X\n",
            " d\n",
            " e\n",
        );
        assert_eq!(diff, expected);
    }

    #[test]
    fn unified_diff_is_empty_when_unchanged() {
        assert_eq!(unified_diff("suite.yaml", "a\nb\n", "a\nb\n"), "");
    }

    #[test]
    fn unified_diff_marks_a_last_line_without_a_newline() {
        let diff = unified_diff("s.yaml", "a\nb\nc", "a\nb\nC");
        assert!(
            diff.ends_with(
                "@@ -1,3 +1,3 @@\n a\n b\n-c\n\\ No newline at end of file\n+C\n\\ No newline at end of file\n"
            ),
            "{diff}"
        );
        // Far from the end, the last line is not in the hunk and gets no marker.
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9";
        let diff = unified_diff("s.yaml", old, &old.replace('1', "one"));
        assert!(!diff.contains("No newline"), "{diff}");
        assert!(
            diff.contains("@@ -1,4 +1,4 @@\n-1\n+one\n 2\n 3\n 4\n"),
            "{diff}"
        );
    }

    #[test]
    fn the_patch_applies_with_git_apply() {
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("skip: git not on PATH");
            return;
        }
        let root = tempfile::tempdir().unwrap();
        std::process::Command::new("git")
            .arg("init")
            .arg("-q")
            .current_dir(root.path())
            .status()
            .unwrap();
        let suite = root.path().join("e2e/login.yaml");
        std::fs::create_dir_all(suite.parent().unwrap()).unwrap();
        let yaml = "appId: com.example.app
flows:
  - id: login
    steps:
      - tap: { id: login }
tests:
  - name: t
    steps:
      - tap: { text: \"Log in\" }
      - assertVisible:
          text: \"Log in\"
";
        std::fs::write(&suite, yaml).unwrap();

        let log = root.path().join("healed-selectors.json");
        let heal = |from: &str, to: &str| {
            format!(
                r#"{{"original_selector":"text=\"{from}\"","healed_selector":"text=\"{to}\"",
                "confidence":0.9,"matched_attributes":{{"platform_id":"b","label":null,
                "text":"{to}","element_type":"Button","bounds":[0,0,1,1]}},
                "healed_at":"now","test":"t"}}"#
            )
        };
        let text = format!(
            "[{},{}]",
            heal("Log in", "Sign in"),
            heal("Log in", "Sign in")
        );
        std::fs::write(&log, text).unwrap();

        let artifacts = root.path().join("artifacts");
        let res = write_patch(
            suite.to_string_lossy().as_ref(),
            &["t"],
            artifacts.to_string_lossy().as_ref(),
            &log,
        )
        .unwrap();
        let (path, n) = res.unwrap();
        assert_eq!(n, 1, "two identical heals count once");
        // the suite file is untouched
        assert_eq!(std::fs::read_to_string(&suite).unwrap(), yaml);

        // the patch path is git-root-relative, forward slashes
        assert_eq!(path.file_name().unwrap(), "healed.patch");
        let patch_rel = path
            .strip_prefix(root.path())
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().replace('\\', "/"))
            .collect::<Vec<_>>()
            .join("/");

        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(root.path())
                .status()
                .unwrap()
        };
        assert!(run(&["apply", "--check", &patch_rel]).success());
        assert!(run(&["apply", &patch_rel]).success());

        let patched = std::fs::read_to_string(&suite).unwrap();
        let mappings: Vec<HealedMapping> =
            serde_json::from_str(&std::fs::read_to_string(&log).unwrap()).unwrap();
        let wanted: Vec<HealedMapping> = mappings
            .into_iter()
            .filter(|m| m.test.as_deref() == Some("t"))
            .collect();
        let in_steps = step_lines(yaml).unwrap();
        let (expected, ..) = apply_heals(yaml, &in_steps, &wanted);
        assert_eq!(patched, expected);
        assert!(patched.contains("text: \"Sign in\""));
        assert!(patched.contains("id: login"), "flow id untouched");
    }

    #[test]
    fn the_patch_applies_without_trailing_newline() {
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("skip: git not on PATH");
            return;
        }
        let root = tempfile::tempdir().unwrap();
        std::process::Command::new("git")
            .arg("init")
            .arg("-q")
            .current_dir(root.path())
            .status()
            .unwrap();
        let suite = root.path().join("login.yaml");
        let yaml = "appId: com.example.app
tests:
  - name: t
    steps:
      - tap: { text: \"Log in\" }
";
        std::fs::write(&suite, yaml.trim_end()).unwrap();

        let log = root.path().join("healed-selectors.json");
        std::fs::write(
            &log,
            r#"[{"original_selector":"text=\"Log in\"","healed_selector":"text=\"Sign in\"",
            "confidence":0.9,"matched_attributes":{"platform_id":"b","label":null,
            "text":"Sign in","element_type":"Button","bounds":[0,0,1,1]},
            "healed_at":"now","test":"t"}]"#,
        )
        .unwrap();

        let artifacts = root.path().join("artifacts");
        let res = write_patch(
            suite.to_string_lossy().as_ref(),
            &["t"],
            artifacts.to_string_lossy().as_ref(),
            &log,
        )
        .unwrap();
        let (path, _n) = res.unwrap();
        let patch_rel = path
            .strip_prefix(root.path())
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy().replace('\\', "/"))
            .collect::<Vec<_>>()
            .join("/");
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(root.path())
                .status()
                .unwrap()
        };
        assert!(run(&["apply", "--check", &patch_rel]).success());
        assert!(run(&["apply", &patch_rel]).success());
        let patched = std::fs::read_to_string(&suite).unwrap();
        assert!(patched.contains("text: \"Sign in\""));
    }

    #[test]
    fn write_patch_ignores_heals_of_other_tests() {
        let dir = tempfile::tempdir().unwrap();
        let suite = dir.path().join("suite.yaml");
        std::fs::write(
            &suite,
            "tests:\n  - name: t\n    steps:\n      - tap: { text: \"Log in\" }\n",
        )
        .unwrap();
        let log = dir.path().join("healed-selectors.json");
        std::fs::write(
            &log,
            r#"[{"original_selector":"text=\"Log in\"","healed_selector":"text=\"Sign in\"",
            "confidence":0.9,"matched_attributes":{"platform_id":"b","label":null,
            "text":"Sign in","element_type":"Button","bounds":[0,0,1,1]},
            "healed_at":"now","test":"other"}]"#,
        )
        .unwrap();
        let artifacts = dir.path().join("artifacts");
        let res = write_patch(
            suite.to_string_lossy().as_ref(),
            &["t"],
            artifacts.to_string_lossy().as_ref(),
            &log,
        )
        .unwrap();
        assert!(res.is_none());
        assert!(!artifacts.join("healed.patch").exists());
    }
}
