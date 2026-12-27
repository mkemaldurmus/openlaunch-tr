//! WP25 end-to-end Rust integration tests for the DB-driven topology scanner
//! (`scan --from-db`, `health --from-db`, `topology`) against the committed
//! mini fixture. No `data/` corpus or real adapter is required.

use openlaunch_core::json::{self, Json};
use std::path::PathBuf;
use std::process::Command;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite")
}

fn run_cli(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_openlaunch-cli"))
        .args(args)
        .output()
        .expect("run openlaunch-cli");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn parse_json(text: &str) -> Json {
    json::parse(text.trim()).unwrap_or_else(|e| panic!("invalid JSON output: {e}\n{text}"))
}

fn s<'a>(value: &'a Json, key: &str) -> &'a str {
    value.get(key).and_then(Json::as_str).unwrap_or("")
}

fn arr<'a>(value: &'a Json, key: &str) -> &'a [Json] {
    value.get(key).and_then(Json::as_array).unwrap_or(&[])
}

fn b(value: &Json, key: &str) -> bool {
    matches!(value.get(key), Some(Json::Bool(true)))
}

fn num(value: &Json, key: &str) -> f64 {
    value.get(key).and_then(Json::as_f64).unwrap_or(-1.0)
}

#[test]
fn wp25_scan_from_db_fixture_covers_11bit_and_29bit_aliases() {
    let fixture = fixture_path();
    let fixture_s = fixture.to_string_lossy().into_owned();
    let before = std::fs::metadata(&fixture).expect("fixture metadata");

    // VAG group -> volkswagen Gateway 0x710/0x77A, read-only services only.
    let (rc, out, err) = run_cli(&[
        "scan", "vag", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "scan vag failed: {err}");
    let v = parse_json(&out);
    assert_eq!(s(&v, "command"), "scan");
    assert_eq!(s(&v, "topology_source"), "unified_db");
    assert!(matches!(v.get("vehicle_verified"), Some(Json::Bool(false))));
    assert!(!b(&v, "vehicle_verified"));
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 1);
    assert_eq!(s(&ecus[0], "request_id"), "0x710");
    assert_eq!(s(&ecus[0], "response_id"), "0x77A");
    assert_eq!(s(&ecus[0], "addressing"), "11bit");
    assert!(b(&ecus[0], "online"));
    let dtcs = arr(&ecus[0], "dtcs");
    assert!(!dtcs.is_empty());
    assert!(dtcs
        .iter()
        .all(|d| !s(d, "description_tr").trim().is_empty() && !s(d, "code").is_empty()));
    assert_eq!(arr(&v, "modules").len(), ecus.len());

    // Alfa Romeo alias -> fiat profile + 29-bit 18DA10F1/18DAF110 row.
    let (rc, out, err) = run_cli(&[
        "scan", "alfa", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "scan alfa failed: {err}");
    let v = parse_json(&out);
    assert_eq!(s(&v, "brand"), "alfa");
    assert_eq!(s(&v, "brand_profile"), "fiat");
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 1);
    assert_eq!(s(&ecus[0], "request_id"), "0x18DA10F1");
    assert_eq!(s(&ecus[0], "response_id"), "0x18DAF110");
    assert_eq!(s(&ecus[0], "addressing"), "29bit");
    assert_eq!(num(&ecus[0], "tx_id") as u32, 0x18DA10F1);
    assert_eq!(num(&ecus[0], "rx_id") as u32, 0x18DAF110);
    assert!(b(&ecus[0], "online"));

    // Fiat group expands to both fiat + alfaromeo 29-bit fixture rows.
    let (rc, out, err) = run_cli(&[
        "scan", "fiat", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "scan fiat failed: {err}");
    let v = parse_json(&out);
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 2);
    assert!(ecus.iter().all(|e| s(e, "addressing") == "29bit"));

    // Renault group -> Engine 0x7E0/0x7E8 + UCH 0x745/0x765 (non-+8 pair).
    let (rc, out, err) = run_cli(&[
        "scan", "renault", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "scan renault failed: {err}");
    let v = parse_json(&out);
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 2);
    assert!(ecus
        .iter()
        .any(|e| s(e, "request_id") == "0x745" && s(e, "response_id") == "0x765"));
    assert!(ecus.iter().all(|e| b(e, "online")));

    let after = std::fs::metadata(&fixture).expect("fixture metadata after");
    assert_eq!(after.len(), before.len());
    assert_eq!(after.modified().unwrap(), before.modified().unwrap());
}

