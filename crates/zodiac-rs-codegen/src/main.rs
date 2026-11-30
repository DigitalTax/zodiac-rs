//! `zodiac-rs-codegen --ir <dir> --out <dir> --hooks-path <rust path> [--overrides <json>] [--check]`
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use zodiac_rs_codegen::{Error, Options, check_overrides, format_rust, generate};

const USAGE: &str = "usage: zodiac-rs-codegen --ir <dir> --out <dir> --hooks-path <rust path, e.g. crate::hooks> [--overrides <json>] [--check]";

struct Args {
    ir: PathBuf,
    out: PathBuf,
    hooks_path: String,
    overrides: Option<PathBuf>,
    check: bool,
}

fn parse_args() -> Result<Args, Error> {
    let (mut ir, mut out, mut hooks_path, mut overrides, mut check) =
        (None, None, None, None, false);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .ok_or_else(|| Error(format!("{name} needs a value\n{USAGE}")))
        };
        match flag.as_str() {
            "--ir" => ir = Some(PathBuf::from(value("--ir")?)),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--hooks-path" => hooks_path = Some(value("--hooks-path")?),
            "--overrides" => overrides = Some(PathBuf::from(value("--overrides")?)),
            "--check" => check = true,
            other => return Err(Error(format!("unknown argument `{other}`\n{USAGE}"))),
        }
    }
    let missing = |n: &str| Error(format!("{n} is required\n{USAGE}"));
    Ok(Args {
        ir: ir.ok_or_else(|| missing("--ir"))?,
        out: out.ok_or_else(|| missing("--out"))?,
        hooks_path: hooks_path.ok_or_else(|| missing("--hooks-path"))?,
        overrides,
        check,
    })
}

fn read_json(path: &Path) -> Result<Value, Error> {
    let text =
        std::fs::read_to_string(path).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| Error(format!("{}: {e}", path.display())))
}

fn run() -> Result<(), Error> {
    let args = parse_args()?;
    let overrides: Map<String, Value> = match &args.overrides {
        Some(p) => match read_json(p)? {
            Value::Object(m) => m,
            _ => {
                return Err(Error(format!(
                    "{}: the overrides file must be a JSON object",
                    p.display()
                )));
            }
        },
        None => Map::new(),
    };
    let mut ir_files: Vec<PathBuf> = std::fs::read_dir(&args.ir)
        .map_err(|e| {
            Error(format!(
                "{}: {e} (run the exporter first)",
                args.ir.display()
            ))
        })?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    ir_files.sort();
    let irs = ir_files
        .iter()
        .map(|p| read_json(p))
        .collect::<Result<Vec<_>, _>>()?;
    let options = Options {
        hooks_path: args.hooks_path,
        overrides,
    };
    check_overrides(&irs, &options)?;
    let files = generate(&irs, &options)?;
    std::fs::create_dir_all(&args.out)
        .map_err(|e| Error(format!("{}: {e}", args.out.display())))?;
    let mut stale = Vec::new();
    for (name, code) in files {
        let formatted = format_rust(&code, &args.out)?;
        let path = args.out.join(&name);
        if args.check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(formatted.as_str()) {
                stale.push(path.display().to_string());
            }
        } else {
            std::fs::write(&path, formatted)
                .map_err(|e| Error(format!("{}: {e}", path.display())))?;
        }
    }
    if stale.is_empty() {
        Ok(())
    } else {
        Err(Error(format!(
            "generated code is out of date, rerun without --check:\n  {}",
            stale.join("\n  ")
        )))
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("zodiac-rs-codegen: {e}");
            ExitCode::FAILURE
        }
    }
}
