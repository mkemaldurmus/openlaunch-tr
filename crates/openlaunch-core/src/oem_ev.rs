//! EV-special OEM depth module (WP4 brand #14: Tata Nexon EV, Renault Zoe,
//! Nissan Leaf).
//!
//! Descriptive model-family catalog for Tata / Renault / Nissan EV families
//! (PLAN §10.3 priority #14) plus a deterministic scanner for the local-only
//! EV source corpus under `data/ev/` (Leaf EV/CAN DBC databases, Caruspex PID
//! CSVs, OBDb signalsets, community Leaf/Zoe PID definitions, DTC JSON
//! dictionaries, Nexon EV TDS PID exports and reference notes). The catalog is
//! metadata only: it contains no CAN IDs, DIDs, DTCs or routines. No data is
//! embedded; everything is read at runtime from the local directory passed to
//! [`scan_ev_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`ev_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical brand
//! ids `tata`, `renault` and `nissan` via `automotive9::brand_manufacturers`.
//! Today `nissan` maps to the `Nissan` dictionary (3,409 codes in local
//! `data/automotive9/Nissan.json`), while `tata` and `renault` have no
//! Automotive-9 mapping or dictionary yet, so they return nothing. The
//! iteration already covers all three brand ids (deduplicated,
//! order-preserving) so a future mapping/file is picked up without touching
//! this module.
//!
//! `seedkey.rs` currently has no Leaf/Zoe/Nexon-specific algorithm;
//! `data/ddt4all/` already covers Zoe/Leaf projects through `oem_renault` and
//! `oem_nissan` and is not duplicated here; `data/obdb/nissan-leaf.json` is
//! probed read-only by the smoke test. See `docs/gaps_ev.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::{self, Json};
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market EV families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvTier {
    A,
    B,
}

impl EvTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            EvTier::A => "A",
            EvTier::B => "B",
        }
    }
}

/// One Tata / Renault / Nissan EV model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: EvTier,
}

/// Tata / Renault / Nissan EV model families for the Turkey-market priority
/// list (PLAN §10.3 #14).
///
/// Brands use the canonical ids `tata`, `renault`, `nissan`; ids are unique
/// lowercase-kebab. Tier A covers the five target families (Tata Nexon EV;
/// Renault Zoe Ph1 and Ph2; Nissan Leaf ZE0 and ZE1). Tier B covers the
/// optional / new / regional EV families (Tata Nexon EV Max, Tiago EV, Punch
/// EV; Renault Zoe E-Tech Electric; Nissan Leaf 40 kWh and 62 kWh e+
/// variants). Platform strings are descriptive only and grounded in the
/// local/fetched sources (Kanger 2.0/3.0 from the Nexon EV CarScanner notes;
/// `X10`/`X10PH2` ddt4all project codes for Zoe; OBDb Leaf/Zoe generations
/// for ZE0/ZE1/40 kWh/62 kWh/ZE 50 facelift). Entries are grouped by brand
/// in first-appearance order (used by [`ev_report_json`]).
pub static EV_MODELS: &[EvModel] = &[
    // Tata — Tier A
    EvModel {
        id: "tata-nexon-ev",
        brand: "tata",
        model: "Nexon EV",
        years: "2020–2025",
        platform: "Kanger 2.0/3.0",
        tier: EvTier::A,
    },
    // Tata — Tier B
    EvModel {
        id: "tata-nexon-ev-max",
        brand: "tata",
        model: "Nexon EV Max",
        years: "2022–2025",
        platform: "Nexon EV Max",
        tier: EvTier::B,
    },
    EvModel {
        id: "tata-tiago-ev",
        brand: "tata",
        model: "Tiago EV",
        years: "2022–2025",
        platform: "Tiago EV",
        tier: EvTier::B,
    },
    EvModel {
        id: "tata-punch-ev",
        brand: "tata",
        model: "Punch EV",
        years: "2024–2025",
        platform: "Punch EV",
        tier: EvTier::B,
    },
    // Renault — Tier A
    EvModel {
        id: "renault-zoe-ph1",
        brand: "renault",
        model: "Zoe Ph1",
        years: "2012–2019",
        platform: "Zoe Ph1 (X10)",
        tier: EvTier::A,
    },
    EvModel {
        id: "renault-zoe-ph2",
        brand: "renault",
        model: "Zoe Ph2",
        years: "2019–2024",
        platform: "Zoe Ph2 (X10 Ph2)",
        tier: EvTier::A,
    },
    // Renault — Tier B
    EvModel {
        id: "renault-zoe-e-tech",
        brand: "renault",
        model: "Zoe E-Tech Electric",
        years: "2020–2024",
        platform: "Zoe E-Tech (ZE 50 facelift)",
        tier: EvTier::B,
    },
    // Nissan — Tier A
    EvModel {
        id: "nissan-leaf-ze0",
        brand: "nissan",
        model: "Leaf ZE0",
        years: "2010–2017",
        platform: "Leaf ZE0",
        tier: EvTier::A,
    },
    EvModel {
        id: "nissan-leaf-ze1",
        brand: "nissan",
        model: "Leaf ZE1",
        years: "2017–2024",
        platform: "Leaf ZE1",
        tier: EvTier::A,
    },
    // Nissan — Tier B
    EvModel {
        id: "nissan-leaf-40kwh",
        brand: "nissan",
        model: "Leaf 40 kWh",
        years: "2017–2024",
        platform: "Leaf ZE1 40 kWh",
        tier: EvTier::B,
    },
    EvModel {
        id: "nissan-leaf-62kwh",
        brand: "nissan",
        model: "Leaf 62 kWh (e+)",
        years: "2017–2024",
        platform: "Leaf ZE1 62 kWh (e+)",
        tier: EvTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) EV model families.
pub fn tier_a_models() -> Vec<&'static EvModel> {
    EV_MODELS
        .iter()
        .filter(|model| model.tier == EvTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static EvModel> {
    EV_MODELS
        .iter()
        .filter(|model| model.tier == EvTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static EvModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    EV_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static EvModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    EV_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Case-insensitive keyword list used by [`scan_ev_dir`] to count EV battery /
/// SOH signals: a signal counts when its id, path or name contains any of
/// `batt`, `soc`, `soh`, `cell`, `pack`, `kwh`, `volt`, `charge`, `range` or
/// `temp` as a substring.
pub const EV_BATTERY_KEYWORDS: [&str; 10] = [
    "batt", "soc", "soh", "cell", "pack", "kwh", "volt", "charge", "range", "temp",
];

fn is_battery_signal(id: &str, path: &str, name: &str) -> bool {
    let haystack = format!("{id} {path} {name}").to_ascii_lowercase();
    EV_BATTERY_KEYWORDS
        .iter()
        .any(|keyword| haystack.contains(keyword))
}

fn obdb_battery_count(file: &ObdbFile) -> usize {
    file.commands
        .iter()
        .flat_map(|command| command.signals.iter())
        .filter(|signal| is_battery_signal(&signal.id, &signal.path, &signal.name))
        .count()
}

fn json_text_or(value: Option<&Json>, fallback: &str) -> String {
    value.and_then(Json::as_str).unwrap_or(fallback).to_string()
}

/// Summary of one Tata Nexon EV TDS20 PID JSON export (`TDS20_<ECU>_Unified_PIDs.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NexonEcuSummary {
    pub file: String,
    pub ecu: String,
    pub items: usize,
    pub read_22_items: usize,
    pub other_service_items: usize,
    pub value_params: usize,
    pub byte_params: usize,
    /// Sorted unique canonical `0xXXXX` DID strings seen in the file.
    pub dids: Vec<String>,
}

impl NexonEcuSummary {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("items".into(), Json::Number(self.items as f64)),
            (
                "read_22_items".into(),
                Json::Number(self.read_22_items as f64),
            ),
            (
                "other_service_items".into(),
                Json::Number(self.other_service_items as f64),
            ),
            (
                "value_params".into(),
                Json::Number(self.value_params as f64),
            ),
            (
                "byte_params".into(),
                Json::Number(self.byte_params as f64),
            ),
            (
                "unique_dids".into(),
                Json::Number(self.dids.len() as f64),
            ),
            (
                "dids".into(),
                Json::Array(self.dids.iter().map(|d| Json::String(d.clone())).collect()),
            ),
        ])
    }
}

fn normalize_did_hex(raw: &str) -> Option<String> {
    let text = raw.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if hex.is_empty() || hex.len() > 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(hex, 16)
        .ok()
        .map(|value| format!("0x{value:04X}"))
}

/// Parse one Nexon EV `TDS20_*_Unified_PIDs.json` array (`ServiceId`,
/// `DidHex`, `ParameterName`, `ValueParameters`, `ByteParameters`).
pub fn parse_nexon_tds20_json(ecu: &str, text: &str) -> Result<NexonEcuSummary> {
    let root = crate::json::parse(text)?;
    let items = root
        .as_array()
        .ok_or_else(|| Error::Protocol("nexon tds20 json: root must be an array".into()))?;
    let mut read_22_items = 0usize;
    let mut other_service_items = 0usize;
    let mut value_params = 0usize;
    let mut byte_params = 0usize;
    let mut dids = std::collections::BTreeSet::new();
    for item in items {
        if item.as_object().is_none() {
            continue;
        }
        let service = toast_service(item.get("ServiceId"));
        let did = item.get("DidHex").and_then(Json::as_str).and_then(normalize_did_hex);
        if let Some(did) = did {
            dids.insert(did);
        }
        if service.eq_ignore_ascii_case("0x22") {
            read_22_items += 1;
        } else {
            other_service_items += 1;
        }
        value_params += item
            .get("ValueParameters")
            .and_then(Json::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        byte_params += item
            .get("ByteParameters")
            .and_then(Json::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
    }
    Ok(NexonEcuSummary {
        file: String::new(),
        ecu: ecu.to_string(),
        items: items.len(),
        read_22_items,
        other_service_items,
        value_params,
        byte_params,
        dids: dids.into_iter().collect(),
    })
}

fn toast_service(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => format!("0x{:X}", *n as u32),
        _ => String::new(),
    }
}

fn nexon_ecu_name(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let base = name
        .strip_prefix("TDS20_")
        .or_else(|| name.strip_prefix("tds20_"))
        .unwrap_or(name);
    base.strip_suffix("_Unified_PIDs.json")
        .or_else(|| base.strip_suffix("_unified_pids.json"))
        .unwrap_or(base)
        .to_string()
}

fn collect_nexon_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect_nexon_files(&path, out)?;
        } else if meta.is_file() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            if lower.starts_with("tds20_") && lower.ends_with("_unified_pids.json") {
                out.push(path);
            }
        }
    }
    Ok(())
}

/// Recursively find and parse all `TDS20_*_Unified_PIDs.json` files under
/// `root` (sorted by relative path). Missing/non-directory root is
/// `Error::Io`; finding no files or a malformed file is `Error::Protocol`.
pub fn load_nexon_summaries(root: &str) -> Result<Vec<NexonEcuSummary>> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("nexon dir not found: {root}")));
    }
    let mut files = Vec::new();
    collect_nexon_files(base, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(Error::Protocol(format!(
            "no TDS20_*_Unified_PIDs.json files under {root}"
        )));
    }
    let mut out = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
        let ecu = nexon_ecu_name(&path);
        let mut summary = parse_nexon_tds20_json(&ecu, &text)
            .map_err(|e| Error::Protocol(format!("{}: {e}", path.display())))?;
        summary.file = rel;
        out.push(summary);
    }
    Ok(out)
}

