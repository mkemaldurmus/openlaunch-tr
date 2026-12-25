//! `openlaunch-slice` — run the WP16 single-model slice (Renault Clio IV
//! X98 EMS3140) in simulation mode and print its JSON report.
//!
//! Default / `--fixture`: uses the embedded minimal ddt4all fixture
//! ([`openlaunch_core::model_slice::CLIO_IV_FIXTURE_JSON`]).
//! `--file <path>`: parses a local ddt4all ECU JSON (e.g. the real
//! `data/ddt4all/ecu-json/EMS3140_...json` file) and validates the profile
//! against it before running.
//! `--out <file>`: also writes the JSON report to a file.
//!
//! This binary is simulation-only: it never opens a vehicle transport, and
//! every report carries `mode: "sim"` and `vehicle_verified: false`.

use openlaunch_core::ddt4all_ecu::EcuDatabase;
use openlaunch_core::model_slice::{
    run_imported_slice_with_file, CLIO_IV_FIXTURE_FILE, CLIO_IV_FIXTURE_JSON, CLIO_IV_X98_EMS3140,
};
use std::fs;

const USAGE: &str = "usage: openlaunch-slice [--file <path>] [--fixture] [--out <file>]\n\
  Runs the Renault Clio IV (X98) EMS3140 single-model slice in simulation mode.\n\
  Default / --fixture  use the embedded minimal ddt4all fixture\n\
  --file <path>        parse a local ddt4all ECU JSON (e.g. the real EMS3140 file)\n\
  --out <file>         also write the JSON report to <file>\n\
  Output is synthetic simulation data; vehicle_verified is always false.";

enum Source {
    Fixture,
    File(String),
}

struct Args {
    source: Source,
    out: Option<String>,
    help: bool,
}

fn parse_args() -> std::result::Result<Args, String> {
    let mut source: Option<Source> = None;
    let mut out: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                return Ok(Args {
                    source: Source::Fixture,
                    out: None,
                    help: true,
                });
            }
            "--fixture" => {
                if source.is_some() {
                    return Err("--fixture cannot be combined with --file".into());
                }
                source = Some(Source::Fixture);
            }
            "--file" => {
                if source.is_some() {
                    return Err("--file cannot be combined with --fixture or another --file".into());
                }
                let path = args
                    .next()
                    .ok_or_else(|| "missing path after --file".to_string())?;
                source = Some(Source::File(path));
            }
            "--out" => {
                let path = args
                    .next()
                    .ok_or_else(|| "missing path after --out".to_string())?;
                out = Some(path);
            }
            other if other.starts_with("--file=") => {
                if source.is_some() {
                    return Err("--file cannot be combined with --fixture or another --file".into());
                }
                let path = &other["--file=".len()..];
                if path.is_empty() {
                    return Err("missing path after --file=".into());
                }
                source = Some(Source::File(path.to_string()));
            }
            other if other.starts_with("--out=") => {
                let path = &other["--out=".len()..];
                if path.is_empty() {
                    return Err("missing path after --out=".into());
                }
                out = Some(path.to_string());
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(Args {
        source: source.unwrap_or(Source::Fixture),
        out,
        help: false,
    })
}

fn run() -> std::result::Result<(), String> {
    let args = parse_args()?;
    if args.help {
        println!("{USAGE}");
        return Ok(());
    }
    let (db, ecu_file) = match &args.source {
        Source::Fixture => {
            let db = EcuDatabase::parse_json(CLIO_IV_FIXTURE_JSON)
                .map_err(|e| format!("embedded fixture failed to parse: {e}"))?;
            (db, CLIO_IV_FIXTURE_FILE.to_string())
        }
        Source::File(path) => {
            let text = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
            let db = EcuDatabase::parse_json(&text).map_err(|e| format!("parse {path}: {e}"))?;
            (db, path.clone())
        }
    };
    let report = run_imported_slice_with_file(&CLIO_IV_X98_EMS3140, &db, &ecu_file)
        .map_err(|e| e.to_string())?;
    let output = report.to_json_string();
    if let Some(out) = &args.out {
        fs::write(out, format!("{output}\n")).map_err(|e| format!("write {out}: {e}"))?;
    }
    println!("{output}");
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("openlaunch-slice: {err}\n{USAGE}");
        std::process::exit(2);
    }
}