#[test]
fn wp25_health_from_db_fixture_has_turkish_dtcs_and_29bit_modules() {
    let fixture_s = fixture_path().to_string_lossy().into_owned();
    let (rc, out, err) = run_cli(&[
        "health", "vag", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "health vag failed: {err}");
    let v = parse_json(&out);
    assert_eq!(s(&v, "command"), "health");
    assert_eq!(s(&v, "topology_source"), "unified_db");
    assert!(!b(&v, "vehicle_verified"));
    let modules = arr(&v, "modules");
    assert_eq!(modules.len(), 1);
    assert_eq!(s(&modules[0], "request_id"), "0x710");
    assert_eq!(s(&modules[0], "response_id"), "0x77A");
    assert!(b(&modules[0], "online"));
    let dtcs = arr(&modules[0], "dtcs");
    assert!(!dtcs.is_empty());
    assert!(dtcs
        .iter()
        .all(|d| !s(d, "description_tr").trim().is_empty()));
    let summary = v.get("summary").expect("summary");
    assert_eq!(num(summary, "modules_total"), 1.0);
    assert_eq!(num(summary, "modules_online"), 1.0);
    assert_eq!(s(&v, "overall"), "faults");

    // Alias brand -> 29-bit module + Turkish DTC descriptions.
    let (rc, out, err) = run_cli(&[
        "health", "alfa", "--from-db", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "health alfa failed: {err}");
    let v = parse_json(&out);
    let modules = arr(&v, "modules");
    assert_eq!(modules.len(), 1);
    assert_eq!(s(&modules[0], "request_id"), "0x18DA10F1");
    assert_eq!(s(&modules[0], "response_id"), "0x18DAF110");
    assert_eq!(s(&modules[0], "addressing"), "29bit");
    assert!(b(&modules[0], "online"));
    assert!(!arr(&modules[0], "dtcs").is_empty());
}

#[test]
fn wp25_topology_command_alias_groups_and_missing_db() {
    let fixture_s = fixture_path().to_string_lossy().into_owned();
    let (rc, out, err) = run_cli(&[
        "topology", "vag", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "topology vag failed: {err}");
    let v = parse_json(&out);
    assert_eq!(s(&v, "command"), "topology");
    assert_eq!(s(&v, "topology_source"), "unified_db");
    assert!(!b(&v, "vehicle_verified"));
    assert_eq!(num(&v, "count"), 1.0);
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 1);
    assert_eq!(s(&ecus[0], "ecu_name"), "Gateway");
    assert_eq!(s(&ecus[0], "tx_id_hex"), "0x710");
    assert_eq!(arr(&v, "rows").len(), 1);

    let (rc, out, err) = run_cli(&[
        "topology", "alfa", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0, "topology alfa failed: {err}");
    let v = parse_json(&out);
    let ecus = arr(&v, "ecus");
    assert_eq!(ecus.len(), 1);
    assert_eq!(s(&ecus[0], "addressing"), "29bit");
    assert_eq!(s(&ecus[0], "tx_id_hex"), "0x18DA10F1");

    let (rc, out, _err) = run_cli(&[
        "topology", "fiat", "--unified-db", &fixture_s,
    ]);
    assert_eq!(rc, 0);
    assert_eq!(arr(&parse_json(&out), "ecus").len(), 2);

    let missing = "/tmp/openlaunch-wp25-missing-unified.sqlite";
    let (rc, _out, err) = run_cli(&["topology", "vag", "--unified-db", missing]);
    assert_ne!(rc, 0);
    assert!(
        err.contains("unified SQLite database not found"),
        "unexpected error: {err}"
    );
}
