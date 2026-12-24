//! Rising / Chinese EV brands OEM depth module (WP4 brand group #15b: BYD,
//! MG, Chery/Omoda/Jaecoo, Geely, GWM/Haval/Tank/Ora, Hongqi, Rivian).
//!
//! Descriptive model-family catalog for the Turkey-market rising brands
//! (PLAN §10.3 priority #15b) plus a deterministic scanner for the local-only
//! Rising source corpus under `data/rising/` (opendbc `.dbc` databases,
//! Caruspex CSV exports, OBDb signalsets, DTC JSON dictionaries and reference
//! notes). The catalog is metadata only: it contains no CAN IDs, DIDs, DTCs
//! or routines. No data is embedded; everything is read at runtime from the
//! local directory passed to [`scan_rising_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`rising_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical
//! brand ids `byd`, `mg`, `chery`, `geely`, `gwm`, `hongqi` and `rivian` via
//! `automotive9::brand_manufacturers`. Today that corporate mapping has no
//! entry for any of the seven brands and `data/automotive9/` has no
//! Rising-brand dictionary (only AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM,
//! Honda, Mitsubishi, Nissan, Volkswagen), so the lookup returns an empty
//! list; the iteration already covers all seven brand ids (deduplicated,
//! order-preserving) so a future mapping/file is picked up without touching
//! this module.
//!
//! `seedkey.rs` currently has no BYD/MG/Chery/Geely/GWM/Hongqi/Rivian-specific
//! algorithm (only generic helpers such as `xor`); `data/ddt4all/` has no
//! project for these brands. See `docs/gaps_rising.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RisingTier {
    A,
    B,
}

impl RisingTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            RisingTier::A => "A",
            RisingTier::B => "B",
        }
    }
}

/// One Rising / Chinese EV brand model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RisingModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: RisingTier,
}