/// Summary of one ZoeWeb vehicle asset folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoewebVehicle {
    pub vehicle: String,
    pub dtc_files: usize,
    pub dtcs: usize,
    pub field_files: usize,
    pub field_rows: usize,
    pub test_files: usize,
    pub test_rows: usize,
}

impl ZoewebVehicle {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("vehicle".into(), Json::String(self.vehicle.clone())),
            ("dtc_files".into(), Json::Number(self.dtc_files as f64)),
            ("dtcs".into(), Json::Number(self.dtcs as f64)),
            ("field_files".into(), Json::Number(self.field_files as f64)),
            ("field_rows".into(), Json::Number(self.field_rows as f64)),
            ("test_files".into(), Json::Number(self.test_files as f64)),
            ("test_rows".into(), Json::Number(self.test_rows as f64)),
        ])
    }
}

/// Summary over a ZoeWeb `assets/` directory (one subdirectory per vehicle).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoewebSummary {
    pub root: String,
    pub vehicles: Vec<ZoewebVehicle>,
    pub total_dtcs: usize,
    pub total_field_rows: usize,
    pub total_test_rows: usize,
}

impl ZoewebSummary {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".into(), Json::String(self.root.clone())),
            (
                "vehicles".into(),
                Json::Array(self.vehicles.iter().map(ZoewebVehicle::to_json).collect()),
            ),
            ("total_dtcs".into(), Json::Number(self.total_dtcs as f64)),
            (
                "total_field_rows".into(),
                Json::Number(self.total_field_rows as f64),
            ),
            (
                "total_test_rows".into(),
                Json::Number(self.total_test_rows as f64),
            ),
        ])
    }
}

fn count_csv_data_rows(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#') && line.contains(','))
        .count()
}

/// Scan a ZoeWeb `assets/` directory: immediate vehicle subdirectories sorted
/// by name, counting `*_Dtcs.csv` (`code,description`), `*_Fields.csv` and
/// `*_Tests.csv` rows (comments/blank lines excluded). Missing root is
/// `Error::Io`.
pub fn scan_zoeweb_assets(assets_dir: &str) -> Result<ZoewebSummary> {
    let root = Path::new(assets_dir);
    let entries = std::fs::read_dir(root)
        .map_err(|e| Error::Io(format!("read_dir {assets_dir}: {e}")))?;
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {assets_dir}: {e}")))?;
        let path = entry.path();
        if path.is_dir() {
            dirs.push((entry.file_name().to_string_lossy().into_owned(), path));
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut vehicles = Vec::new();
    let mut total_dtcs = 0usize;
    let mut total_field_rows = 0usize;
    let mut total_test_rows = 0usize;
    for (vehicle, vdir) in dirs {
        let mut summary = ZoewebVehicle {
            vehicle,
            dtc_files: 0,
            dtcs: 0,
            field_files: 0,
            field_rows: 0,
            test_files: 0,
            test_rows: 0,
        };
        let mut files: Vec<PathBuf> = std::fs::read_dir(&vdir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", vdir.display())))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        for file in files {
            let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            let kind = if lower.ends_with("_dtcs.csv") {
                Some(0u8)
            } else if lower.ends_with("_fields.csv") {
                Some(1u8)
            } else if lower.ends_with("_tests.csv") {
                Some(2u8)
            } else {
                None
            };
            let Some(kind) = kind else {
                continue;
            };
            let rows = std::fs::read_to_string(&file)
                .map(|text| count_csv_data_rows(&text))
                .unwrap_or(0);
            match kind {
                0 => {
                    summary.dtc_files += 1;
                    summary.dtcs += rows;
                }
                1 => {
                    summary.field_files += 1;
                    summary.field_rows += rows;
                }
                _ => {
                    summary.test_files += 1;
                    summary.test_rows += rows;
                }
            }
        }
        total_dtcs += summary.dtcs;
        total_field_rows += summary.field_rows;
        total_test_rows += summary.test_rows;
        vehicles.push(summary);
    }
    Ok(ZoewebSummary {
        root: assets_dir.to_string(),
        vehicles,
        total_dtcs,
        total_field_rows,
        total_test_rows,
    })
}

/// Locate the ZoeWeb `assets/` directory under `root` and scan it.
pub fn load_zoeweb_summary(root: &str) -> Result<ZoewebSummary> {
    let base = Path::new(root);
    if !base.exists() {
        return Err(Error::Io(format!("stat {root}: no such path")));
    }
    for candidate in [
        base.join("zoeweb").join("assets"),
        base.join("assets"),
        base.to_path_buf(),
    ] {
        if candidate.is_dir() {
            if let Ok(summary) = scan_zoeweb_assets(&candidate.to_string_lossy()) {
                if !summary.vehicles.is_empty() {
                    return Ok(summary);
                }
            }
        }
    }
    if base.is_dir() {
        let mut found: Vec<PathBuf> = Vec::new();
        collect_dirs_named_assets(base, &mut found)?;
        if let Some(dir) = found.into_iter().next() {
            return scan_zoeweb_assets(&dir.to_string_lossy());
        }
    }
    Err(Error::Protocol(format!(
        "no ZoeWeb assets directory found under {root}"
    )))
}

fn collect_dirs_named_assets(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    paths.sort();
    for path in paths {
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("assets"))
        {
            out.push(path);
        } else {
            collect_dirs_named_assets(&path, out)?;
        }
    }
    Ok(())
}

/// CanZE local summary (thin wrapper over
/// [`crate::oem_renault::parse_canze_dir`] for EV workflows).
pub fn canze_local_summary(dir: &str) -> Result<crate::oem_renault::CanzeSummary> {
    crate::oem_renault::parse_canze_dir(dir)
}

/// Aggregated counts for a local EV source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct EvSources {
    pub root: String,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-DBC files located under a directory component named `caruspex`.
    pub caruspex_files: usize,
    /// `*.json` files located under a directory component named `obdb`.
    pub obdb_files: usize,
    /// Total commands across successfully parsed OBDb signalsets.
    pub obdb_commands: usize,
    /// Total signals across successfully parsed OBDb signalsets.
    pub obdb_signals: usize,
    /// Signals across successfully parsed OBDb signalsets whose id/path/name
    /// contains one of [`EV_BATTERY_KEYWORDS`].
    pub battery_signals: usize,
    /// `*.csv` files located under a directory component named `pids`.
    pub pid_csv_files: usize,
    /// Data rows counted in those PID CSVs (comments/blanks excluded, a
    /// header-looking first data line skipped).
    pub pid_csv_rows: usize,
    /// `.json` files located under a directory component named `dtc`.
    pub dtc_files: usize,
    /// All remaining files (licenses, READMEs, YAML/JSON notes, …).
    pub other_files: usize,
}

impl EvSources {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".to_string(), Json::String(self.root.clone())),
            ("dbc_files".to_string(), Json::Number(self.dbc_files as f64)),
            (
                "dbc_messages".to_string(),
                Json::Number(self.dbc_messages as f64),
            ),
            (
                "dbc_signals".to_string(),
                Json::Number(self.dbc_signals as f64),
            ),
            (
                "caruspex_files".to_string(),
                Json::Number(self.caruspex_files as f64),
            ),
            (
                "obdb_files".to_string(),
                Json::Number(self.obdb_files as f64),
            ),
            (
                "obdb_commands".to_string(),
                Json::Number(self.obdb_commands as f64),
            ),
            (
                "obdb_signals".to_string(),
                Json::Number(self.obdb_signals as f64),
            ),
            (
                "battery_signals".to_string(),
                Json::Number(self.battery_signals as f64),
            ),
            (
                "pid_csv_files".to_string(),
                Json::Number(self.pid_csv_files as f64),
            ),
            (
                "pid_csv_rows".to_string(),
                Json::Number(self.pid_csv_rows as f64),
            ),
            ("dtc_files".to_string(), Json::Number(self.dtc_files as f64)),
            (
                "other_files".to_string(),
                Json::Number(self.other_files as f64),
            ),
        ])
    }
}

/// Recursively scan `dir` and aggregate EV source counts.
///
/// * `*.dbc` (case-insensitive) → [`DbcDatabase::parse`]: file count and
///   message/signal totals for successfully parsed files; malformed or
///   unreadable files count as files but add no messages or signals.
/// * Any other file under a directory component named `caruspex`
///   (case-insensitive) → `caruspex_files`.
/// * `*.json` under a directory component named `obdb` → `obdb_files` plus
///   [`ObdbFile::parse`] totals for `obdb_commands`, `obdb_signals` and
///   `battery_signals` (keyword list [`EV_BATTERY_KEYWORDS`]). Each JSON file
///   counts as one OBDb file even when it is unreadable or malformed; such
///   files add no commands/signals.
/// * `*.csv` under a directory component named `pids` → `pid_csv_files` and
///   `pid_csv_rows`: non-empty lines excluding lines starting with `#`
///   (after trimming); if the first such data line looks like a header
///   (contains `pid`, `name` or `id`, case-insensitive) it is skipped too.
/// * `*.json` under a directory component named `dtc` → `dtc_files`
///   (counted as-is, not parsed).
/// * Remaining files → `other_files`.
///
/// Classification precedence is the order above. A missing, unreadable or
/// non-directory `dir` returns [`Error::Io`]. Traversal order is sorted so
/// results are deterministic.
pub fn scan_ev_dir(dir: &str) -> Result<EvSources> {
    let root = Path::new(dir);
    let mut out = EvSources {
        root: dir.to_string(),
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        obdb_files: 0,
        obdb_commands: 0,
        obdb_signals: 0,
        battery_signals: 0,
        pid_csv_files: 0,
        pid_csv_rows: 0,
        dtc_files: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut EvSources) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_dir() {
            scan_dir_recursive(&path, out)?;
        } else if file_type.is_file() {
            scan_file(&path, out);
        } else if file_type.is_symlink() {
            // Follow symlinked files only (never symlinked directories, to
            // avoid cycles in local data trees).
            if let Ok(target) = std::fs::metadata(&path) {
                if target.is_file() {
                    scan_file(&path, out);
                }
            }
        }
    }
    Ok(())
}

fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(err) => Some(String::from_utf8_lossy(err.as_bytes()).into_owned()),
    }
}

fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
}

fn under_named_dir(path: &Path, name: &str) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|dir| dir.eq_ignore_ascii_case(name))
        })
    })
}

fn count_pid_csv_rows(text: &str) -> usize {
    let mut rows = 0usize;
    let mut first_data_seen = false;
    for raw in text.lines() {
        let trimmed = raw.trim();
        let line = trimmed.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !first_data_seen {
            first_data_seen = true;
            let lower = line.to_ascii_lowercase();
            if lower.contains("pid") || lower.contains("name") || lower.contains("id") {
                continue;
            }
        }
        rows += 1;
    }
    rows
}

