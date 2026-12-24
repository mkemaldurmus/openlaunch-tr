//! BMW / MINI / Rolls-Royce OEM depth module (WP4 brand #9).
//!
//! Descriptive model-family catalog for BMW, MINI and Rolls-Royce (PLAN §10.3
//! priority #9) plus a deterministic scanner for the local-only
//! BMW/MINI/Rolls-Royce source corpus under `data/bmw/` (opendbc `.dbc`
//! database, Caruspex CSV exports, OBDb signalsets, DTC dictionaries and
//! reference notes). The catalog is metadata only: it contains no CAN IDs,
//! DIDs, DTCs or routines. No data is embedded; everything is read at runtime
//! from the local directory passed to [`scan_bmw_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionary through
//! [`bmw_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical brand
//! ids `bmw`, `mini` and `rolls-royce` via
//! `automotive9::brand_manufacturers`. Today that corporate mapping resolves
//! all three brand ids to the single `BMW` dictionary
//! (`data/automotive9/BMW.json`, 4,781 codes in the local corpus), so a known
//! code yields one deduplicated `("BMW", description)` pair; the iteration is
//! already wired for additional future mappings without touching this module.
//!
//! `seedkey.rs` has no BMW/MINI/Rolls-Royce-specific algorithm (only the
//! generic `xor` helper and the unrelated Hyundai `simk` entry);
//! `data/ddt4all/` has no BMW/MINI/Rolls-Royce ECU JSON. See
//! `docs/gaps_bmw.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::{self, Json};
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BmwTier {
    A,
    B,
}

impl BmwTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            BmwTier::A => "A",
            BmwTier::B => "B",
        }
    }
}

/// One BMW / MINI / Rolls-Royce model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BmwModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: BmwTier,
}

