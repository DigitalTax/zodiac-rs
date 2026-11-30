//! Known failures: findings where the Rust side does not answer like Zod. They are listed, with what Zod does
//! and what Rust does, in `tests/known-failures/*.txt` so CI stays usable while they stay visible:
//! - every known failure is printed on each run;
//! - a failure that is not listed fails the test (a new divergence);
//! - a listed failure that no longer fails also fails the test (remove it from the list);
//! - `ZODIAC_STRICT=1` fails on any divergence, listed or not.
#![allow(
    dead_code,
    clippy::panic,
    clippy::manual_assert,
    reason = "test helpers"
)]
use std::collections::BTreeMap;
use std::path::Path;

/// `id -> reason` from a known-failures file (`id # reason`, blank lines and `//` comments ignored).
pub fn known(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| match l.split_once(" # ") {
            Some((id, reason)) => (id.trim().to_string(), reason.trim().to_string()),
            None => (l.to_string(), String::new()),
        })
        .collect()
}

/// Splits the report of `zodiac_rs::conformance::run` into `case id -> "zod: ...\nrust: ..."`.
pub fn failures(report: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in report.lines().skip(1) {
        if line.starts_with("   ") {
            if let Some(id) = &current {
                let entry: &mut String = out.entry(id.clone()).or_default();
                entry.push_str(line.trim());
                entry.push('\n');
            }
        } else {
            current = Some(line.to_string());
            out.entry(line.to_string()).or_default();
        }
    }
    out
}

/// Compares the failing ids (grouped by `group`) with the known list and panics on any surprise.
pub fn check(
    name: &str,
    report: Result<usize, String>,
    known_path: &Path,
    group: impl Fn(&str) -> String,
) {
    let fails = match report {
        Ok(n) => {
            eprintln!("{name}: {n} cases match Zod");
            BTreeMap::new()
        }
        Err(report) => {
            let f = failures(&report);
            if f.is_empty() {
                panic!("{name}: the harness failed before comparing: {report}");
            }
            f
        }
    };
    let known = known(known_path);
    let mut by_group: BTreeMap<String, Vec<(&String, &String)>> = BTreeMap::new();
    for (id, detail) in &fails {
        by_group.entry(group(id)).or_default().push((id, detail));
    }
    let mut problems = Vec::new();
    for (g, cases) in &by_group {
        let (first, detail) = cases[0];
        match known.get(g) {
            Some(reason) => eprintln!(
                "KNOWN FAILURE {g} ({} case(s)): {reason}\n  e.g. {first}\n  {}",
                cases.len(),
                detail.trim().replace('\n', "\n  ")
            ),
            None => problems.push(format!(
                "NEW DIVERGENCE {g} ({} case(s))\n  e.g. {first}\n  {}",
                cases.len(),
                detail.trim().replace('\n', "\n  ")
            )),
        }
    }
    for g in known.keys() {
        if !by_group.contains_key(g) {
            problems.push(format!(
                "FIXED? {g} is listed in {} but matches Zod now: remove it",
                known_path.display()
            ));
        }
    }
    let strict = std::env::var("ZODIAC_STRICT").is_ok_and(|v| v == "1");
    if strict && !fails.is_empty() {
        problems.push(format!(
            "ZODIAC_STRICT=1: {} case(s) differ from Zod",
            fails.len()
        ));
    }
    assert!(problems.is_empty(), "{name}:\n{}", problems.join("\n"));
}
