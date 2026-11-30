//! The `zodiac-rs-codegen` binary: `--check`, argument errors and bad IR files.
#![allow(clippy::unwrap_used, reason = "tests")]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_zodiac-rs-codegen"))
        .args(args)
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ir")).unwrap();
    dir
}

const IR: &str = r#"{ "irVersion": 1, "module": "m", "defs": {}, "schemas": [{ "name": "S", "node": { "t": "boolean", "coerce": true } }] }"#;

#[test]
fn check_passes_when_fresh_and_fails_when_stale_without_writing() {
    let dir = scratch("check");
    std::fs::write(dir.join("ir/m.json"), IR).unwrap();
    let (ir, out) = (dir.join("ir"), dir.join("out"));
    let (ir, out) = (ir.to_str().unwrap(), out.to_str().unwrap());
    let base = ["--ir", ir, "--out", out, "--hooks-path", "crate::hooks"];
    let o = bin(&[&base[..], &["--check"]].concat());
    assert!(
        !o.status.success(),
        "nothing generated yet: --check must fail"
    );
    assert!(!dir.join("out/m.rs").exists(), "--check must not write");
    assert!(bin(&base).status.success());
    assert!(bin(&[&base[..], &["--check"]].concat()).status.success());
    let path = dir.join("out/m.rs");
    let edited = format!("{}// hand edit\n", std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, &edited).unwrap();
    let o = bin(&[&base[..], &["--check"]].concat());
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("out of date") && stderr(&o).contains("m.rs"),
        "{}",
        stderr(&o)
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        edited,
        "--check must not write"
    );
}

#[test]
fn bad_arguments_and_files_fail_with_a_message() {
    let o = bin(&[]);
    assert!(
        !o.status.success() && stderr(&o).contains("--ir is required"),
        "{}",
        stderr(&o)
    );
    let o = bin(&["--ir"]);
    assert!(!o.status.success() && stderr(&o).contains("needs a value"));
    let o = bin(&["--bogus"]);
    assert!(!o.status.success() && stderr(&o).contains("unknown argument"));

    let dir = scratch("bad");
    let (ir, out) = (dir.join("ir"), dir.join("out"));
    let (ir_s, out_s) = (ir.to_str().unwrap(), out.to_str().unwrap());
    let args = ["--ir", ir_s, "--out", out_s, "--hooks-path", "crate::hooks"];
    std::fs::write(ir.join("m.json"), "{ not json").unwrap();
    let o = bin(&args);
    assert!(
        !o.status.success() && stderr(&o).contains("m.json"),
        "{}",
        stderr(&o)
    );
    std::fs::write(
        ir.join("m.json"),
        IR.replace("\"irVersion\": 1", "\"irVersion\": 2"),
    )
    .unwrap();
    let o = bin(&args);
    assert!(
        !o.status.success() && stderr(&o).contains("irVersion"),
        "{}",
        stderr(&o)
    );
    let o = bin(&[
        "--ir",
        dir.join("missing").to_str().unwrap(),
        "--out",
        out_s,
        "--hooks-path",
        "x",
    ]);
    assert!(!o.status.success() && stderr(&o).contains("run the exporter first"));
}
