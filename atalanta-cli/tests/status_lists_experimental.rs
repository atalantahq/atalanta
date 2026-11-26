// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Every feature that `experimental.rs` warns about must be named in
//! docs/STATUS.md, since the warning points readers there.

/// The second top-level argument of each `flag(...)` call in `experimental.rs`.
fn experimental_features(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for call in src.split("flag(").skip(1) {
        let (mut depth, mut in_str, mut prev) = (0i32, false, ' ');
        let (mut args, mut cur) = (Vec::new(), String::new());
        for c in call.chars() {
            if in_str {
                if c == '"' && prev != '\\' {
                    in_str = false;
                }
                cur.push(c);
            } else {
                match c {
                    '"' => {
                        in_str = true;
                        cur.push(c);
                    }
                    '(' | '[' | '{' => {
                        depth += 1;
                        cur.push(c);
                    }
                    ')' | ']' | '}' if depth == 0 => break,
                    ')' | ']' | '}' => {
                        depth -= 1;
                        cur.push(c);
                    }
                    ',' if depth == 0 => args.push(std::mem::take(&mut cur)),
                    _ => cur.push(c),
                }
            }
            prev = c;
        }
        let name = args.get(1).map(|a| a.trim().trim_matches('"').to_string());
        out.extend(name);
    }
    out
}

#[test]
fn status_names_every_experimental_feature() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let src = std::fs::read_to_string(format!("{root}/crates/atalanta-core/src/experimental.rs"))
        .expect("experimental.rs");
    let status = std::fs::read_to_string(format!("{root}/docs/STATUS.md")).expect("STATUS.md");
    let features = experimental_features(src.split("#[cfg(test)]").next().unwrap());
    assert!(features.len() >= 8, "found only {features:?}");
    let missing: Vec<_> = features
        .iter()
        .filter(|f| !status.contains(f.split(" (").next().unwrap()))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/STATUS.md does not name these experimental features: {missing:?}"
    );
}