fn scan_file(path: &Path, out: &mut EvSources) {
    let extension = extension_lower(path);

    if extension.as_deref() == Some("dbc") {
        out.dbc_files += 1;
        let Some(text) = read_text_lossy(path) else {
            return;
        };
        if let Ok(db) = DbcDatabase::parse(&text) {
            out.dbc_messages += db.messages.len();
            out.dbc_signals += db
                .messages
                .iter()
                .map(|message| message.signals.len())
                .sum::<usize>();
        }
        return;
    }

    if under_named_dir(path, "caruspex") {
        out.caruspex_files += 1;
        return;
    }

    if extension.as_deref() == Some("json") && under_named_dir(path, "obdb") {
        out.obdb_files += 1;
        let Some(text) = read_text_lossy(path) else {
            return;
        };
        if let Ok(file) = ObdbFile::parse(&text) {
            out.obdb_commands += file.commands.len();
            out.obdb_signals += file
                .commands
                .iter()
                .map(|command| command.signals.len())
                .sum::<usize>();
            out.battery_signals += obdb_battery_count(&file);
        }
        return;
    }

    if extension.as_deref() == Some("csv") && under_named_dir(path, "pids") {
        out.pid_csv_files += 1;
        if let Some(text) = read_text_lossy(path) {
            out.pid_csv_rows += count_pid_csv_rows(&text);
        }
        return;
    }

    if extension.as_deref() == Some("json") && under_named_dir(path, "dtc") {
        out.dtc_files += 1;
        return;
    }

    out.other_files += 1;
}

/// Deterministic JSON report for the Tata / Renault / Nissan EV catalog (and
/// optionally scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `tata`,
/// `renault`, `nissan`), `models` (`[{id, brand, model, years, platform,
/// tier}]`, catalog order) and `sources` when `sources` is `Some` (see
/// [`EvSources::to_json`]).
pub fn ev_report_json(sources: Option<&EvSources>) -> Json {
    let total = EV_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in EV_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = EV_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = EV_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == EvTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = EV_MODELS
        .iter()
        .map(|model| {
            Json::Object(vec![
                ("id".to_string(), Json::String(model.id.to_string())),
                ("brand".to_string(), Json::String(model.brand.to_string())),
                ("model".to_string(), Json::String(model.model.to_string())),
                ("years".to_string(), Json::String(model.years.to_string())),
                (
                    "platform".to_string(),
                    Json::String(model.platform.to_string()),
                ),
                (
                    "tier".to_string(),
                    Json::String(model.tier.as_str().to_string()),
                ),
            ])
        })
        .collect();

    let mut fields: Vec<(String, Json)> = vec![
        ("models_total".to_string(), Json::Number(total as f64)),
        ("tier_a_total".to_string(), Json::Number(tier_a as f64)),
        ("tier_b_total".to_string(), Json::Number(tier_b as f64)),
        ("brands".to_string(), Json::Array(brands)),
        ("models".to_string(), Json::Array(models)),
    ];
    if let Some(sources) = sources {
        fields.push(("sources".to_string(), sources.to_json()));
    }
    Json::Object(fields)
}

/// Look up an EV DTC through the `tata`, `renault` and `nissan` brand chains
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `nissan` maps to the `Nissan` dictionary (so
/// real Nissan codes resolve), while `tata` and `renault` have no mapping and
/// no dictionary yet; those brands return nothing until a mapping/file is
/// added without changing this function.
pub fn ev_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["tata", "renault", "nissan"] {
        for manufacturer in crate::automotive9::brand_manufacturers(brand) {
            if let Some((name, description)) = auto9.lookup_named(manufacturer, code) {
                let pair = (name.to_string(), description.to_string());
                if !out.contains(&pair) {
                    out.push(pair);
                }
            }
        }
    }
    out
}

fn read_text_ev(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn strip_cpp_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut in_line = false;
    let mut in_block = false;
    let mut in_string: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if in_line {
            if c == '\n' {
                in_line = false;
                out.push('\n');
            }
            i += 1;
            continue;
        }
        if in_block {
            if c == '*' && next == Some('/') {
                in_block = false;
                i += 2;
            } else {
                if c == '\n' {
                    out.push('\n');
                }
                i += 1;
            }
            continue;
        }
        if let Some(quote) = in_string {
            out.push(c);
            if c == '\\' {
                if let Some(n) = next {
                    out.push(n);
                    i += 2;
                    continue;
                }
            } else if c == quote {
                in_string = None;
            }
            i += 1;
            continue;
        }
        if c == '/' && next == Some('/') {
            in_line = true;
            i += 2;
            continue;
        }
        if c == '/' && next == Some('*') {
            in_block = true;
            i += 2;
            continue;
        }
        if c == '"' || c == '\'' {
            in_string = Some(c);
        }
        out.push(c);
        i += 1;
    }
    out
}

fn split_cpp_top_level(inner: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_string: Option<char> = None;
    let mut escape = false;
    for ch in inner.chars() {
        if let Some(quote) = in_string {
            cur.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == quote {
                in_string = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_string = Some(ch);
                cur.push(ch);
            }
            '{' | '(' | '[' => {
                depth += 1;
                cur.push(ch);
            }
            '}' | ')' | ']' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

fn valid_cpp_token(token: &str) -> bool {
    let t = token.trim();
    if t.is_empty() {
        return false;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let mut chars = t.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Extract simple numeric/identifier `#define` and `constexpr`/`static const`
/// values plus the file that defined them (first definition wins).
fn collect_cpp_defines(
    component_dir: &Path,
) -> Result<(BTreeMap<String, (String, String)>, Vec<PathBuf>)> {
    let mut files = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                walk(&path, out)?;
            } else if path.is_file() {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                if matches!(ext.as_str(), "h" | "hpp" | "cpp" | "c" | "cc") {
                    out.push(path);
                }
            }
        }
        Ok(())
    }
    walk(component_dir, &mut files)?;
    let mut defs: BTreeMap<String, (String, String)> = BTreeMap::new();
    for path in &files {
        let rel = path
            .strip_prefix(component_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = strip_cpp_comments(&read_text_ev(path)?);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("#define") {
                if !rest.starts_with(char::is_whitespace) {
                    continue;
                }
                let rest = rest.trim_start();
                let name_end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                let name = &rest[..name_end];
                if name.is_empty() {
                    continue;
                }
                let after = &rest[name_end..];
                if after.starts_with('(') {
                    continue; // function-like macro
                }
                let value = after.trim();
                if value.is_empty() || value.contains(char::is_whitespace) {
                    continue;
                }
                if valid_cpp_token(value) {
                    defs.entry(name.to_string())
                        .or_insert_with(|| (value.to_string(), rel.clone()));
                }
            } else if trimmed.contains("constexpr") || trimmed.contains("static const") {
                let Some(eq) = trimmed.find('=') else {
                    continue;
                };
                let Some(semi) = trimmed[eq + 1..].find(';') else {
                    continue;
                };
                let lhs = trimmed[..eq].trim();
                let rhs = trimmed[eq + 1..eq + 1 + semi].trim();
                if !valid_cpp_token(rhs) {
                    continue;
                }
                let name = lhs
                    .split_whitespace()
                    .last()
                    .unwrap_or("")
                    .trim_matches('*');
                if name.is_empty()
                    || !name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    continue;
                }
                defs.entry(name.to_string())
                    .or_insert_with(|| (rhs.to_string(), rel.clone()));
            }
        }
    }
    Ok((defs, files))
}

fn resolve_cpp_define(
    defs: &BTreeMap<String, (String, String)>,
    raw: &str,
) -> Option<String> {
    let token = raw.trim();
    if valid_cpp_token(token) && token.starts_with("0x") || token.starts_with("0X") {
        return Some(token.to_string());
    }
    let mut current = token.to_string();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut resolved = false;
    for _ in 0..4 {
        if let Some((value, _)) = defs.get(&current) {
            if !seen.insert(current.clone()) {
                break;
            }
            current = value.clone();
            resolved = true;
        } else {
            break;
        }
    }
    if resolved && valid_cpp_token(&current) {
        Some(current)
    } else if token.chars().all(|c| c.is_ascii_digit()) && !token.is_empty() {
        Some(token.to_string())
    } else {
        None
    }
}

fn expand_cpp_define(defs: &BTreeMap<String, (String, String)>, raw: &str) -> String {
    let mut current = raw.trim().to_string();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for _ in 0..4 {
        if !seen.insert(current.clone()) {
            break;
        }
        if let Some((value, _)) = defs.get(&current) {
            current = value.clone();
        } else {
            break;
        }
    }
    current
}

fn service_for_kind(kind: &str, kind_raw: &str) -> String {
    let resolved = kind.trim();
    let raw = kind_raw.trim();
    let upper = resolved.to_ascii_uppercase();
    if let Some(hex) = upper.strip_prefix("0X") {
        if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(value) = u32::from_str_radix(hex, 16) {
                return format!("{:02X}", value & 0xFF);
            }
        }
    }
    if upper.chars().all(|c| c.is_ascii_digit()) && !upper.is_empty() {
        if let Ok(value) = upper.parse::<u32>() {
            return format!("{:02X}", value & 0xFF);
        }
    }
    let upper_raw = raw.to_ascii_uppercase();
    let combined = format!("{upper} {upper_raw}");
    if combined.contains("READDATA")
        || combined.contains("OBDIIEXTENDED")
        || (upper_raw == "UDS_READ" || upper_raw == "UDS_READ16")
    {
        return "22".to_string();
    }
    if combined.contains("OBDIIGROUP") || upper_raw == "UDS_READ8" {
        return "21".to_string();
    }
    if combined.contains("OBDIICURRENT") {
        return "01".to_string();
    }
    if combined.contains("OBDIIVEHICLE") {
        return "09".to_string();
    }
    if combined.contains("OBDIISESSION") {
        return "10".to_string();
    }
    if combined.contains("TESTERPRESENT") {
        return "3E".to_string();
    }
    if combined.contains("ROUTINECONTROL") {
        return "31".to_string();
    }
    if combined.contains("IOCONTROL") {
        return "2F".to_string();
    }
    if combined.contains("OBDII_1A") {
        return "1A".to_string();
    }
    String::new()
}

/// One static `OvmsPoller::poll_pid_t` table row extracted from OVMS C++.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OvmsPollEntry {
    pub component: String,
    pub file: String,
    pub tx: String,
    pub tx_value: Option<String>,
    pub rx: String,
    pub rx_value: Option<String>,
    pub kind: String,
    pub kind_raw: String,
    pub service: String,
    pub pid: String,
    pub pid_value: Option<String>,
    pub timing: String,
    pub bus: String,
    pub addressing: String,
}

impl OvmsPollEntry {
    pub fn to_json(&self) -> Json {
        let opt = |v: &Option<String>| match v {
            Some(s) => Json::String(s.clone()),
            None => Json::Null,
        };
        Json::Object(vec![
            ("component".into(), Json::String(self.component.clone())),
            ("file".into(), Json::String(self.file.clone())),
            ("tx".into(), Json::String(self.tx.clone())),
            ("tx_value".into(), opt(&self.tx_value)),
            ("rx".into(), Json::String(self.rx.clone())),
            ("rx_value".into(), opt(&self.rx_value)),
            ("kind".into(), Json::String(self.kind.clone())),
            ("kind_raw".into(), Json::String(self.kind_raw.clone())),
            ("service".into(), Json::String(self.service.clone())),
            ("pid".into(), Json::String(self.pid.clone())),
            ("pid_value".into(), opt(&self.pid_value)),
            ("timing".into(), Json::String(self.timing.clone())),
            ("bus".into(), Json::String(self.bus.clone())),
            ("addressing".into(), Json::String(self.addressing.clone())),
        ])
    }