/// Rising / Chinese EV model families for the Turkey-market priority list
/// (PLAN §10.3, group #15b).
///
/// Brands use the canonical ids `byd`, `mg`, `chery`, `geely`, `gwm`,
/// `hongqi`, `rivian`; ids are unique lowercase-kebab. Tier A covers the
/// mainstream Turkey-market families (26 families: BYD Atto 3, Seal, Dolphin,
/// Han, Tang; MG MG4, ZS/ZS EV, HS, Marvel R; Chery Tiggo 7 Pro, Tiggo 8 Pro,
/// Omoda 5, Tiggo 4; Geely Coolray, Emgrand, Okavango, Tugella; GWM Haval
/// Jolion, Haval H6, Tank 300, Tank 500; Hongqi HS5, H9, E-HS9; Rivian R1T,
/// R1S). Tier B covers the optional / niche / new EV families (20 families).
/// Platform strings are descriptive only; generic generation descriptions are
/// used where no public platform code is safely grounded. Entries are grouped
/// by brand in first-appearance order (`byd`, `mg`, `chery`, `geely`, `gwm`,
/// `hongqi`, `rivian`, used by [`rising_report_json`]).
pub static RISING_MODELS: &[RisingModel] = &[
    // BYD — Tier A
    RisingModel {
        id: "byd-atto-3",
        brand: "byd",
        model: "Atto 3",
        years: "2022–2025",
        platform: "e-Platform 3.0 (Atto 3)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "byd-seal",
        brand: "byd",
        model: "Seal",
        years: "2023–2025",
        platform: "e-Platform 3.0 (Seal)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "byd-dolphin",
        brand: "byd",
        model: "Dolphin",
        years: "2023–2025",
        platform: "e-Platform 3.0 (Dolphin)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "byd-han",
        brand: "byd",
        model: "Han",
        years: "2021–2025",
        platform: "BYD e-Platform (Han)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "byd-tang",
        brand: "byd",
        model: "Tang",
        years: "2021–2025",
        platform: "BYD e-Platform (Tang)",
        tier: RisingTier::A,
    },
    // BYD — Tier B
    RisingModel {
        id: "byd-seagull-mini",
        brand: "byd",
        model: "Seagull / Mini",
        years: "2023–2025",
        platform: "e-Platform 3.0 (Seagull)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "byd-seal-u",
        brand: "byd",
        model: "Seal U",
        years: "2023–2025",
        platform: "e-Platform 3.0 (Seal U)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "byd-song-plus",
        brand: "byd",
        model: "Song Plus",
        years: "2021–2025",
        platform: "BYD DM-i / e-Platform (Song Plus)",
        tier: RisingTier::B,
    },
    // MG — Tier A
    RisingModel {
        id: "mg-mg4",
        brand: "mg",
        model: "MG4",
        years: "2022–2025",
        platform: "SAIC MSP / Nebula (MG4 EV)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "mg-zs",
        brand: "mg",
        model: "ZS / ZS EV",
        years: "2017–2025",
        platform: "SAIC ZS / SAIC EV (ZS EV)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "mg-hs",
        brand: "mg",
        model: "HS",
        years: "2018–2025",
        platform: "SAIC HS (HS)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "mg-marvel-r",
        brand: "mg",
        model: "Marvel R",
        years: "2021–2025",
        platform: "SAIC EV (Marvel R)",
        tier: RisingTier::A,
    },
    // MG — Tier B
    RisingModel {
        id: "mg-mg5",
        brand: "mg",
        model: "MG5",
        years: "2021–2025",
        platform: "SAIC MG5 (MG5)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "mg-cyberster",
        brand: "mg",
        model: "Cyberster",
        years: "2023–2025",
        platform: "SAIC MSP (Cyberster EV)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "mg-ehs",
        brand: "mg",
        model: "EHS",
        years: "2020–2025",
        platform: "SAIC HS PHEV (EHS)",
        tier: RisingTier::B,
    },
    // Chery / Omoda / Jaecoo — Tier A
    RisingModel {
        id: "chery-tiggo-7-pro",
        brand: "chery",
        model: "Tiggo 7 Pro",
        years: "2020–2025",
        platform: "Chery T1X (Tiggo 7 Pro)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "chery-tiggo-8-pro",
        brand: "chery",
        model: "Tiggo 8 Pro",
        years: "2021–2025",
        platform: "Chery T1X (Tiggo 8 Pro)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "chery-omoda-5",
        brand: "chery",
        model: "Omoda 5",
        years: "2022–2025",
        platform: "Chery T1X (Omoda 5)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "chery-tiggo-4",
        brand: "chery",
        model: "Tiggo 4",
        years: "2019–2025",
        platform: "Chery T1X (Tiggo 4)",
        tier: RisingTier::A,
    },
    // Chery / Omoda / Jaecoo — Tier B
    RisingModel {
        id: "chery-tiggo-2-3x",
        brand: "chery",
        model: "Tiggo 2 / 3x",
        years: "2018–2025",
        platform: "Chery small SUV platform (Tiggo 2 / 3x)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "chery-arrizo-8",
        brand: "chery",
        model: "Arrizo 8",
        years: "2022–2025",
        platform: "Chery sedan platform (Arrizo 8)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "chery-jaecoo-7",
        brand: "chery",
        model: "Jaecoo 7",
        years: "2023–2025",
        platform: "Chery T1X (Jaecoo 7)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "chery-omoda-9",
        brand: "chery",
        model: "Omoda 9",
        years: "2024–2025",
        platform: "Chery PHEV SUV platform (Omoda 9)",
        tier: RisingTier::B,
    },
    // Geely — Tier A
    RisingModel {
        id: "geely-coolray",
        brand: "geely",
        model: "Coolray",
        years: "2019–2025",
        platform: "Geely BMA (Coolray)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "geely-emgrand",
        brand: "geely",
        model: "Emgrand",
        years: "2022–2025",
        platform: "Geely BMA (Emgrand)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "geely-okavango",
        brand: "geely",
        model: "Okavango",
        years: "2022–2025",
        platform: "Geely CMA (Okavango)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "geely-tugella",
        brand: "geely",
        model: "Tugella",
        years: "2020–2025",
        platform: "Geely CMA (Tugella)",
        tier: RisingTier::A,
    },
    // Geely — Tier B
    RisingModel {
        id: "geely-monjaro",
        brand: "geely",
        model: "Monjaro",
        years: "2023–2025",
        platform: "Geely CMA (Monjaro)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "geely-geometry-c",
        brand: "geely",
        model: "Geometry C",
        years: "2020–2025",
        platform: "Geely EV platform (Geometry C)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "geely-galaxy-starray",
        brand: "geely",
        model: "Galaxy / Starray",
        years: "2023–2025",
        platform: "Geely e-CMA (Galaxy L7 / Starray)",
        tier: RisingTier::B,
    },
    // GWM (Haval / Tank / Ora) — Tier A
    RisingModel {
        id: "gwm-haval-jolion",
        brand: "gwm",
        model: "Haval Jolion",
        years: "2020–2025",
        platform: "GWM Lemon (Haval Jolion)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "gwm-haval-h6",
        brand: "gwm",
        model: "Haval H6",
        years: "2021–2025",
        platform: "GWM Lemon (Haval H6)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "gwm-tank-300",
        brand: "gwm",
        model: "Tank 300",
        years: "2021–2025",
        platform: "GWM Tank (Tank 300)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "gwm-tank-500",
        brand: "gwm",
        model: "Tank 500",
        years: "2022–2025",
        platform: "GWM Tank (Tank 500)",
        tier: RisingTier::A,
    },
    // GWM (Haval / Tank / Ora) — Tier B
    RisingModel {
        id: "gwm-ora-03",
        brand: "gwm",
        model: "Ora 03 / Funky Cat",
        years: "2022–2025",
        platform: "GWM Lemon EV (Ora 03)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "gwm-ora-07",
        brand: "gwm",
        model: "Ora 07",
        years: "2024–2025",
        platform: "GWM Lemon EV (Ora 07)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "gwm-haval-h9",
        brand: "gwm",
        model: "Haval H9",
        years: "2020–2025",
        platform: "GWM ladder-frame SUV platform (Haval H9)",
        tier: RisingTier::B,
    },
    // Hongqi — Tier A
    RisingModel {
        id: "hongqi-hs5",
        brand: "hongqi",
        model: "HS5",
        years: "2019–2025",
        platform: "FAW Hongqi SUV platform (HS5)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "hongqi-h9",
        brand: "hongqi",
        model: "H9",
        years: "2020–2025",
        platform: "FAW Hongqi sedan platform (H9)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "hongqi-e-hs9",
        brand: "hongqi",
        model: "E-HS9",
        years: "2020–2025",
        platform: "FAW Hongqi EV platform (E-HS9)",
        tier: RisingTier::A,
    },
    // Hongqi — Tier B
    RisingModel {
        id: "hongqi-h5",
        brand: "hongqi",
        model: "H5",
        years: "2018–2025",
        platform: "FAW Hongqi sedan platform (H5)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "hongqi-hs3",
        brand: "hongqi",
        model: "HS3",
        years: "2023–2025",
        platform: "FAW Hongqi SUV platform (HS3)",
        tier: RisingTier::B,
    },
    // Rivian — Tier A
    RisingModel {
        id: "rivian-r1t",
        brand: "rivian",
        model: "R1T",
        years: "2021–2025",
        platform: "Rivian Skateboard (R1T)",
        tier: RisingTier::A,
    },
    RisingModel {
        id: "rivian-r1s",
        brand: "rivian",
        model: "R1S",
        years: "2022–2025",
        platform: "Rivian Skateboard (R1S)",
        tier: RisingTier::A,
    },
    // Rivian — Tier B
    RisingModel {
        id: "rivian-edv",
        brand: "rivian",
        model: "EDV",
        years: "2021–2025",
        platform: "Rivian Skateboard (EDV)",
        tier: RisingTier::B,
    },
    RisingModel {
        id: "rivian-r2-r3",
        brand: "rivian",
        model: "R2 / R3",
        years: "2025–2026",
        platform: "Rivian Skateboard (R2 / R3)",
        tier: RisingTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static RisingModel> {
    RISING_MODELS
        .iter()
        .filter(|model| model.tier == RisingTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static RisingModel> {
    RISING_MODELS
        .iter()
        .filter(|model| model.tier == RisingTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static RisingModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    RISING_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static RisingModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    RISING_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local Rising-brand source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct RisingSources {
    pub root: String,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-DBC files located under a directory component named `caruspex`.
    pub caruspex_files: usize,
    /// `default.json` files under an `obdb` component (one per OBDb repo).
    pub obdb_repos: usize,
    /// Total commands across successfully parsed OBDb signalsets.
    pub obdb_commands: usize,
    /// Total signals across successfully parsed OBDb signalsets.
    pub obdb_signals: usize,
    /// `.json` files located under a directory component named `dtc`.
    pub dtc_files: usize,
    /// All remaining files (licenses, READMEs, YAML/CSV/JSON notes, …).
    pub other_files: usize,
}

impl RisingSources {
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
                "obdb_repos".to_string(),
                Json::Number(self.obdb_repos as f64),
            ),
            (
                "obdb_commands".to_string(),
                Json::Number(self.obdb_commands as f64),
            ),
            (
                "obdb_signals".to_string(),
                Json::Number(self.obdb_signals as f64),
            ),
            ("dtc_files".to_string(), Json::Number(self.dtc_files as f64)),
            (
                "other_files".to_string(),
                Json::Number(self.other_files as f64),
            ),
        ])
    }
}

/// Recursively scan `dir` and aggregate Rising-brand source counts.
///
/// * `*.dbc` (case-insensitive) → [`DbcDatabase::parse`]: file count and
///   message/signal totals for successfully parsed files; malformed or
///   unreadable files count as files but add no messages or signals.
/// * Any other file under a directory component named `caruspex`
///   (case-insensitive) → `caruspex_files`.
/// * `default.json` under a directory component named `obdb` →
///   `obdb_repos` plus [`ObdbFile::parse`] totals for `obdb_commands` and
///   `obdb_signals`. Each `default.json` counts as one repo even when it is
///   unreadable or malformed; such files add no commands/signals.
/// * `*.json` under a directory component named `dtc` → `dtc_files`
///   (counted as-is, not parsed).
/// * Remaining files → `other_files`.
///
/// A missing, unreadable or non-directory `dir` returns [`Error::Io`].
/// Traversal order is sorted so results are deterministic.
pub fn scan_rising_dir(dir: &str) -> Result<RisingSources> {
    let root = Path::new(dir);
    let mut out = RisingSources {
        root: dir.to_string(),
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        obdb_repos: 0,
        obdb_commands: 0,
        obdb_signals: 0,
        dtc_files: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut RisingSources) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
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

fn is_default_json(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("default.json"))
}

fn scan_file(path: &Path, out: &mut RisingSources) {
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

    if under_named_dir(path, "obdb") && is_default_json(path) {
        out.obdb_repos += 1;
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
        }
        return;
    }

    if extension.as_deref() == Some("json") && under_named_dir(path, "dtc") {
        out.dtc_files += 1;
        return;
    }

    out.other_files += 1;
}

/// Deterministic JSON report for the Rising-brand catalog (and optionally
/// scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `byd`, `mg`,
/// `chery`, `geely`, `gwm`, `hongqi`, `rivian`), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`RisingSources::to_json`]).
pub fn rising_report_json(sources: Option<&RisingSources>) -> Json {
    let total = RISING_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in RISING_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = RISING_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = RISING_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == RisingTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = RISING_MODELS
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

/// Look up a Rising-brand DTC through the `byd`, `mg`, `chery`, `geely`,
/// `gwm`, `hongqi` and `rivian` brand chains
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `brand_manufacturers` has no mapping for any of
/// the seven brand ids and `data/automotive9/` has no Rising-brand dictionary,
/// so the result is always empty; the iteration is already wired for a future
/// mapping or dictionary file.
pub fn rising_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["byd", "mg", "chery", "geely", "gwm", "hongqi", "rivian"] {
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
                "openlaunch-oem-rising-{tag}-{}-{nanos}",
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

    /// Trimmed OBDb v3-shaped fixture: 2 commands, 3 signals.
    const OBDB_FIXTURE: &str = r#"{
  "notice": "test file",
  "commands": [
    {"hdr": "7E0", "rax": "7E8", "cmd": {"22": "2001"}, "signals": [
      {"id": "RPM", "path": "Engine", "name": "Engine speed",
       "fmt": {"len": 16, "div": 4, "unit": "rpm"}},
      {"id": "COOLANT", "path": "Engine", "name": "Coolant temp",
       "fmt": {"len": 8, "add": -40, "unit": "degC", "sign": true}}
    ]},
    {"hdr": "7E4", "rax": "7EC", "cmd": {"22": "4423"}, "signals": [
      {"id": "POS", "fmt": {"len": 8, "mul": 2, "unit": "volts", "max": 510}}
    ]}
  ]
}"#;

    const OBDB_SMALL: &str = r#"{"commands":[
      {"hdr":"7E0","cmd":{"22":"2001"},"signals":[
        {"id":"COOLANT","fmt":{"len":8,"add":-40,"unit":"degC"}}]}]}"#;

    #[test]
    fn catalog_has_unique_ids_valid_brands_and_tiers() {
        assert!(
            RISING_MODELS.len() >= 28,
            "expected at least 28 model families (10+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 10, "expected at least 10 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            RISING_MODELS
                .iter()
                .filter(|m| m.tier == RisingTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            RISING_MODELS
                .iter()
                .filter(|m| m.tier == RisingTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), RISING_MODELS.len());

        let allowed_brands = ["byd", "mg", "chery", "geely", "gwm", "hongqi", "rivian"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in RISING_MODELS {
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
                (2017..=2025).contains(&start_year),
                "year start {} out of range for {}",
                start_year,
                model.id
            );
            let (from, to) = model
                .years
                .split_once('–')
                .unwrap_or_else(|| panic!("years should be a range: {}", model.years));
            let from: u32 = from.parse().unwrap();
            let to: u32 = to.parse().unwrap();
            assert!(from <= to, "inverted year range for {}", model.id);
            assert!(to <= 2026, "year end {} out of range for {}", to, model.id);
            assert_eq!(model_by_id(model.id), Some(model));
            assert_eq!(model_by_id(&model.id.to_ascii_uppercase()), Some(model));
            assert_eq!(model_by_id(&format!("  {}  ", model.id)), Some(model));
            assert!(models_by_brand(model.brand).iter().any(|m| m.id == model.id));
            assert!(models_by_brand(&model.brand.to_ascii_uppercase())
                .iter()
                .any(|m| m.id == model.id));
        }
        assert_eq!(brands.len(), 7);
        for brand in allowed_brands {
            assert!(brands.contains(brand), "missing brand {brand}");
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
            assert_eq!(
                models_by_brand(&format!("  {}  ", brand.to_ascii_uppercase())).len(),
                models_by_brand(brand).len()
            );
        }
        assert!(models_by_brand("tesla").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "byd-atto-3",
            "byd-seal",
            "byd-dolphin",
            "byd-han",
            "byd-tang",
            "mg-mg4",
            "mg-zs",
            "mg-hs",
            "mg-marvel-r",
            "chery-tiggo-7-pro",
            "chery-tiggo-8-pro",
            "chery-omoda-5",
            "chery-tiggo-4",
            "geely-coolray",
            "geely-emgrand",
            "geely-okavango",
            "geely-tugella",
            "gwm-haval-jolion",
            "gwm-haval-h6",
            "gwm-tank-300",
            "gwm-tank-500",
            "hongqi-hs5",
            "hongqi-h9",
            "hongqi-e-hs9",
            "rivian-r1t",
            "rivian-r1s",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, RisingTier::A, "{id} should be Tier A");
        }
        for id in [
            "byd-seagull-mini",
            "byd-seal-u",
            "byd-song-plus",
            "mg-mg5",
            "mg-cyberster",
            "mg-ehs",
            "chery-tiggo-2-3x",
            "chery-arrizo-8",
            "chery-jaecoo-7",
            "chery-omoda-9",
            "geely-monjaro",
            "geely-geometry-c",
            "geely-galaxy-starray",
            "gwm-ora-03",
            "gwm-ora-07",
            "gwm-haval-h9",
            "hongqi-h5",
            "hongqi-hs3",
            "rivian-edv",
            "rivian-r2-r3",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, RisingTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the core Turkey-market families.
        assert_eq!(model_by_id("chery-tiggo-7-pro").unwrap().years, "2020–2025");
        assert_eq!(model_by_id("chery-tiggo-8-pro").unwrap().years, "2021–2025");
        assert_eq!(model_by_id("chery-omoda-5").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("mg-zs").unwrap().years, "2017–2025");
        assert_eq!(model_by_id("mg-hs").unwrap().years, "2018–2025");
        assert_eq!(model_by_id("mg-mg4").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("byd-atto-3").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("byd-seal").unwrap().years, "2023–2025");
        assert_eq!(model_by_id("byd-dolphin").unwrap().years, "2023–2025");
        assert_eq!(model_by_id("rivian-r1t").unwrap().years, "2021–2025");
        assert_eq!(model_by_id("rivian-r1s").unwrap().years, "2022–2025");
        // Brand grouping order in the catalog.
        let mut seen: Vec<&str> = Vec::new();
        for model in RISING_MODELS {
            if !seen.contains(&model.brand) {
                seen.push(model.brand);
            }
        }
        assert_eq!(seen, allowed_brands.to_vec());
        assert_eq!(RisingTier::A.as_str(), "A");
        assert_eq!(RisingTier::B.as_str(), "B");
    }

    #[test]
    fn scan_rising_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/ecus/byd.csv", b"family,kind,request\n");
        tree.write("caruspex/opendbc/opendbc-byd-atto3.csv", b"#@ id: opendbc-byd\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/BYD-Atto-3/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/BYD-Atto-3/generations.yaml", b"generations: []\n");
        tree.write("obdb/BYD-Atto-3/README.md", b"notes");
        tree.write("obdb/BYD-Atto-3/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/MG-MG4/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/byd.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/mg.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("pids/byd.csv", b"Name,ShortName,ModeAndPID\n");
        tree.write("refs/opendbc/notes.md", b"# notes");

        let root = tree.str_path();
        let sources = scan_rising_dir(&root).unwrap();
        assert_eq!(
            sources,
            RisingSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 2,
                obdb_repos: 3,
                obdb_commands: 3,
                obdb_signals: 4,
                dtc_files: 2,
                other_files: 9,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 10);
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
            Some(2)
        );
        assert_eq!(
            json_value.get("obdb_repos").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("obdb_commands").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("obdb_signals").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(
            json_value.get("other_files").and_then(Json::as_u32),
            Some(9)
        );

        // Case-insensitive directory component matching.
        let upper = TempTree::new("upper");
        upper.write("CARUSPEX/ecus/mg.csv", b"x");
        upper.write("OBDB/MG-HS/signalsets/v3/default.json", OBDB_SMALL.as_bytes());
        upper.write("DTC/chery.json", b"{}");
        let upper_sources = scan_rising_dir(&upper.str_path()).unwrap();
        assert_eq!(upper_sources.caruspex_files, 1);
        assert_eq!(upper_sources.obdb_repos, 1);
        assert_eq!(upper_sources.obdb_commands, 1);
        assert_eq!(upper_sources.obdb_signals, 1);
        assert_eq!(upper_sources.dtc_files, 1);

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_rising_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(empty_sources.dbc_files, 0);
        assert_eq!(empty_sources.dbc_messages, 0);
        assert_eq!(empty_sources.dbc_signals, 0);
        assert_eq!(empty_sources.caruspex_files, 0);
        assert_eq!(empty_sources.obdb_repos, 0);
        assert_eq!(empty_sources.obdb_commands, 0);
        assert_eq!(empty_sources.obdb_signals, 0);
        assert_eq!(empty_sources.dtc_files, 0);
        assert_eq!(empty_sources.other_files, 0);

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_rising_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_rising_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn rising_report_json_is_deterministic_and_carries_sources() {
        let report = rising_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(RISING_MODELS.len() as u32)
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
        assert_eq!(brands.len(), 7);
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            brand_names,
            vec!["byd", "mg", "chery", "geely", "gwm", "hongqi", "rivian"]
        );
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
                    .filter(|m| m.tier == RisingTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == RisingTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, RISING_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 10);
        assert!(sum_models >= 28);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), RISING_MODELS.len());
        for (entry, model) in models.iter().zip(RISING_MODELS) {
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
        assert_eq!(text, json::stringify(&rising_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", RISING_MODELS.len())));
        assert!(text.contains("\"brand\":\"byd\""));
        assert!(text.contains("\"brand\":\"mg\""));
        assert!(text.contains("\"brand\":\"chery\""));
        assert!(text.contains("\"brand\":\"geely\""));
        assert!(text.contains("\"brand\":\"gwm\""));
        assert!(text.contains("\"brand\":\"hongqi\""));
        assert!(text.contains("\"brand\":\"rivian\""));
        assert!(text.contains("\"id\":\"byd-atto-3\""));
        assert!(text.contains("\"id\":\"mg-mg4\""));
        assert!(text.contains("\"id\":\"chery-omoda-5\""));
        assert!(text.contains("\"id\":\"geely-coolray\""));
        assert!(text.contains("\"id\":\"gwm-tank-300\""));
        assert!(text.contains("\"id\":\"hongqi-hs5\""));
        assert!(text.contains("\"id\":\"rivian-r1t\""));

        let sources = RisingSources {
            root: "data/rising".to_string(),
            dbc_files: 6,
            dbc_messages: 120,
            dbc_signals: 900,
            caruspex_files: 18,
            obdb_repos: 34,
            obdb_commands: 1500,
            obdb_signals: 2500,
            dtc_files: 2,
            other_files: 20,
        };
        let with_sources = rising_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&rising_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(RISING_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/rising\",\"dbc_files\":6,\"dbc_messages\":120,\"dbc_signals\":900,\"caruspex_files\":18,\"obdb_repos\":34,\"obdb_commands\":1500,\"obdb_signals\":2500,\"dtc_files\":2,\"other_files\":20}"
        ));
    }

    #[test]
    fn rising_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries for the seven brand ids plus an already-mapped
        // manufacturer (GM) that must never leak into the result.
        let mut db = Auto9Db::parse_json("BYD", r#"{"P0300":"BYD misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("MG", r#"{"P0300":"MG misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Chery", r#"{"P0300":"Chery misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Geely", r#"{"P0300":"Geely misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("GWM", r#"{"P0300":"GWM misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Hongqi", r#"{"P0300":"Hongqi misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Rivian", r#"{"P0300":"Rivian misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap());

        // GM fixture is a non-empty Auto9Db and already mapped for the `gm`
        // brand, proving the fixture database itself works.
        assert!(db.len() > 0);
        assert_eq!(
            db.lookup_for_brand("gm", "P0300"),
            Some(("GM", "GM misfire"))
        );
        assert_eq!(
            db.lookup_for_brand("opel", "P0300"),
            Some(("GM", "GM misfire"))
        );

        // Current Automotive-9 mapping: `brand_manufacturers` has no entry
        // for byd/mg/chery/geely/gwm/hongqi/rivian yet (gap tracked in
        // docs/gaps_rising.md), so the lookup must return empty even though
        // fixture dictionaries exist. Once a mapping is added this branch
        // flips to the expected mapped result without changing the function.
        let mapped: Vec<&str> = ["byd", "mg", "chery", "geely", "gwm", "hongqi", "rivian"]
            .into_iter()
            .filter(|brand| !crate::automotive9::brand_manufacturers(brand).is_empty())
            .collect();
        if mapped.is_empty() {
            assert!(rising_dtc_lookup(&db, "P0300").is_empty());
            assert!(rising_dtc_lookup(&db, " p0300 ").is_empty());
            assert!(rising_dtc_lookup(&db, "P9999").is_empty());
        } else {
            let expected: Vec<(String, String)> = [
                ("byd", "BYD", "BYD misfire"),
                ("mg", "MG", "MG misfire"),
                ("chery", "Chery", "Chery misfire"),
                ("geely", "Geely", "Geely misfire"),
                ("gwm", "GWM", "GWM misfire"),
                ("hongqi", "Hongqi", "Hongqi misfire"),
                ("rivian", "Rivian", "Rivian misfire"),
            ]
            .iter()
            .filter(|(brand, mfr, _)| {
                crate::automotive9::brand_manufacturers(brand)
                    .iter()
                    .any(|mapped_mfr| mapped_mfr.eq_ignore_ascii_case(mfr))
            })
            .map(|(_, mfr, desc)| (mfr.to_string(), desc.to_string()))
            .collect();
            assert_eq!(rising_dtc_lookup(&db, "P0300"), expected);
            assert_eq!(rising_dtc_lookup(&db, " p0300 "), expected);
            assert!(rising_dtc_lookup(&db, "P9999").is_empty());
        }

        // GM-only dictionary (mapped brand) is never returned for the
        // Rising-brand chain.
        let gm_only = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire","P0171":"GM lean"}"#).unwrap();
        assert_eq!(gm_only.len(), 2);
        assert!(rising_dtc_lookup(&gm_only, "P0300").is_empty());
        assert!(rising_dtc_lookup(&gm_only, "P0171").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("BYD", "{}").unwrap();
        assert!(rising_dtc_lookup(&empty, "P0300").is_empty());

        // Local flexible DTC dirs merge under these canonical manufacturers.
        for (brand, expected) in [
            ("byd", "BYD"),
            ("mg", "MG"),
            ("chery", "Chery"),
            ("geely", "Geely"),
            ("gwm", "GWM"),
            ("hongqi", "Hongqi"),
            ("rivian", "Rivian"),
        ] {
            assert_eq!(
                crate::automotive9::brand_manufacturers(brand),
                vec![expected],
                "unexpected mapping for {brand}"
            );
        }
    }

    #[test]
    fn real_data_rising_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(rising_dir) = ["data/rising", "../../data/rising"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_rising_dir(rising_dir).expect("scan data/rising");
        println!(
            "oem_rising smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
            sources.root,
            sources.dbc_files,
            sources.dbc_messages,
            sources.dbc_signals,
            sources.caruspex_files,
            sources.obdb_repos,
            sources.obdb_commands,
            sources.obdb_signals,
            sources.dtc_files,
            sources.other_files
        );
        assert!(sources.dbc_files > 0);
        assert!(sources.dbc_messages > 0);
        assert!(sources.dbc_signals > 0);
        assert!(sources.caruspex_files > 0);
        assert!(sources.obdb_repos > 0);
        assert!(sources.obdb_commands > 0);
        assert!(sources.obdb_signals > 0);
        assert!(sources.dtc_files > 0);

        // Print per-subdirectory counts for the gap report.
        let mut entries: Vec<PathBuf> = std::fs::read_dir(rising_dir)
            .expect("read data/rising")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_rising_dir(&path) {
                println!(
                    "oem_rising source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
                    entry.file_name().unwrap_or_default().to_string_lossy(),
                    counts.dbc_files,
                    counts.dbc_messages,
                    counts.dbc_signals,
                    counts.caruspex_files,
                    counts.obdb_repos,
                    counts.obdb_commands,
                    counts.obdb_signals,
                    counts.dtc_files,
                    counts.other_files
                );
            }
        }

        // Per-file parse check for every DBC and OBDb signalset.
        let mut files = Vec::new();
        collect_files(Path::new(rising_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(rising_dir))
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
                            println!("oem_rising dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_rising dbc: {rel} PARSE_FAILED")
                        }
                    }
                }
                Some("json") if under_named_dir(path, "obdb") && is_default_json(path) => {
                    let parsed = read_text_lossy(path)
                        .and_then(|text| ObdbFile::parse(&text).ok())
                        .map(|file| {
                            (
                                file.commands.len(),
                                file.commands.iter().map(|c| c.signals.len()).sum::<usize>(),
                            )
                        });
                    match parsed {
                        Some((commands, signals)) => {
                            obdb_parsed += 1;
                            if commands == 0 {
                                obdb_empty += 1;
                                println!(
                                    "oem_rising obdb: {rel} EMPTY commands=0 signals={signals}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_rising obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_rising parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local Rising DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_rising auto9: dir={} total={} manufacturers={} BYD={:?} MG={:?} Chery={:?} Geely={:?} GWM={:?} Hongqi={:?} Rivian={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("BYD"),
            auto9.manufacturer_codes("MG"),
            auto9.manufacturer_codes("Chery"),
            auto9.manufacturer_codes("Geely"),
            auto9.manufacturer_codes("GWM"),
            auto9.manufacturer_codes("Hongqi"),
            auto9.manufacturer_codes("Rivian")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        for manufacturer in ["BYD", "MG", "Chery", "Geely", "GWM", "Hongqi", "Rivian"] {
            assert_eq!(auto9.manufacturer_codes(manufacturer), None);
        }
        assert!(rising_dtc_lookup(&auto9, "P0300").is_empty());
        assert!(rising_dtc_lookup(&auto9, "P99999").is_empty());
    }
}