/// BMW / MINI / Rolls-Royce model families for the Turkey-market priority
/// list (PLAN §10.3).
///
/// Brands use the canonical ids `bmw`, `mini`, `rolls-royce`; ids are unique
/// lowercase-kebab. Tier A covers the PLAN §10.3 target families (15
/// families: BMW 1 Series E87/F20/F40, 3 Series E90/F30/G20, 5 Series
/// E60/F10/G30, 7 Series E65/F01/G11, X1 E84/F48/U11, X3 E83/F25/G01, X5
/// E53/E70/F15/G05, X6 E71/F16/G06, i3, i4, iX, iX3, iX1; MINI Hatch
/// R56/F56/J01, Countryman R60/F60/U25). Tier B covers the optional
/// EV / niche / new families (BMW i5, i7, i8, XM, Z4, 2 Series; MINI Clubman,
/// Aceman, Cooper SE/E; Rolls-Royce Ghost, Phantom, Cullinan, Spectre).
/// Platform strings are descriptive only. Entries are grouped by brand in
/// first-appearance order (used by [`bmw_report_json`]).
pub static BMW_MODELS: &[BmwModel] = &[
    // BMW — Tier A
    BmwModel {
        id: "bmw-1-series",
        brand: "bmw",
        model: "1 Series",
        years: "2004–2025",
        platform: "E87 / F20 / F40 (UKL / FAAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-3-series",
        brand: "bmw",
        model: "3 Series",
        years: "2005–2025",
        platform: "E90 / F30 / G20 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-5-series",
        brand: "bmw",
        model: "5 Series",
        years: "2003–2025",
        platform: "E60 / F10 / G30 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-7-series",
        brand: "bmw",
        model: "7 Series",
        years: "2002–2025",
        platform: "E65 / F01 / G11 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-x1",
        brand: "bmw",
        model: "X1",
        years: "2009–2025",
        platform: "E84 / F48 / U11 (UKL / FAAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-x3",
        brand: "bmw",
        model: "X3",
        years: "2004–2025",
        platform: "E83 / F25 / G01 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-x5",
        brand: "bmw",
        model: "X5",
        years: "2000–2025",
        platform: "E53 / E70 / F15 / G05 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-x6",
        brand: "bmw",
        model: "X6",
        years: "2008–2025",
        platform: "E71 / F16 / G06 (CLAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-i3",
        brand: "bmw",
        model: "i3",
        years: "2013–2025",
        platform: "I01 (LifeDrive)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-i4",
        brand: "bmw",
        model: "i4",
        years: "2021–2025",
        platform: "G26 (CLAR-We)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-ix",
        brand: "bmw",
        model: "iX",
        years: "2021–2025",
        platform: "I20 (CLAR-We)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-ix3",
        brand: "bmw",
        model: "iX3",
        years: "2020–2025",
        platform: "G08 (CLAR-We)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "bmw-ix1",
        brand: "bmw",
        model: "iX1",
        years: "2022–2025",
        platform: "U11 (FAAR-We)",
        tier: BmwTier::A,
    },
    // BMW — Tier B
    BmwModel {
        id: "bmw-i5",
        brand: "bmw",
        model: "i5",
        years: "2023–2025",
        platform: "G60 (CLAR-We)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "bmw-i7",
        brand: "bmw",
        model: "i7",
        years: "2022–2025",
        platform: "G70 (CLAR-We)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "bmw-i8",
        brand: "bmw",
        model: "i8",
        years: "2014–2020",
        platform: "I12 (LifeDrive)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "bmw-xm",
        brand: "bmw",
        model: "XM",
        years: "2022–2025",
        platform: "G09 (CLAR-We)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "bmw-z4",
        brand: "bmw",
        model: "Z4",
        years: "2002–2025",
        platform: "E85 / E89 / G29 (CLAR)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "bmw-2-series",
        brand: "bmw",
        model: "2 Series",
        years: "2014–2025",
        platform: "F22 / F44 / G42 (UKL / CLAR)",
        tier: BmwTier::B,
    },
    // MINI — Tier A
    BmwModel {
        id: "mini-hatch",
        brand: "mini",
        model: "Hatch",
        years: "2007–2025",
        platform: "R56 / F56 / J01 (UKL / FAAR)",
        tier: BmwTier::A,
    },
    BmwModel {
        id: "mini-countryman",
        brand: "mini",
        model: "Countryman",
        years: "2010–2025",
        platform: "R60 / F60 / U25 (UKL / FAAR)",
        tier: BmwTier::A,
    },
    // MINI — Tier B
    BmwModel {
        id: "mini-clubman",
        brand: "mini",
        model: "Clubman",
        years: "2007–2024",
        platform: "R55 / F54 (UKL)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "mini-aceman",
        brand: "mini",
        model: "Aceman",
        years: "2024–2025",
        platform: "FAAR (electric crossover)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "mini-cooper-se",
        brand: "mini",
        model: "Cooper SE / E",
        years: "2020–2025",
        platform: "F56 / J01 (UKL / FAAR)",
        tier: BmwTier::B,
    },
    // Rolls-Royce — Tier B
    BmwModel {
        id: "rolls-royce-ghost",
        brand: "rolls-royce",
        model: "Ghost",
        years: "2010–2025",
        platform: "RR4 / RR21 (Architecture of Luxury)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "rolls-royce-phantom",
        brand: "rolls-royce",
        model: "Phantom",
        years: "2003–2025",
        platform: "Phantom VII / VIII (Architecture of Luxury)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "rolls-royce-cullinan",
        brand: "rolls-royce",
        model: "Cullinan",
        years: "2018–2025",
        platform: "Cullinan (Architecture of Luxury)",
        tier: BmwTier::B,
    },
    BmwModel {
        id: "rolls-royce-spectre",
        brand: "rolls-royce",
        model: "Spectre",
        years: "2023–2025",
        platform: "Spectre (Architecture of Luxury EV)",
        tier: BmwTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static BmwModel> {
    BMW_MODELS
        .iter()
        .filter(|model| model.tier == BmwTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static BmwModel> {
    BMW_MODELS
        .iter()
        .filter(|model| model.tier == BmwTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static BmwModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    BMW_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static BmwModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    BMW_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local BMW/MINI/Rolls-Royce source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct BmwSources {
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

impl BmwSources {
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

/// Recursively scan `dir` and aggregate BMW/MINI/Rolls-Royce source counts.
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
pub fn scan_bmw_dir(dir: &str) -> Result<BmwSources> {
    let root = Path::new(dir);
    let mut out = BmwSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut BmwSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut BmwSources) {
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

/// Deterministic JSON report for the BMW/MINI/Rolls-Royce catalog (and
/// optionally scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `bmw`,
/// `mini`, `rolls-royce`), `models` (`[{id, brand, model, years, platform,
/// tier}]`, catalog order) and `sources` when `sources` is `Some` (see
/// [`BmwSources::to_json`]).
pub fn bmw_report_json(sources: Option<&BmwSources>) -> Json {
    let total = BMW_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in BMW_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = BMW_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = BMW_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == BmwTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = BMW_MODELS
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

/// Look up a BMW / MINI / Rolls-Royce DTC through the `bmw`, `mini` and
/// `rolls-royce` brand chains (`automotive9::brand_manufacturers` →
/// `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. `brand_manufacturers` maps all three brand ids to the
/// `BMW` manufacturer, so a known code yields at most one `("BMW", …)` pair
/// even though all three brand ids are consulted.
pub fn bmw_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["bmw", "mini", "rolls-royce"] {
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

fn read_text_lossy_bimmer(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn find_dir_bimmer(root: &Path, name: &str) -> Option<PathBuf> {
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
            if let Some(found) = find_dir_bimmer(path, name) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_json_files_bimmer(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_json_files_bimmer(&path, out)?;
        } else if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// One decoded BimmerJson job entry (a field inside a request record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerJob {
    pub name: String,
    pub byte: String,
    pub data_type: String,
    pub fact_a: String,
    pub fact_b: String,
    pub unit: String,
}

impl BimmerJob {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("byte".into(), Json::String(self.byte.clone())),
            ("data_type".into(), Json::String(self.data_type.clone())),
            ("fact_a".into(), Json::String(self.fact_a.clone())),
            ("fact_b".into(), Json::String(self.fact_b.clone())),
            ("unit".into(), Json::String(self.unit.clone())),
        ])
    }
}

/// One BimmerJson request record (keyed by its hex request bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerRequest {
    pub file: String,
    pub key: String,
    pub jobs: Vec<BimmerJob>,
}

impl BimmerRequest {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("key".into(), Json::String(self.key.clone())),
            (
                "jobs".into(),
                Json::Array(self.jobs.iter().map(BimmerJob::to_json).collect()),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerFileSummary {
    pub file: String,
    pub requests: usize,
    pub jobs: usize,
    pub unique_jobs: usize,
    pub uds_0x22_requests: usize,
}

impl BimmerFileSummary {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("requests".into(), Json::Number(self.requests as f64)),
            ("jobs".into(), Json::Number(self.jobs as f64)),
            ("unique_jobs".into(), Json::Number(self.unique_jobs as f64)),
            (
                "uds_0x22_requests".into(),
                Json::Number(self.uds_0x22_requests as f64),
            ),
        ])
    }
}

/// Parsed one BimmerJson output file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerJsonFile {
    pub summary: BimmerFileSummary,
    pub requests: Vec<BimmerRequest>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerJsonDataset {
    pub files: Vec<BimmerFileSummary>,
    pub requests: Vec<BimmerRequest>,
}

impl BimmerJsonDataset {
    pub fn job_count(&self) -> usize {
        self.requests.iter().map(|r| r.jobs.len()).sum()
    }

    pub fn unique_job_count(&self) -> usize {
        let mut names = BTreeSet::new();
        for request in &self.requests {
            for job in &request.jobs {
                if !job.name.is_empty() {
                    names.insert(job.name.as_str());
                }
            }
        }
        names.len()
    }

    pub fn uds_request_count(&self) -> usize {
        self.requests
            .iter()
            .filter(|r| r.key.to_ascii_lowercase().contains("0x22"))
            .count()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("files".into(), Json::Number(self.files.len() as f64)),
            ("requests".into(), Json::Number(self.requests.len() as f64)),
            ("jobs".into(), Json::Number(self.job_count() as f64)),
            (
                "unique_jobs".into(),
                Json::Number(self.unique_job_count() as f64),
            ),
            (
                "uds_0x22_requests".into(),
                Json::Number(self.uds_request_count() as f64),
            ),
        ])
    }

    pub fn find_file(&self, name: &str) -> Option<&BimmerFileSummary> {
        self.files
            .iter()
            .find(|f| f.file.eq_ignore_ascii_case(name.trim()))
    }

    pub fn search<'a>(
        &'a self,
        query: &str,
        limit: usize,
    ) -> Vec<(&'a BimmerRequest, &'a BimmerJob)> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for request in &self.requests {
            let req_hit = !q.is_empty()
                && (request.file.to_ascii_lowercase().contains(&q)
                    || request.key.to_ascii_lowercase().contains(&q));
            for job in &request.jobs {
                if q.is_empty()
                    || req_hit
                    || job.name.to_ascii_lowercase().contains(&q)
                    || job.byte.to_ascii_lowercase().contains(&q)
                    || job.data_type.to_ascii_lowercase().contains(&q)
                    || job.unit.to_ascii_lowercase().contains(&q)
                {
                    out.push((request, job));
                    if limit > 0 && out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}

fn bimmer_scalar(value: Option<&Json>) -> String {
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

fn bimmer_get<'a>(object: &'a Json, names: &[&str]) -> Option<&'a Json> {
    names.iter().find_map(|name| object.get(name))
}

/// Parse one BimmerJson output file (object keyed by request byte strings).
pub fn parse_bimmer_json(file: &str, text: &str) -> Result<BimmerJsonFile> {
    let root = json::parse(text)?;
    let entries = root
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("bimmer json {file}: expected JSON object")))?;
    let mut requests = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut jobs_total = 0usize;
    let mut uds_requests = 0usize;
    for (key, value) in entries {
        let trimmed_key = key.trim();
        if !trimmed_key.starts_with("0x") && !trimmed_key.starts_with("0X") {
            continue; // ", 0x0" pseudo key
        }
        let Some(items) = value.as_array() else {
            continue;
        };
        let mut jobs = Vec::new();
        for item in items {
            if item.as_object().is_none() {
                continue;
            }
            let name = bimmer_scalar(bimmer_get(item, &["NAME", "name"]));
            if name.is_empty() {
                continue;
            }
            names.insert(name.clone());
            jobs.push(BimmerJob {
                name,
                byte: bimmer_scalar(bimmer_get(item, &["BYTE", "byte"])),
                data_type: bimmer_scalar(bimmer_get(item, &["DATA_TYPE", "data_type"])),
                fact_a: bimmer_scalar(bimmer_get(item, &["FACT_A", "fact_a"])),
                fact_b: bimmer_scalar(bimmer_get(item, &["FACT_B", "fact_b"])),
                unit: bimmer_scalar(bimmer_get(item, &["MEAS", "meas", "unit"])),
            });
        }
        if key.to_ascii_lowercase().contains("0x22") {
            uds_requests += 1;
        }
        jobs_total += jobs.len();
        requests.push(BimmerRequest {
            file: file.to_string(),
            key: key.clone(),
            jobs,
        });
    }
    let summary = BimmerFileSummary {
        file: file.to_string(),
        requests: requests.len(),
        jobs: jobs_total,
        unique_jobs: names.len(),
        uds_0x22_requests: uds_requests,
    };
    Ok(BimmerJsonFile { summary, requests })
}

/// Load all BimmerJson example output files under `root` (recursively finds
/// `bimmer-json` and its `assets/example/*.json` directory).
pub fn load_bimmer_json(root: &str) -> Result<BimmerJsonDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let dir = find_dir_bimmer(base, "bimmer-json")
        .ok_or_else(|| Error::Io(format!("bimmer-json directory not found under {root}")))?;
    let example = dir.join("assets").join("example");
    let search_root = if example.is_dir() { &example } else { &dir };
    let mut files = Vec::new();
    collect_json_files_bimmer(search_root, &mut files)?;
    if files.is_empty() {
        return Err(Error::Protocol(format!(
            "no bimmer json files found under {}",
            search_root.display()
        )));
    }
    let mut summaries = Vec::new();
    let mut requests = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(search_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = read_text_lossy_bimmer(&path)?;
        let parsed = parse_bimmer_json(&rel, &text)?;
        summaries.push(parsed.summary);
        requests.extend(parsed.requests);
    }
    Ok(BimmerJsonDataset {
        files: summaries,
        requests,
    })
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
                "openlaunch-oem-bmw-{tag}-{}-{nanos}",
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
    {"hdr": "6F1", "rax": "612", "cmd": {"22": "1001"}, "signals": [
      {"id": "RPM", "path": "Engine", "name": "Engine speed",
       "fmt": {"len": 16, "div": 4, "unit": "rpm"}},
      {"id": "COOLANT", "path": "Engine", "name": "Coolant temp",
       "fmt": {"len": 8, "add": -40, "unit": "degC", "sign": true}}
    ]},
    {"hdr": "6F1", "rax": "607", "cmd": {"22": "1002"}, "signals": [
      {"id": "SOC", "fmt": {"len": 8, "mul": 0.5, "unit": "%", "max": 127}}
    ]}
  ]
}"#;

    const OBDB_SMALL: &str = r#"{"commands":[
      {"hdr":"6F1","cmd":{"22":"1001"},"signals":[
        {"id":"COOLANT","fmt":{"len":8,"add":-40,"unit":"degC"}}]}]}"#;

    #[test]
    fn catalog_has_unique_ids_valid_brands_and_tiers() {
        assert!(
            BMW_MODELS.len() >= 20,
            "expected at least 20 model families (10+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 10, "expected at least 10 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            BMW_MODELS
                .iter()
                .filter(|m| m.tier == BmwTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            BMW_MODELS
                .iter()
                .filter(|m| m.tier == BmwTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), BMW_MODELS.len());

        let allowed_brands = ["bmw", "mini", "rolls-royce"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in BMW_MODELS {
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
                (2000..=2025).contains(&start_year),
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
        assert!(brands.contains("bmw") && brands.contains("mini") && brands.contains("rolls-royce"));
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
            "bmw-1-series",
            "bmw-3-series",
            "bmw-5-series",
            "bmw-7-series",
            "bmw-x1",
            "bmw-x3",
            "bmw-x5",
            "bmw-x6",
            "bmw-i3",
            "bmw-i4",
            "bmw-ix",
            "bmw-ix3",
            "bmw-ix1",
            "mini-hatch",
            "mini-countryman",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, BmwTier::A, "{id} should be Tier A");
        }
        for id in [
            "bmw-i5",
            "bmw-i7",
            "bmw-i8",
            "bmw-xm",
            "bmw-z4",
            "bmw-2-series",
            "mini-clubman",
            "mini-aceman",
            "mini-cooper-se",
            "rolls-royce-ghost",
            "rolls-royce-phantom",
            "rolls-royce-cullinan",
            "rolls-royce-spectre",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, BmwTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the core families.
        assert_eq!(model_by_id("bmw-1-series").unwrap().years, "2004–2025");
        assert_eq!(model_by_id("bmw-3-series").unwrap().years, "2005–2025");
        assert_eq!(model_by_id("bmw-5-series").unwrap().years, "2003–2025");
        assert_eq!(model_by_id("bmw-7-series").unwrap().years, "2002–2025");
        assert_eq!(model_by_id("bmw-x1").unwrap().years, "2009–2025");
        assert_eq!(model_by_id("bmw-x3").unwrap().years, "2004–2025");
        assert_eq!(model_by_id("bmw-x5").unwrap().years, "2000–2025");
        assert_eq!(model_by_id("bmw-i3").unwrap().years, "2013–2025");
        assert_eq!(model_by_id("mini-hatch").unwrap().years, "2007–2025");
        assert_eq!(model_by_id("mini-countryman").unwrap().years, "2010–2025");
        assert_eq!(BmwTier::A.as_str(), "A");
        assert_eq!(BmwTier::B.as_str(), "B");
    }

    #[test]
    fn scan_bmw_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/bmw_e9x_e8x.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/ecus/bmw.csv", b"family,kind,request\n");
        tree.write("caruspex/pids/bmw-gen5-i4.csv", b"#@ id: bmw-gen5-i4\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/BMW-3-Series/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write(
            "obdb/BMW-3-Series/generations.yaml",
            b"generations: []\n",
        );
        tree.write("obdb/BMW-3-Series/README.md", b"notes");
        tree.write("obdb/BMW-3-Series/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/MINI-Hardtop/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/MINI-Hardtop/signalsets/v3/extra.json", b"{}");
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/kierandrewett_bmw.json", b"{\"P0301\":\"Misfire\"}");
        tree.write("dtc/nested/libre_bmw.json", b"{\"P0301\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("pids/parhipov_cars_bmw.json", b"{}");
        tree.write("refs/ediabaslib/E90_Motor.ccpage", b"<fragment/>");

        let root = tree.str_path();
        let sources = scan_bmw_dir(&root).unwrap();
        assert_eq!(
            sources,
            BmwSources {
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

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_bmw_dir(&empty.str_path()).unwrap();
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
        match scan_bmw_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_bmw_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn bmw_report_json_is_deterministic_and_carries_sources() {
        let report = bmw_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(BMW_MODELS.len() as u32)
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
        assert_eq!(brand_names, vec!["bmw", "mini", "rolls-royce"]);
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
                    .filter(|m| m.tier == BmwTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == BmwTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, BMW_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 10);
        assert!(sum_models >= 20);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), BMW_MODELS.len());
        for (entry, model) in models.iter().zip(BMW_MODELS) {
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
        assert_eq!(text, json::stringify(&bmw_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", BMW_MODELS.len())));
        assert!(text.contains("\"brand\":\"bmw\""));
        assert!(text.contains("\"brand\":\"mini\""));
        assert!(text.contains("\"brand\":\"rolls-royce\""));
        assert!(text.contains("\"id\":\"bmw-3-series\""));
        assert!(text.contains("\"id\":\"bmw-ix\""));
        assert!(text.contains("\"id\":\"mini-countryman\""));
        assert!(text.contains("\"id\":\"rolls-royce-spectre\""));

        let sources = BmwSources {
            root: "data/bmw".to_string(),
            dbc_files: 1,
            dbc_messages: 42,
            dbc_signals: 191,
            caruspex_files: 8,
            obdb_repos: 58,
            obdb_commands: 1000,
            obdb_signals: 5000,
            dtc_files: 8,
            other_files: 28,
        };
        let with_sources = bmw_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&bmw_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(BMW_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/bmw\",\"dbc_files\":1,\"dbc_messages\":42,\"dbc_signals\":191,\"caruspex_files\":8,\"obdb_repos\":58,\"obdb_commands\":1000,\"obdb_signals\":5000,\"dtc_files\":8,\"other_files\":28}"
        ));
    }

    #[test]
    fn bmw_dtc_lookup_respects_brand_mapping_and_dedupes() {
        // All three canonical brand ids map to the same Automotive-9
        // manufacturer (`BMW`), so the lookup is deduped to one pair.
        assert_eq!(
            crate::automotive9::brand_manufacturers("bmw"),
            vec!["BMW"]
        );
        assert_eq!(
            crate::automotive9::brand_manufacturers("mini"),
            vec!["BMW"]
        );
        assert_eq!(
            crate::automotive9::brand_manufacturers("rolls-royce"),
            vec!["BMW"]
        );

        let mut db = Auto9Db::parse_json("BMW", r#"{"P0301":"Cylinder 1 Misfire Detected"}"#)
            .unwrap();
        db.merge(&Auto9Db::parse_json("MINI", r#"{"P0301":"Mini misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Ford", r#"{"P0301":"Ford misfire"}"#).unwrap());

        let expected = vec![(
            "BMW".to_string(),
            "Cylinder 1 Misfire Detected".to_string(),
        )];
        assert_eq!(bmw_dtc_lookup(&db, "P0301"), expected);
        assert_eq!(bmw_dtc_lookup(&db, " p0301 "), expected);
        assert_eq!(bmw_dtc_lookup(&db, "\"P0301\""), expected);
        assert!(bmw_dtc_lookup(&db, "P9999").is_empty());

        // A dictionary that only has an unmapped manufacturer name (MINI)
        // never leaks into the BMW chain.
        let mini_only =
            Auto9Db::parse_json("MINI", r#"{"P0301":"Mini misfire"}"#).unwrap();
        assert!(bmw_dtc_lookup(&mini_only, "P0301").is_empty());

        // Other-mapped manufacturers (Ford) never leak either.
        let ford_only = Auto9Db::parse_json("Ford", r#"{"P0301":"Ford misfire"}"#).unwrap();
        assert!(bmw_dtc_lookup(&ford_only, "P0301").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("BMW", "{}").unwrap();
        assert!(bmw_dtc_lookup(&empty, "P0301").is_empty());
    }

    #[test]
    fn real_data_bmw_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(bmw_dir) = ["data/bmw", "../../data/bmw"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_bmw_dir(bmw_dir).expect("scan data/bmw");
        println!(
            "oem_bmw smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(bmw_dir)
            .expect("read data/bmw")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_bmw_dir(&path) {
                println!(
                    "oem_bmw source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        collect_files(Path::new(bmw_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(bmw_dir))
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
                            println!("oem_bmw dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_bmw dbc: {rel} PARSE_FAILED")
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
                                    "oem_bmw obdb: {rel} EMPTY commands=0 signals={signals}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_bmw obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_bmw parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local BMW/MINI/Rolls-Royce DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_bmw auto9: dir={} total={} manufacturers={} BMW={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("BMW")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        assert_eq!(auto9.manufacturer_codes("BMW"), Some(4781));
        assert!(auto9.manufacturer_codes("MINI").is_none());
        assert!(auto9.manufacturer_codes("Rolls-Royce").is_none());

        for (code, description) in [
            ("P0301", "Cylinder 1 Misfire Detected"),
            ("P0171", "System Too Lean"),
            ("P0420", "Catalyst System Efficiency Below Threshold"),
        ] {
            let found = bmw_dtc_lookup(&auto9, code);
            println!("oem_bmw dtc: {code} -> {found:?}");
            assert_eq!(found, vec![("BMW".to_string(), description.to_string())]);
        }
        assert!(bmw_dtc_lookup(&auto9, "P99999").is_empty());
    }

    #[test]
    fn bimmer_json_parser_and_search() {
        let parsed = parse_bimmer_json(
            "fixture.json",
            r#"{", 0x0":[{"NAME":"ENDE","BYTE":"1"}],
               "0xB8, 0x12, 0xF1, 0x3, 0x22, 0x40, 0x0, 0x3A":[
                 {"NAME":"TI_W","BYTE":"7","DATA_TYPE":"5","FACT_A":"0.016","FACT_B":"0","MEAS":"ms"},
                 {"NAME":"TI_W2","BYTE":"9","DATA_TYPE":"5","FACT_A":"0,016","FACT_B":"0","MEAS":"ms"}
               ],
               "0x12, 0x5, 0x2B, 0x1, 0x3D":[{"NAME":"STATUS","BYTE":"5","DATA_TYPE":"2","MEAS":""}]}"#,
        )
        .unwrap();
        assert_eq!(parsed.summary.file, "fixture.json");
        assert_eq!(parsed.summary.requests, 2);
        assert_eq!(parsed.summary.jobs, 3);
        assert_eq!(parsed.summary.unique_jobs, 3);
        assert_eq!(parsed.summary.uds_0x22_requests, 1);
        assert_eq!(parsed.requests[0].jobs[0].name, "TI_W");
        assert_eq!(parsed.requests[0].jobs[1].fact_a, "0,016");
        assert!(parse_bimmer_json("bad.json", "[]").is_err());
        let fixture_ds = BimmerJsonDataset {
            files: vec![parsed.summary.clone()],
            requests: parsed.requests.clone(),
        };
        assert_eq!(fixture_ds.search("TI_W", 0).len(), 2);
        assert_eq!(fixture_ds.search("fixture.json", 1).len(), 1);
        assert_eq!(fixture_ds.summary_json().get("jobs").and_then(Json::as_u32), Some(3));

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-bimmer-json-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ex = tmp
            .join("bimmer-json")
            .join("assets")
            .join("example");
        std::fs::create_dir_all(&ex).unwrap();
        std::fs::write(
            ex.join("sample.json"),
            r#"{"0xB8, 0x12, 0xF1, 0x3, 0x22, 0x40, 0x0, 0x3A":[{"NAME":"TI_W","BYTE":"7","DATA_TYPE":"5","FACT_A":"0.016","MEAS":"ms"}]}"#,
        )
        .unwrap();
        let loaded = load_bimmer_json(&tmp.to_string_lossy()).unwrap();
        assert_eq!(loaded.files.len(), 1);
        assert_eq!(loaded.files[0].file, "sample.json");
        assert_eq!(loaded.job_count(), 1);
        assert!(load_bimmer_json("/no-such-bimmer-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/bmw", "../../data/bmw"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_bimmer_json(base).unwrap();
            assert_eq!(data.files.len(), 6);
            assert_eq!(data.requests.len(), 174);
            assert_eq!(data.job_count(), 858);
            assert_eq!(data.unique_job_count(), 383);
            assert_eq!(data.uds_request_count(), 68);
            let mev = data.find_file("mev9n46_output_full.json").unwrap();
            assert_eq!(mev.requests, 41);
            assert_eq!(mev.jobs, 215);
            let ms = data.find_file("ms430ds0_output_full.json").unwrap();
            assert_eq!(ms.requests, 42);
            assert_eq!(ms.jobs, 174);
            assert_eq!(data.search("TI_W", 0).len(), 2);
            assert!(!data
                .search("0xB8, 0x12, 0xF1, 0x3, 0x22, 0x40, 0x0, 0x3A", 0)
                .is_empty());
            assert!(data.search("SAF_DIAG_MAX", 0).len() > 0);
            eprintln!(
                "bimmer smoke: files={} requests={} jobs={} unique_jobs={} uds_0x22={}",
                data.files.len(),
                data.requests.len(),
                data.job_count(),
                data.unique_job_count(),
                data.uds_request_count()
            );
            break;
        }
    }
}