    pub fn matches(&self, lower_query: &str) -> bool {
        let fields = [
            &self.component,
            &self.file,
            &self.tx,
            &self.kind,
            &self.kind_raw,
            &self.service,
            &self.pid,
            &self.timing,
            &self.bus,
            &self.addressing,
        ];
        if fields
            .iter()
            .any(|f| f.to_ascii_lowercase().contains(lower_query))
        {
            return true;
        }
        for opt in [&self.tx_value, &self.rx_value, &self.pid_value] {
            if let Some(v) = opt {
                if v.to_ascii_lowercase().contains(lower_query) {
                    return true;
                }
            }
        }
        false
    }
}

/// One DID-style numeric constant defined in an OVMS component (`*_DID_*`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OvmsDidDef {
    pub component: String,
    pub file: String,
    pub name: String,
    pub value: String,
}

impl OvmsDidDef {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("component".into(), Json::String(self.component.clone())),
            ("file".into(), Json::String(self.file.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("value".into(), Json::String(self.value.clone())),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OvmsComponent {
    pub component: String,
    pub source_files: usize,
    pub vehicle_sources: usize,
    pub poll_entries: Vec<OvmsPollEntry>,
    pub did_defs: Vec<OvmsDidDef>,
}

impl OvmsComponent {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("component".into(), Json::String(self.component.clone())),
            ("source_files".into(), Json::Number(self.source_files as f64)),
            (
                "vehicle_sources".into(),
                Json::Number(self.vehicle_sources as f64),
            ),
            (
                "poll_entries".into(),
                Json::Number(self.poll_entries.len() as f64),
            ),
            ("did_defs".into(), Json::Number(self.did_defs.len() as f64)),
        ])
    }
}

/// Extracted OVMS v3 vehicle module index (poll tables + DID constants).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OvmsVehicleIndex {
    pub root: String,
    pub components: Vec<OvmsComponent>,
    pub source_files: usize,
    pub vehicle_sources: usize,
}

impl OvmsVehicleIndex {
    pub fn poll_count(&self) -> usize {
        self.components
            .iter()
            .map(|c| c.poll_entries.len())
            .sum()
    }

    pub fn did_def_count(&self) -> usize {
        self.components.iter().map(|c| c.did_defs.len()).sum()
    }

    pub fn components_with_polls(&self) -> usize {
        self.components
            .iter()
            .filter(|c| !c.poll_entries.is_empty())
            .count()
    }

    pub fn service_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for component in &self.components {
            for entry in &component.poll_entries {
                if !entry.service.is_empty() {
                    *counts.entry(entry.service.clone()).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    pub fn summary_json(&self) -> Json {
        let services = self
            .service_counts()
            .into_iter()
            .map(|(k, v)| (k, Json::Number(v as f64)))
            .collect();
        Json::Object(vec![
            ("root".into(), Json::String(self.root.clone())),
            ("components".into(), Json::Number(self.components.len() as f64)),
            (
                "source_files".into(),
                Json::Number(self.source_files as f64),
            ),
            (
                "vehicle_sources".into(),
                Json::Number(self.vehicle_sources as f64),
            ),
            ("poll_entries".into(), Json::Number(self.poll_count() as f64)),
            (
                "components_with_polls".into(),
                Json::Number(self.components_with_polls() as f64),
            ),
            ("did_defs".into(), Json::Number(self.did_def_count() as f64)),
            ("services".into(), Json::Object(services)),
        ])
    }

    pub fn find_component(&self, query: &str) -> Option<&OvmsComponent> {
        let wanted = query.trim();
        let bare = wanted.strip_prefix("vehicle_").unwrap_or(wanted);
        self.components.iter().find(|c| {
            c.component.eq_ignore_ascii_case(wanted)
                || c.component
                    .strip_prefix("vehicle_")
                    .is_some_and(|name| name.eq_ignore_ascii_case(bare))
        })
    }

    pub fn search_polls(&self, query: &str, limit: usize) -> Vec<&OvmsPollEntry> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for component in &self.components {
            for entry in &component.poll_entries {
                if q.is_empty() || entry.matches(&q) {
                    out.push(entry);
                    if limit > 0 && out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    pub fn search_did_defs(&self, query: &str, limit: usize) -> Vec<&OvmsDidDef> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for component in &self.components {
            for def in &component.did_defs {
                if q.is_empty()
                    || def.component.to_ascii_lowercase().contains(&q)
                    || def.file.to_ascii_lowercase().contains(&q)
                    || def.name.to_ascii_lowercase().contains(&q)
                    || def.value.to_ascii_lowercase().contains(&q)
                {
                    out.push(def);
                    if limit > 0 && out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}

fn find_dir_ev(root: &Path, name: &str) -> Option<PathBuf> {
    if root
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
    {
        return Some(root.to_path_buf());
    }
    let entries = std::fs::read_dir(root).ok()?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in &paths {
        if path.is_dir() {
            if let Some(found) = find_dir_ev(path, name) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_files_ev(dir: &Path, filter: fn(&Path) -> bool) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn walk(dir: &Path, filter: fn(&Path) -> bool, out: &mut Vec<PathBuf>) -> Result<()> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                walk(&path, filter, out)?;
            } else if path.is_file() && filter(&path) {
                out.push(path);
            }
        }
        Ok(())
    }
    walk(dir, filter, &mut out)?;
    Ok(out)
}

fn parse_ovms_polls_in_file(
    component: &str,
    rel_file: &str,
    text: &str,
    defs: &BTreeMap<String, (String, String)>,
) -> Vec<OvmsPollEntry> {
    let stripped = strip_cpp_comments(text);
    let chars: Vec<char> = stripped.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] != '{' {
            i += 1;
            continue;
        }
        let mut depth = 1i32;
        let mut j = i + 1;
        let mut in_string: Option<char> = None;
        let mut escape = false;
        while j < chars.len() && depth > 0 {
            let ch = chars[j];
            if let Some(quote) = in_string {
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == quote {
                    in_string = None;
                }
            } else if ch == '"' || ch == '\'' {
                in_string = Some(ch);
            } else if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
            j += 1;
        }
        if depth != 0 {
            break;
        }
        let inner: String = chars[i + 1..j - 1].iter().collect();
        let fields = split_cpp_top_level(&inner);
        let mut parsed: Option<(
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        )> = None;
        if (fields.len() == 7 || fields.len() == 8)
            && !fields[0].contains('{')
            && !fields[2].contains('{')
        {
            let kind_raw = fields[2].trim();
            if kind_raw.starts_with("VEHICLE_POLL_TYPE_") || kind_raw.starts_with("UDS_") {
                parsed = Some((
                    fields[0].trim().to_string(),
                    fields[1].trim().to_string(),
                    kind_raw.to_string(),
                    fields[3].trim().to_string(),
                    fields[4].trim().to_string(),
                    fields[5].trim().to_string(),
                    fields.get(6).map(|s| s.trim().to_string()).unwrap_or_default(),
                ));
            }
        } else if fields.len() == 6
            && !fields[0].contains('{')
            && !fields[1].contains('{')
        {
            let kind_raw = fields[1].trim();
            if kind_raw.starts_with("UDS_") || kind_raw.starts_with("VEHICLE_POLL_TYPE_") {
                parsed = Some((
                    fields[0].trim().to_string(),
                    String::new(),
                    kind_raw.to_string(),
                    fields[2].trim().to_string(),
                    fields[3].trim().to_string(),
                    fields[4].trim().to_string(),
                    fields[5].trim().to_string(),
                ));
            }
        }
        if let Some((tx, rx, kind_raw, pid, timing, bus, addressing)) = parsed {
            let kind = expand_cpp_define(defs, &kind_raw);
            let tx_value = resolve_cpp_define(defs, &tx);
            let rx_value = if rx.is_empty() {
                None
            } else {
                resolve_cpp_define(defs, &rx)
            };
            let pid_value = resolve_cpp_define(defs, &pid);
            let service = service_for_kind(&kind, &kind_raw);
            out.push(OvmsPollEntry {
                component: component.to_string(),
                file: rel_file.to_string(),
                tx,
                tx_value,
                rx,
                rx_value,
                kind,
                kind_raw,
                service,
                pid,
                pid_value,
                timing,
                bus,
                addressing,
            });
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// Load the OVMS v3 vehicle module index under `root` (recursively finds
/// `ovms-vehicles`). Scans the 52 non-generic vehicle C++ sources plus their
/// companion sources/headers for poll tables and DID constants.
pub fn load_ovms_index(root: &str) -> Result<OvmsVehicleIndex> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let ovms = find_dir_ev(base, "ovms-vehicles")
        .ok_or_else(|| Error::Io(format!("ovms-vehicles directory not found under {root}")))?;
    let components_dir = ovms
        .join("vehicle")
        .join("OVMS.V3")
        .join("components");
    if !components_dir.is_dir() {
        return Err(Error::Io(format!(
            "components directory not found under {}",
            ovms.display()
        )));
    }
    const GENERIC: [&str; 4] = [
        "vehicle_demo",
        "vehicle_none",
        "vehicle_obdii",
        "vehicle_zombie_vcu",
    ];
    let mut entries: Vec<(String, PathBuf)> = std::fs::read_dir(&components_dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", components_dir.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            name.starts_with("vehicle_").then_some((name, p))
        })
        .filter(|(name, _)| !GENERIC.contains(&name.as_str()))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut components = Vec::new();
    let mut total_sources = 0usize;
    let mut total_vehicle_sources = 0usize;
    for (name, dir) in entries {
        let (defs, _code_files) = collect_cpp_defines(&dir)?;
        let src_dir = dir.join("src");
        let mut cpp_files = Vec::new();
        if src_dir.is_dir() {
            cpp_files = collect_files_ev(&src_dir, |p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
            })?;
        }
        let vehicle_sources = cpp_files
            .iter()
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("vehicle_") && n.ends_with(".cpp"))
            })
            .count();
        let mut poll_entries = Vec::new();
        for path in &cpp_files {
            let rel = path
                .strip_prefix(&dir)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let text = read_text_ev(path)?;
            poll_entries.extend(parse_ovms_polls_in_file(&name, &rel, &text, &defs));
        }
        let mut did_defs: Vec<OvmsDidDef> = defs
            .iter()
            .filter(|(name, (value, _))| {
                name.to_ascii_uppercase().contains("DID")
                    && (value.starts_with("0x") || value.starts_with("0X"))
            })
            .map(|(name, (value, file))| OvmsDidDef {
                component: name_component(&dir),
                file: file.clone(),
                name: name.clone(),
                value: value.clone(),
            })
            .collect();
        did_defs.sort_by(|a, b| a.name.cmp(&b.name));
        total_sources += cpp_files.len();
        total_vehicle_sources += vehicle_sources;
        components.push(OvmsComponent {
            component: name,
            source_files: cpp_files.len(),
            vehicle_sources,
            poll_entries,
            did_defs,
        });
    }
    Ok(OvmsVehicleIndex {
        root: root.to_string(),
        components,
        source_files: total_sources,
        vehicle_sources: total_vehicle_sources,
    })
}

fn name_component(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One PID entry of an Iternio/ABRP EV OBD profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IternioPid {
    pub key: String,
    pub equation: String,
    pub command: String,
    pub ecu: String,
    pub kind: String,
    pub unit: String,
    pub min: String,
    pub max: String,
    pub label: String,
    pub header: String,
}

impl IternioPid {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("key".into(), Json::String(self.key.clone())),
            ("equation".into(), Json::String(self.equation.clone())),
            ("command".into(), Json::String(self.command.clone())),
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("type".into(), Json::String(self.kind.clone())),
            ("unit".into(), Json::String(self.unit.clone())),
            ("min".into(), Json::String(self.min.clone())),
            ("max".into(), Json::String(self.max.clone())),
            ("label".into(), Json::String(self.label.clone())),
            ("header".into(), Json::String(self.header.clone())),
        ])
    }
}

/// One parsed Iternio EV OBD profile JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IternioProfile {
    pub path: String,
    pub name: String,
    pub protocol: String,
    pub init_commands: Vec<String>,
    pub data_commands: Vec<String>,
    pub pids: Vec<IternioPid>,
}

impl IternioProfile {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("path".into(), Json::String(self.path.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("protocol".into(), Json::String(self.protocol.clone())),
            (
                "init_commands".into(),
                Json::Array(
                    self.init_commands
                        .iter()
                        .map(|c| Json::String(c.clone()))
                        .collect(),
                ),
            ),
            (
                "data_commands".into(),
                Json::Array(
                    self.data_commands
                        .iter()
                        .map(|c| Json::String(c.clone()))
                        .collect(),
                ),
            ),
            (
                "pids".into(),
                Json::Array(self.pids.iter().map(IternioPid::to_json).collect()),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IternioCarMapEntry {
    pub key: String,
    pub supports: Vec<String>,
    pub pids: String,
}

impl IternioCarMapEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("key".into(), Json::String(self.key.clone())),
            (
                "supports".into(),
                Json::Array(
                    self.supports
                        .iter()
                        .map(|s| Json::String(s.clone()))
                        .collect(),
                ),
            ),
            ("pids".into(), Json::String(self.pids.clone())),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IternioDataset {
    pub profiles: Vec<IternioProfile>,
    pub car_map: Vec<IternioCarMapEntry>,
}

impl IternioDataset {
    pub fn pid_count(&self) -> usize {
        self.profiles.iter().map(|p| p.pids.len()).sum()
    }

    pub fn data_command_count(&self) -> usize {
        self.profiles.iter().map(|p| p.data_commands.len()).sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("profiles".into(), Json::Number(self.profiles.len() as f64)),
            ("pids".into(), Json::Number(self.pid_count() as f64)),
            (
                "data_commands".into(),
                Json::Number(self.data_command_count() as f64),
            ),
            (
                "car_map".into(),
                Json::Number(self.car_map.len() as f64),
            ),
        ])
    }

    pub fn find_profile(&self, query: &str) -> Option<&IternioProfile> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        self.profiles.iter().find(|p| {
            p.path.to_ascii_lowercase().contains(&q)
                || p.name.to_ascii_lowercase().contains(&q)
        })
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&IternioProfile> {
        let q = query.trim().to_ascii_lowercase();
        self.profiles
            .iter()
            .filter(|p| {
                if q.is_empty() {
                    return true;
                }
                p.path.to_ascii_lowercase().contains(&q)
                    || p.name.to_ascii_lowercase().contains(&q)
                    || p.protocol.to_ascii_lowercase().contains(&q)
                    || p.pids.iter().any(|pid| {
                        pid.key.to_ascii_lowercase().contains(&q)
                            || pid.command.to_ascii_lowercase().contains(&q)
                            || pid.ecu.to_ascii_lowercase().contains(&q)
                            || pid.equation.to_ascii_lowercase().contains(&q)
                    })
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }
}

fn get_ci<'a>(object: &'a Json, name: &str) -> Option<&'a Json> {
    let Json::Object(entries) = object else {
        return None;
    };
    entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v)
}

fn json_scalar_string(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(s)) => s.trim().to_string(),
        Some(Json::Number(n)) => {
            if n.fract() == 0.0 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            }
        }
        Some(Json::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn string_list(value: Option<&Json>) -> Vec<String> {
    let collect_array = |arr: &[Json]| -> Vec<String> {
        arr.iter()
            .filter_map(Json::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    match value {
        Some(Json::Array(items)) => collect_array(items),
        Some(obj @ Json::Object(_)) => {
            let command = get_ci(obj, "command").or_else(|| get_ci(obj, "commands"));
            match command {
                Some(Json::Array(items)) => collect_array(items),
                Some(Json::String(s)) => vec![s.trim().to_string()],
                _ => Vec::new(),
            }
        }
        Some(Json::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        _ => Vec::new(),
    }
}

/// Parse one Iternio EV OBD profile JSON (`path` stored verbatim).
pub fn parse_iternio_profile_json(path: &str, text: &str) -> Result<IternioProfile> {
    let root = json::parse(text)?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "iternio profile {path}: expected JSON object"
        )));
    }
    const META: [&str; 7] = [
        "init_commands",
        "data_commands",
        "obd_protocol",
        "name",
        "description",
        "Data_Commands",
        "Init_Commands",
    ];
    let init_commands = string_list(get_ci(&root, "init_commands"));
    let data_commands = string_list(get_ci(&root, "data_commands"));
    let protocol = json_scalar_string(get_ci(&root, "obd_protocol"));
    let name = {
        let n = json_scalar_string(get_ci(&root, "name"));
        if n.is_empty() {
            path.to_string()
        } else {
            n
        }
    };
    let mut pids = Vec::new();
    if let Json::Object(entries) = &root {
        for (key, value) in entries {
            if META.iter().any(|m| m.eq_ignore_ascii_case(key)) || value.as_object().is_none() {
                continue;
            }
            let equation = {
                let e = json_scalar_string(get_ci(value, "equation"));
                if e.is_empty() {
                    json_scalar_string(get_ci(value, "formula"))
                } else {
                    e
                }
            };
            let ecu = {
                let e = json_scalar_string(get_ci(value, "ecu"));
                if e.is_empty() {
                    json_scalar_string(get_ci(value, "header"))
                } else {
                    e
                }
            };
            pids.push(IternioPid {
                key: key.clone(),
                equation,
                command: json_scalar_string(get_ci(value, "command")),
                ecu,
                kind: json_scalar_string(get_ci(value, "type")),
                unit: json_scalar_string(get_ci(value, "unit")),
                min: json_scalar_string(get_ci(value, "minValue")),
                max: json_scalar_string(get_ci(value, "maxValue")),
                label: json_scalar_string(get_ci(value, "label")),
                header: json_scalar_string(get_ci(value, "header")),
            });
        }
    }
    Ok(IternioProfile {
        path: path.to_string(),
        name,
        protocol,
        init_commands,
        data_commands,
        pids,
    })
}

/// Load all Iternio EV OBD profile JSONs plus `obdble_cars.json` under
/// `root` (recursively finds `iternio-ev-obd-pids`).
pub fn load_iternio_profiles(root: &str) -> Result<IternioDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let dir = find_dir_ev(base, "iternio-ev-obd-pids")
        .ok_or_else(|| Error::Io(format!("iternio-ev-obd-pids directory not found under {root}")))?;
    let files = collect_files_ev(&dir, |p| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    })?;
    let mut profiles = Vec::new();
    let mut car_map = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = read_text_ev(&path)?;
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("obdble_cars.json"))
        {
            let root_value = json::parse(&text)?;
            if let Json::Object(entries) = root_value {
                for (key, value) in entries {
                    let supports = string_list(get_ci(&value, "supports"));
                    let pids = json_scalar_string(get_ci(&value, "pids"));
                    car_map.push(IternioCarMapEntry {
                        key,
                        supports,
                        pids,
                    });
                }
            }
        } else {
            profiles.push(parse_iternio_profile_json(&rel, &text)?);
        }
    }
    Ok(IternioDataset { profiles, car_map })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    struct TempTree(PathBuf);

    impl TempTree {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "openlaunch-oem-ev-{tag}-{}-{nanos}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempTree(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn str_path(&self) -> String {
            self.0.to_string_lossy().to_string()
        }

        fn write(&self, rel: &str, data: &[u8]) {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&path, data).unwrap();
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_dir() {
                collect_files(&path, out);
            } else if meta.file_type().is_file() {
                out.push(path);
            } else if meta.file_type().is_symlink() {
                if std::fs::metadata(&path).is_ok_and(|target| target.is_file()) {
                    out.push(path);
                }
            }
        }
    }

    const DBC_FIXTURE: &str = r#"
VERSION ""

NS_ :
    CM_
    BA_
    BO_TX_BU_
    SG_MUL_VAL_

BS_:

BU_: ECM ECU

BO_ 256 EngineData: 8 ECM
 SG_ EngineSpeed : 7|16@1+ (0.25,0) [0|16383.75] "rpm" ECM
 SG_ EngineTemp m0 : 23|8@1- (1,-40) [-40|215] "degC" ECM
 SG_ Throttle : 24|8@0+ (0.1,0) [0|25.5] "%" ECU

BO_ 257 BodyData: 4 ECU
 SG_ DoorOpen : 0|1@0+ (1,0) [0|1] "" ECU

CM_ SG_ 256 EngineSpeed "Engine speed";
"#;

    /// Trimmed OBDb v3-shaped fixture: 3 commands, 5 signals, 3 battery hits
    /// (SOH / SOC / CELL_V); RPM and EVC_STATE are non-battery.
    const OBDB_FIXTURE: &str = r#"{
  "notice": "test file",
  "commands": [
    {"hdr": "79B", "rax": "7BB", "cmd": {"21": "61"}, "signals": [
      {"id": "LEAF_HVBAT_SOH", "path": "Battery", "name": "High voltage battery health",
       "fmt": {"len": 8, "unit": "percent"}},
      {"id": "RPM", "path": "Engine", "name": "Engine speed",
       "fmt": {"len": 16, "div": 4, "unit": "rpm"}}
    ]},
    {"hdr": "7E4", "rax": "7EC", "cmd": {"22": "2001"}, "signals": [
      {"id": "EVC_STATE", "path": "Drive", "name": "State",
       "fmt": {"len": 8, "unit": "offon"}},
      {"id": "LEAF_SOC", "path": "Battery", "name": "State of charge",
       "fmt": {"len": 16, "div": 100, "unit": "percent"}}
    ]},
    {"hdr": "79B", "rax": "7BB", "cmd": {"21": "01"}, "signals": [
      {"id": "LEAF_CELL_1_V", "path": "Battery.Cells", "name": "Cell 1 voltage",
       "fmt": {"len": 16, "div": 1000, "unit": "volts"}}
    ]}
  ]
}"#;

    /// 1 command, 1 signal, 1 battery hit.
    const OBDB_SMALL: &str = r#"{"commands":[
      {"hdr":"79B","rax":"7BB","cmd":{"21":"01"},"signals":[
        {"id":"PACK_KWH","path":"Battery","name":"Pack energy",
         "fmt":{"len":8,"unit":"kWh"}}]}]}"#;

    #[test]
    fn catalog_invariants() {
        assert!(
            EV_MODELS.len() >= 10,
            "expected at least 10 EV model families"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 5, "expected at least 5 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            EV_MODELS
                .iter()
                .filter(|m| m.tier == EvTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            EV_MODELS
                .iter()
                .filter(|m| m.tier == EvTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), EV_MODELS.len());

        let allowed_brands = ["tata", "renault", "nissan"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in EV_MODELS {
            assert!(ids.insert(model.id), "duplicate id {}", model.id);
            assert!(
                allowed_brands.contains(&model.brand),
                "unexpected brand {} for {}",
                model.brand,
                model.id
            );
            brands.insert(model.brand);
            assert!(!model.model.trim().is_empty());
            assert!(!model.platform.trim().is_empty());
            assert!(
                model
                    .id
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'),
                "id is not lowercase-kebab: {}",
                model.id
            );
            assert!(!model.id.starts_with('-') && !model.id.ends_with('-'));
            assert!(!model.id.contains("--"));
            assert!(
                model.id.starts_with(&format!("{}-", model.brand)),
                "id {} should be prefixed with brand {}",
                model.id,
                model.brand
            );
            let start_year: u32 = model
                .years
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or_else(|_| panic!("years should start with a year: {}", model.years));
            assert!(
                (2010..=2025).contains(&start_year),
                "year start {} out of range for {}",
                start_year,
                model.id
            );
            assert!(
                model.years.contains('–'),
                "years should be a range: {}",
                model.years
            );
            assert_eq!(model_by_id(model.id), Some(model));
            assert_eq!(model_by_id(&model.id.to_ascii_uppercase()), Some(model));
            assert_eq!(model_by_id(&format!("  {}  ", model.id)), Some(model));
            assert!(models_by_brand(model.brand).iter().any(|m| m.id == model.id));
            assert!(models_by_brand(&model.brand.to_ascii_uppercase())
                .iter()
                .any(|m| m.id == model.id));
        }
        assert_eq!(brands.len(), 3);
        assert!(
            brands.contains("tata") && brands.contains("renault") && brands.contains("nissan")
        );
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("toyota").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "tata-nexon-ev",
            "renault-zoe-ph1",
            "renault-zoe-ph2",
            "nissan-leaf-ze0",
            "nissan-leaf-ze1",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, EvTier::A, "{id} should be Tier A");
        }
        for id in [
            "tata-nexon-ev-max",
            "tata-tiago-ev",
            "tata-punch-ev",
            "renault-zoe-e-tech",
            "nissan-leaf-40kwh",
            "nissan-leaf-62kwh",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, EvTier::B, "{id} should be Tier B");
        }
        // Year anchors from the WP4 #14 brief.
        assert_eq!(model_by_id("tata-nexon-ev").unwrap().years, "2020–2025");
        assert_eq!(model_by_id("tata-nexon-ev-max").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("tata-tiago-ev").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("tata-punch-ev").unwrap().years, "2024–2025");
        assert_eq!(model_by_id("renault-zoe-ph1").unwrap().years, "2012–2019");
        assert_eq!(model_by_id("renault-zoe-ph2").unwrap().years, "2019–2024");
        assert_eq!(
            model_by_id("renault-zoe-e-tech").unwrap().years,
            "2020–2024"
        );
        assert_eq!(model_by_id("nissan-leaf-ze0").unwrap().years, "2010–2017");
        assert_eq!(model_by_id("nissan-leaf-ze1").unwrap().years, "2017–2024");
        assert_eq!(
            model_by_id("nissan-leaf-40kwh").unwrap().years,
            "2017–2024"
        );
        assert_eq!(
            model_by_id("nissan-leaf-62kwh").unwrap().years,
            "2017–2024"
        );
        assert_eq!(EvTier::A.as_str(), "A");
        assert_eq!(EvTier::B.as_str(), "B");
    }

    #[test]
    fn scan_ev_dir_aggregates_dbc_caruspex_obdb_pids_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"GPL-3.0");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/leaf.csv", b"Name,ShortName,ModeAndPID\nSOC,SOC,2101\n");
        tree.write("caruspex/LICENSE", b"MIT");
        tree.write("caruspex/nested/zoe.csv", b"# note\n");
        // OBDb: two valid signalsets, one malformed JSON (still counted as an
        // obdb file), plus yaml/README notes that stay other.
        tree.write(
            "obdb/Nissan-Leaf/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Nissan-Leaf/generations.yaml", b"generations: []\n");
        tree.write("obdb/Nissan-Leaf/README.md", b"notes");
        tree.write(
            "obdb/Renault-ZOE/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // PID CSV: header + 2 rows; no header + 3 rows; uppercase CSV header
        // + 1 row. A YAML note under pids stays other.
        tree.write(
            "pids/leaf.csv",
            b"# comment\nName,ShortName,ModeAndPID\nSOC,SOC,2101\nSOH,SOH,2161\n\n",
        );
        tree.write("pids/raw.csv", b"2101,SOC\n2161,SOH\n2201,PACK_V\n");
        tree.write("pids/UPPER.CSV", b"PID,Value\n010C,RPM\n");
        tree.write("pids/notes.yaml", b"leaf_pids: []\n");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/nissan.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/zoe.json", b"{\"P33E2\":\"Battery temp\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("refs/zoe.txt", b"reference note");

        let root = tree.str_path();
        let sources = scan_ev_dir(&root).unwrap();
        assert_eq!(
            sources,
            EvSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 3,
                obdb_files: 3,
                obdb_commands: 4,
                obdb_signals: 6,
                battery_signals: 4,
                pid_csv_files: 3,
                pid_csv_rows: 6,
                dtc_files: 2,
                other_files: 8,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 13);
        assert_eq!(
            json_value.get("root").and_then(Json::as_str),
            Some(root.as_str())
        );
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(3));
        assert_eq!(
            json_value.get("dbc_messages").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(
            json_value.get("dbc_signals").and_then(Json::as_u32),
            Some(8)
        );
        assert_eq!(
            json_value.get("caruspex_files").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("obdb_files").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("obdb_commands").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(
            json_value.get("obdb_signals").and_then(Json::as_u32),
            Some(6)
        );
        assert_eq!(
            json_value.get("battery_signals").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(
            json_value.get("pid_csv_files").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("pid_csv_rows").and_then(Json::as_u32),
            Some(6)
        );
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(
            json_value.get("other_files").and_then(Json::as_u32),
            Some(8)
        );

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_ev_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(
            empty_sources,
            EvSources {
                root: empty.str_path(),
                dbc_files: 0,
                dbc_messages: 0,
                dbc_signals: 0,
                caruspex_files: 0,
                obdb_files: 0,
                obdb_commands: 0,
                obdb_signals: 0,
                battery_signals: 0,
                pid_csv_files: 0,
                pid_csv_rows: 0,
                dtc_files: 0,
                other_files: 0,
            }
        );

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_ev_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_ev_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn pid_csv_row_counting_skips_comments_header_and_blanks() {
        assert_eq!(
            count_pid_csv_rows("\u{feff}# note\nName,ShortName,ModeAndPID\nSOC,SOC,2101\nSOH,SOH,2161\n\n# tail\n"),
            2
        );
        assert_eq!(count_pid_csv_rows("2101,SOC\n2161,SOH\n"), 2);
        assert_eq!(count_pid_csv_rows("ID,Value\n1,2\n"), 1);
        assert_eq!(count_pid_csv_rows("\n# only comments\n\n"), 0);
        assert_eq!(count_pid_csv_rows(""), 0);
        // Only the first data line is checked for a header; later lines that
        // happen to contain "id"/"name"/"pid" still count.
        assert_eq!(count_pid_csv_rows("headerless,row\nnamed,row\n"), 2);
    }

    #[test]
    fn ev_report_json_is_deterministic_and_carries_sources() {
        let report = ev_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(EV_MODELS.len() as u32)
        );
        assert_eq!(
            report.get("tier_a_total").and_then(Json::as_u32),
            Some(tier_a_models().len() as u32)
        );
        assert_eq!(
            report.get("tier_b_total").and_then(Json::as_u32),
            Some(tier_b_models().len() as u32)
        );

        let brands = report.get("brands").unwrap().as_array().unwrap();
        assert_eq!(brands.len(), 3);
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(brand_names, vec!["tata", "renault", "nissan"]);
        let mut sum_models = 0usize;
        let mut sum_a = 0usize;
        let mut sum_b = 0usize;
        for entry in brands {
            let brand = entry.get("brand").and_then(Json::as_str).unwrap();
            let models = entry.get("models").and_then(Json::as_u32).unwrap() as usize;
            let a = entry.get("tier_a").and_then(Json::as_u32).unwrap() as usize;
            let b = entry.get("tier_b").and_then(Json::as_u32).unwrap() as usize;
            assert_eq!(models, models_by_brand(brand).len());
            assert_eq!(
                a,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == EvTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == EvTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, EV_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 5);
        assert!(sum_models >= 10);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), EV_MODELS.len());
        for (entry, model) in models.iter().zip(EV_MODELS) {
            assert_eq!(entry.get("id").and_then(Json::as_str), Some(model.id));
            assert_eq!(
                entry.get("brand").and_then(Json::as_str),
                Some(model.brand)
            );
            assert_eq!(
                entry.get("model").and_then(Json::as_str),
                Some(model.model)
            );
            assert_eq!(
                entry.get("years").and_then(Json::as_str),
                Some(model.years)
            );
            assert_eq!(
                entry.get("platform").and_then(Json::as_str),
                Some(model.platform)
            );
            assert_eq!(
                entry.get("tier").and_then(Json::as_str),
                Some(model.tier.as_str())
            );
            assert_eq!(entry.as_object().unwrap().len(), 6);
        }
        // No invented identifiers: catalog strings only describe metadata.
        let text = json::stringify(&report);
        assert_eq!(text, json::stringify(&ev_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", EV_MODELS.len())));
        assert!(text.contains("\"brand\":\"tata\""));
        assert!(text.contains("\"brand\":\"renault\""));
        assert!(text.contains("\"brand\":\"nissan\""));
        assert!(text.contains("\"id\":\"tata-nexon-ev\""));
        assert!(text.contains("\"id\":\"renault-zoe-ph2\""));
        assert!(text.contains("\"id\":\"nissan-leaf-ze1\""));

        let sources = EvSources {
            root: "data/ev".to_string(),
            dbc_files: 6,
            dbc_messages: 100,
            dbc_signals: 800,
            caruspex_files: 14,
            obdb_files: 3,
            obdb_commands: 345,
            obdb_signals: 677,
            battery_signals: 429,
            pid_csv_files: 2,
            pid_csv_rows: 30,
            dtc_files: 8,
            other_files: 40,
        };
        let with_sources = ev_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&ev_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(EV_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/ev\",\"dbc_files\":6,\"dbc_messages\":100,\"dbc_signals\":800,\"caruspex_files\":14,\"obdb_files\":3,\"obdb_commands\":345,\"obdb_signals\":677,\"battery_signals\":429,\"pid_csv_files\":2,\"pid_csv_rows\":30,\"dtc_files\":8,\"other_files\":40}"
        ));
    }

    #[test]
    fn ev_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries for the three brands plus an already-mapped
        // manufacturer (Ford) that must never leak into the result.
        let mut db = Auto9Db::parse_json("Tata", r#"{"P0300":"Tata misfire","U1000":"Tata leaf"}"#)
            .unwrap();
        db.merge(
            &Auto9Db::parse_json("Renault", r#"{"P0300":"Renault misfire"}"#).unwrap(),
        );
        db.merge(
            &Auto9Db::parse_json(
                "Nissan",
                r#"{"P0300":"Nissan misfire","U1000":"Nissan SCP data"}"#,
            )
            .unwrap(),
        );
        db.merge(&Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap());

        // Brand mapping resolves all three brand dictionaries in order
        // (Tata, Renault, Nissan) once local DTC directories are merged.
        assert_eq!(crate::automotive9::brand_manufacturers("tata"), vec!["Tata"]);
        assert_eq!(
            crate::automotive9::brand_manufacturers("renault"),
            vec!["Renault"]
        );
        assert_eq!(
            crate::automotive9::brand_manufacturers("nissan"),
            vec!["Nissan"]
        );
        let expected = vec![
            ("Tata".to_string(), "Tata misfire".to_string()),
            ("Renault".to_string(), "Renault misfire".to_string()),
            ("Nissan".to_string(), "Nissan misfire".to_string()),
        ];
        assert_eq!(ev_dtc_lookup(&db, "P0300"), expected);
        assert_eq!(ev_dtc_lookup(&db, " p0300 "), expected);
        assert_eq!(
            ev_dtc_lookup(&db, "u1000"),
            vec![
                ("Tata".to_string(), "Tata leaf".to_string()),
                ("Nissan".to_string(), "Nissan SCP data".to_string()),
            ]
        );
        assert!(ev_dtc_lookup(&db, "P9999").is_empty());

        // Ford-only dictionary (mapped brand) is never returned for the EV
        // Tata/Renault/Nissan chain.
        let ford_only = Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap();
        assert!(ev_dtc_lookup(&ford_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Nissan", "{}").unwrap();
        assert!(ev_dtc_lookup(&empty, "P0300").is_empty());
    }

    #[test]
    fn real_data_ev_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(ev_dir) = ["data/ev", "../../data/ev"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_ev_dir(ev_dir).expect("scan data/ev");
        println!(
            "oem_ev smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_files={} obdb_commands={} obdb_signals={} battery_signals={} pid_csv_files={} pid_csv_rows={} dtc_files={} other_files={}",
            sources.root,
            sources.dbc_files,
            sources.dbc_messages,
            sources.dbc_signals,
            sources.caruspex_files,
            sources.obdb_files,
            sources.obdb_commands,
            sources.obdb_signals,
            sources.battery_signals,
            sources.pid_csv_files,
            sources.pid_csv_rows,
            sources.dtc_files,
            sources.other_files
        );
        assert!(sources.dbc_files > 0);
        assert!(sources.dbc_messages > 0);
        assert!(sources.dbc_signals > 0);
        assert!(sources.caruspex_files > 0);
        assert!(sources.obdb_files > 0);
        assert!(sources.obdb_commands > 0);
        assert!(sources.obdb_signals > 0);
        assert!(sources.battery_signals > 0);
        assert!(sources.pid_csv_files > 0);
        assert!(sources.pid_csv_rows > 0);
        assert!(sources.dtc_files > 0);

        // Print per-subdirectory counts for the gap report.
        let mut entries: Vec<PathBuf> = std::fs::read_dir(ev_dir)
            .expect("read data/ev")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_ev_dir(&path) {
                println!(
                    "oem_ev source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_files={} obdb_commands={} obdb_signals={} battery_signals={} pid_csv_files={} pid_csv_rows={} dtc_files={} other_files={}",
                    entry.file_name().unwrap_or_default().to_string_lossy(),
                    counts.dbc_files,
                    counts.dbc_messages,
                    counts.dbc_signals,
                    counts.caruspex_files,
                    counts.obdb_files,
                    counts.obdb_commands,
                    counts.obdb_signals,
                    counts.battery_signals,
                    counts.pid_csv_files,
                    counts.pid_csv_rows,
                    counts.dtc_files,
                    counts.other_files
                );
            }
        }

        // Per-file parse check for every DBC and OBDb signalset.
        let mut files = Vec::new();
        collect_files(Path::new(ev_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(ev_dir))
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            match extension_lower(path).as_deref() {
                Some("dbc") => {
                    let parsed = read_text_lossy(path)
                        .and_then(|text| DbcDatabase::parse(&text).ok())
                        .map(|db| {
                            (
                                db.messages.len(),
                                db.messages.iter().map(|m| m.signals.len()).sum::<usize>(),
                            )
                        });
                    match parsed {
                        Some((messages, signals)) => {
                            dbc_parsed += 1;
                            println!("oem_ev dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_ev dbc: {rel} PARSE_FAILED")
                        }
                    }
                }
                Some("json") if under_named_dir(path, "obdb") => {
                    let parsed = read_text_lossy(path)
                        .and_then(|text| ObdbFile::parse(&text).ok())
                        .map(|file| {
                            (
                                file.commands.len(),
                                file.commands.iter().map(|c| c.signals.len()).sum::<usize>(),
                                obdb_battery_count(&file),
                            )
                        });
                    match parsed {
                        Some((commands, signals, battery)) => {
                            obdb_parsed += 1;
                            if commands == 0 {
                                obdb_empty += 1;
                                println!(
                                    "oem_ev obdb: {rel} EMPTY commands=0 signals={signals} battery_signals={battery}"
                                );
                            } else {
                                println!(
                                    "oem_ev obdb: {rel} commands={commands} signals={signals} battery_signals={battery}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_ev obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_ev parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local EV DBC files parse");
        assert_eq!(obdb_failed, 0, "all local EV OBDb signalsets parse");
        assert_eq!(obdb_parsed, sources.obdb_files);

        // Local OBDb Leaf signalset already in the shared data/ tree: print a
        // read-only parse summary (never copied into data/ev/).
        if let Some(leaf_path) = [
            "data/obdb/nissan-leaf.json",
            "../../data/obdb/nissan-leaf.json",
        ]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        {
            let text = std::fs::read_to_string(leaf_path).expect("read local obdb leaf");
            let file = ObdbFile::parse(&text).expect("parse local obdb leaf");
            let commands = file.commands.len();
            let signals: usize = file.commands.iter().map(|c| c.signals.len()).sum();
            let battery = obdb_battery_count(&file);
            let obdb_battery = file.battery_signals().len();
            println!(
                "oem_ev local obdb leaf: path={leaf_path} commands={commands} signals={signals} battery_signals={battery} obdb_battery_signals={obdb_battery}"
            );
            assert!(commands > 0);
            assert!(signals > 0);
            assert!(battery > 0);
            assert!(obdb_battery > 0);
        }

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        let p0300 = ev_dtc_lookup(&auto9, "P0300");
        let u1000 = ev_dtc_lookup(&auto9, "U1000");
        let p0a0d = ev_dtc_lookup(&auto9, "P0A0D");
        println!(
            "oem_ev auto9: dir={} total={} manufacturers={} Nissan={:?} Tata={:?} Renault={:?} P0300={:?} U1000={:?} P0A0D={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("Nissan"),
            auto9.manufacturer_codes("Tata"),
            auto9.manufacturer_codes("Renault"),
            p0300,
            u1000,
            p0a0d
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        assert_eq!(auto9.manufacturer_codes("Nissan"), Some(3409));
        assert_eq!(auto9.manufacturer_codes("Tata"), None);
        assert_eq!(auto9.manufacturer_codes("Renault"), None);
        assert_eq!(
            p0300,
            vec![(
                "Nissan".to_string(),
                "Random/Multiple Cylinder Misfire Detected".to_string()
            )]
        );
        assert_eq!(
            u1000,
            vec![(
                "Nissan".to_string(),
                "SCP (J1850) Invalid or Missing Data for Primary Id".to_string()
            )]
        );
        assert!(p0a0d.is_empty(), "Leaf-specific DTC not in Automotive-9");
        assert!(ev_dtc_lookup(&auto9, "P99999").is_empty());
    }

    #[test]
    fn nexon_zoeweb_canze_parsers_and_simulator_smoke() {
        let nexon_fixture = r#"[
          {"ParameterID":1,"ServiceId":"0x22","DidHex":"0x3402","ParameterName":"State of Charge",
           "ValueParameters":[{"ParameterName":"SOC"},{"ParameterName":"SOH"}],
           "ByteParameters":[{"ParameterName":"B1"}]},
          {"ParameterID":2,"ServiceId":"0x19","DidHex":"0x3402","ParameterName":"ReadDTCInformation",
           "ValueParameters":[],"ByteParameters":[]}
        ]"#;
        let n = parse_nexon_tds20_json("BMS", nexon_fixture).unwrap();
        assert_eq!(n.ecu, "BMS");
        assert_eq!(n.items, 2);
        assert_eq!(n.read_22_items, 1);
        assert_eq!(n.other_service_items, 1);
        assert_eq!(n.value_params, 2);
        assert_eq!(n.byte_params, 1);
        assert_eq!(n.dids, vec!["0x3402".to_string()]);
        assert_eq!(n.to_json().get("unique_dids").and_then(Json::as_u32), Some(1));
        assert!(parse_nexon_tds20_json("BMS", "{}").is_err());
        assert!(parse_nexon_tds20_json("BMS", "not json").is_err());

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ev-local-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let assets = tmp.join("zoeweb").join("assets");
        std::fs::create_dir_all(assets.join("ZOE")).unwrap();
        std::fs::create_dir_all(assets.join("Twizy")).unwrap();
        std::fs::write(
            assets.join("ZOE").join("EVC_Dtcs.csv"),
            "# comment\n0022,Mastervac\n0023,Pump\n",
        )
        .unwrap();
        std::fs::write(
            assets.join("ZOE").join("EVC_Fields.csv"),
            "# header\n,7EC,0,0,1,0,0,,1081,5081,ff,A\n,7EC,0,0,1,0,0,,1085,5085,ff,B\n",
        )
        .unwrap();
        std::fs::write(
            assets.join("ZOE").join("EVC_Tests.csv"),
            "00,Device failure\n",
        )
        .unwrap();
        std::fs::write(
            assets.join("Twizy").join("_Fields.csv"),
            "# header\n7ec.623203.24,763,24,24,1,0,0,,999999,999999,ff,dummy\n",
        )
        .unwrap();
        let summary = load_zoeweb_summary(&tmp.to_string_lossy()).unwrap();
        assert_eq!(summary.vehicles.len(), 2);
        assert_eq!(summary.vehicles[0].vehicle, "Twizy");
        assert_eq!(summary.vehicles[0].field_rows, 1);
        assert_eq!(summary.vehicles[1].vehicle, "ZOE");
        assert_eq!(summary.vehicles[1].dtcs, 2);
        assert_eq!(summary.vehicles[1].field_rows, 2);
        assert_eq!(summary.vehicles[1].test_rows, 1);
        assert_eq!(summary.total_dtcs, 2);
        assert_eq!(summary.total_field_rows, 3);
        assert_eq!(summary.total_test_rows, 1);
        assert!(scan_zoeweb_assets("/no-such-zoeweb-dir").is_err());
        assert!(load_zoeweb_summary("/no-such-zoeweb-root").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        // Real-data smoke + ImportedTransport simulation (optional).
        for base in ["data", "../../data"] {
            let ev_dir = Path::new(base).join("ev");
            let canze_dir = Path::new(base).join("renault").join("canze");
            if !ev_dir.is_dir() {
                continue;
            }
            let ev = ev_dir.to_string_lossy().to_string();
            let nexon = load_nexon_summaries(&ev).unwrap();
            assert_eq!(nexon.len(), 8);
            assert_eq!(nexon.iter().map(|n| n.items).sum::<usize>(), 1181);
            assert_eq!(nexon.iter().map(|n| n.read_22_items).sum::<usize>(), 1167);
            assert_eq!(nexon.iter().map(|n| n.other_service_items).sum::<usize>(), 14);
            assert_eq!(nexon.iter().map(|n| n.value_params).sum::<usize>(), 980);
            assert_eq!(nexon.iter().map(|n| n.byte_params).sum::<usize>(), 2756);
            let bms = nexon.iter().find(|n| n.ecu == "BMS").unwrap();
            assert!(bms.dids.contains(&"0x3402".to_string()));
            assert!(bms.dids.contains(&"0x3403".to_string()));
            let sim = crate::ddt4all_ecu::simulate_read_did(0x7E0, 0x7E8, 0x3402).unwrap();
            assert!(!sim.is_empty());
            let zoeweb = load_zoeweb_summary(&ev).unwrap();
            assert_eq!(zoeweb.vehicles.len(), 4);
            assert_eq!(zoeweb.total_dtcs, 3889);
            assert_eq!(zoeweb.total_field_rows, 58249);
            assert_eq!(zoeweb.total_test_rows, 4860);
            let canze = canze_local_summary(&canze_dir.to_string_lossy()).unwrap();
            assert_eq!(canze.vehicles.len(), 4);
            assert_eq!(canze.total_ecus, 82);
            assert_eq!(canze.total_fields, 1065);
            assert_eq!(canze.total_dtcs, 3456);
            eprintln!(
                "ev local smoke: nexon ecus={} items={} dids={} sim={}B; zoeweb vehicles={} dtcs={} fields={} tests={}; canze ecus={} fields={} dtcs={}",
                nexon.len(),
                nexon.iter().map(|n| n.items).sum::<usize>(),
                nexon.iter().map(|n| n.dids.len()).sum::<usize>(),
                sim.len(),
                zoeweb.vehicles.len(),
                zoeweb.total_dtcs,
                zoeweb.total_field_rows,
                zoeweb.total_test_rows,
                canze.total_ecus,
                canze.total_fields,
                canze.total_dtcs
            );
            break;
        }
    }

    #[test]
    fn ovms_vehicle_index_polls_and_did_defs() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ovms-index-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let comp = tmp
            .join("ovms-vehicles")
            .join("vehicle")
            .join("OVMS.V3")
            .join("components");
        let test = comp.join("vehicle_test");
        std::fs::create_dir_all(test.join("src")).unwrap();
        std::fs::create_dir_all(test.join("include")).unwrap();
        std::fs::create_dir_all(comp.join("vehicle_demo").join("src")).unwrap();
        std::fs::write(
            test.join("include").join("defs.h"),
            "#define TEST_DID_ONE 0x1234\nconstexpr uint16_t TEST_DID_TWO = 0x5678;\n#define UDS_READ_TEST VEHICLE_POLL_TYPE_READDATA\n#define TEST_PID 0xABCD\n",
        )
        .unwrap();
        std::fs::write(
            test.join("src").join("vehicle_test.cpp"),
            r#"
static const OvmsPoller::poll_pid_t test_polls[] = {
  // { 0x999, 0x998, VEHICLE_POLL_TYPE_READDATA, 0x1111, { 0, 1, 1, 1 }, 0, ISOTP_STD },
  { 0x6b4, 0x694, VEHICLE_POLL_TYPE_READDATA, TEST_PID, { 0, 5, 1, 999 }, 0, ISOTP_STD },
  { 0x7e0, 0x7e8, VEHICLE_POLL_TYPE_OBDIIVEHICLE, 0x02, { 0, 10, 15, 25 }, 0, ISOTP_STD },
  { TEST_ECU, UDS_READ_TEST, 0x0100, { 0, 5, 5, 5 }, 1, ISOTP_STD },
  POLL_LIST_END
};
"#,
        )
        .unwrap();
        std::fs::write(
            comp.join("vehicle_demo").join("src").join("vehicle_demo.cpp"),
            "static const OvmsPoller::poll_pid_t x[] = { { 0x1, 0x2, VEHICLE_POLL_TYPE_READDATA, 0x3, {0}, 0, ISOTP_STD }, POLL_LIST_END };",
        )
        .unwrap();
        let idx = load_ovms_index(&tmp.to_string_lossy()).unwrap();
        assert_eq!(idx.components.len(), 1);
        assert_eq!(idx.vehicle_sources, 1);
        let c = idx.find_component("test").unwrap();
        assert_eq!(c.component, "vehicle_test");
        assert_eq!(c.poll_entries.len(), 3);
        assert_eq!(c.did_defs.len(), 2);
        let first = &c.poll_entries[0];
        assert_eq!(first.pid, "TEST_PID");
        assert_eq!(first.pid_value.as_deref(), Some("0xABCD"));
        assert_eq!(first.service, "22");
        assert_eq!(c.poll_entries[1].service, "09");
        assert_eq!(c.poll_entries[2].kind, "VEHICLE_POLL_TYPE_READDATA");
        assert_eq!(c.poll_entries[2].service, "22");
        assert_eq!(idx.poll_count(), 3);
        assert_eq!(idx.did_def_count(), 2);
        assert_eq!(idx.search_polls("0xabcd", 0).len(), 1);
        assert_eq!(idx.search_did_defs("0x5678", 0).len(), 1);
        assert_eq!(idx.service_counts().get("22").copied(), Some(2));
        assert!(load_ovms_index("/no-such-ovms-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/ev", "../../data/ev"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let idx = load_ovms_index(base).unwrap();
            assert_eq!(idx.components.len(), 44);
            assert_eq!(idx.vehicle_sources, 52);
            assert_eq!(idx.poll_count(), 1125);
            assert_eq!(idx.components_with_polls(), 27);
            assert_eq!(idx.did_def_count(), 21);
            let expected = [
                ("vehicle_fiatedoblo", 14usize),
                ("vehicle_mgev", 267),
                ("vehicle_byd_atto3", 6),
                ("vehicle_hyundai_ioniq5", 29),
                ("vehicle_kianiroev", 23),
                ("vehicle_renaultzoe", 10),
                ("vehicle_renaultzoe_ph2", 334),
                ("vehicle_vweup", 56),
                ("vehicle_bmwi3", 47),
            ];
            for (name, polls) in expected {
                let c = idx.find_component(name).unwrap_or_else(|| panic!("missing {name}"));
                assert_eq!(c.poll_entries.len(), polls, "{name}");
            }
            let fi = idx.find_component("fiatedoblo").unwrap();
            assert!(fi.poll_entries.iter().any(|e| {
                e.pid_value.as_deref() == Some("0xd410") && e.service == "22"
            }));
            let vw = idx.find_component("vwegolf").unwrap();
            assert_eq!(vw.poll_entries.len(), 0);
            assert_eq!(vw.did_defs.len(), 21);
            assert!(vw.did_defs.iter().any(|d| {
                d.name == "VWEGOLF_BMS_DID_HEALTH" && d.value == "0x74CB"
            }));
            let up = idx.find_component("vweup").unwrap();
            assert!(up.poll_entries.iter().any(|e| {
                e.pid == "VWUP_CHG_MGMT_CCS_STATUS"
                    && e.pid_value.as_deref() == Some("0x1DEF")
                    && e.service == "22"
            }));
            let bmw = idx.find_component("bmwi3").unwrap();
            assert!(bmw.poll_entries.iter().any(|e| {
                e.pid == "I3_PID_SME_ALTERUNG_KAPAZITAET_TS"
                    && e.pid_value.as_deref() == Some("0x6335")
                    && e.service == "22"
            }));
            assert!(!idx.search_polls("0x6335", 0).is_empty());
            assert_eq!(idx.search_did_defs("0x74CB", 0).len(), 1);
            assert!(idx.search_polls("no-such-poll-token", 0).is_empty());
            eprintln!(
                "ovms smoke: components={} vehicle_sources={} polls={} with_polls={} did_defs={} services={:?}",
                idx.components.len(),
                idx.vehicle_sources,
                idx.poll_count(),
                idx.components_with_polls(),
                idx.did_def_count(),
                idx.service_counts()
            );
            break;
        }
    }

    #[test]
    fn iternio_ev_profiles_parser_and_search() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-iternio-profiles-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let dir = tmp.join("iternio-ev-obd-pids");
        std::fs::create_dir_all(dir.join("volkswagen")).unwrap();
        std::fs::write(
            dir.join("volkswagen").join("MEB.json"),
            r#"{"Init_Commands":{"command":["ATZ","ATSP6"]},"Data_Commands":{"command":["22F190","220101"]},
               "obd_protocol":"7",
               "soc":{"equation":"A/2","command":"220101","ecu":"7E4","minValue":"0","maxValue":"100","type":"Number"},
               "is_charging":{"formula":"{j:1}","command":"22F190","header":"7E5","type":"Boolean"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("obdble_cars.json"),
            r#"{"volkswagen:meb:*":{"supports":["charging","driving"],"pids":"MEB"}}"#,
        )
        .unwrap();
        let parsed = parse_iternio_profile_json(
            "test.json",
            r#"{"init_commands":{"command":["ATZ"]},"data_commands":["22F22F","22F228"],
               "obd_protocol":"6","name":"Test Profile",
               "soc":{"formula":"A","header":"7A1","command":"22F22F","unit":"%","label":"SOC"}}"#,
        )
        .unwrap();
        assert_eq!(parsed.name, "Test Profile");
        assert_eq!(parsed.init_commands, vec!["ATZ"]);
        assert_eq!(parsed.data_commands, vec!["22F22F", "22F228"]);
        assert_eq!(parsed.pids.len(), 1);
        assert_eq!(parsed.pids[0].equation, "A");
        assert_eq!(parsed.pids[0].ecu, "7A1");
        assert!(parse_iternio_profile_json("bad.json", "[]").is_err());

        let loaded = load_iternio_profiles(&tmp.to_string_lossy()).unwrap();
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].path, "volkswagen/MEB.json");
        assert_eq!(loaded.profiles[0].pids.len(), 2);
        assert_eq!(loaded.profiles[0].init_commands, vec!["ATZ", "ATSP6"]);
        assert_eq!(loaded.profiles[0].data_commands, vec!["22F190", "220101"]);
        assert_eq!(loaded.car_map.len(), 1);
        assert_eq!(loaded.car_map[0].key, "volkswagen:meb:*");
        assert_eq!(loaded.car_map[0].supports, vec!["charging", "driving"]);
        assert_eq!(loaded.search("charging", 0).len(), 1);
        assert_eq!(loaded.search("nope", 0).len(), 0);
        assert!(load_iternio_profiles("/no-such-iternio-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/ev", "../../data/ev"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_iternio_profiles(base).unwrap();
            assert_eq!(data.profiles.len(), 20);
            assert_eq!(data.pid_count(), 170);
            assert_eq!(data.data_command_count(), 178);
            assert_eq!(data.car_map.len(), 33);
            let ioniq = data
                .profiles
                .iter()
                .find(|p| p.path == "hkmc/Ioniq5.json")
                .unwrap();
            assert_eq!(ioniq.pids.len(), 15);
            assert_eq!(ioniq.protocol, "6");
            assert!(ioniq.data_commands.contains(&"220101".to_string()));
            let deepal = data.profiles.iter().find(|p| p.path.contains("deepal")).unwrap();
            assert_eq!(deepal.pids.len(), 13);
            assert_eq!(deepal.data_commands.len(), 10);
            let zoe = data
                .profiles
                .iter()
                .find(|p| p.path == "renault/zoe.json")
                .unwrap();
            assert_eq!(zoe.pids.len(), 6);
            assert_eq!(data.search("Ioniq5", 0).len(), 1);
            assert_eq!(data.search("22F22F", 0).len(), 1);
            assert!(data.search("MachE", 0).len() == 1);
            assert!(data.car_map.iter().any(|c| c.key == "aiways:u5:*"));
            eprintln!(
                "iternio smoke: profiles={} pids={} data_commands={} car_map={}",
                data.profiles.len(),
                data.pid_count(),
                data.data_command_count(),
                data.car_map.len()
            );
            break;
        }
    }
}
