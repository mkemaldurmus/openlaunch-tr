//! Global established brands OEM depth module (WP4 brand group #15a:
//! Subaru, Suzuki, Volvo / Polestar, JLR (Land Rover / Jaguar) and Tesla).
//!
//! Descriptive model-family catalog for the seven brands plus a deterministic
//! scanner for the local-only source corpus under `data/global/` (opendbc and
//! community `.dbc` databases, Caruspex CSV exports, OBDb signalsets, DTC
//! dictionaries and reference notes). The catalog is metadata only: it
//! contains no CAN IDs, DIDs, DTCs or routines. No data is embedded;
//! everything is read at runtime from the local directory passed to
//! [`scan_global_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`global_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical
//! brand ids `subaru`, `suzuki`, `volvo`, `polestar`, `land-rover`, `jaguar`
//! and `tesla` via `automotive9::brand_manufacturers`. Today that mapping has
//! no entry for any of the seven brands and `data/automotive9/` has no
//! dictionary for them (only AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda,
//! Mitsubishi, Nissan, Volkswagen), so the lookup returns an empty list; the
//! iteration already covers every brand id (deduplicated, order-preserving)
//! so a future mapping/file is picked up without touching this module.
//!
//! `seedkey.rs` currently has no Subaru/Suzuki/Volvo/Polestar/JLR/Tesla
//! specific algorithm (only generic helpers such as `xor` / `array-reverse`);
//! `data/ddt4all/` has no projects or ECU JSON for these brands. See
//! `docs/gaps_global.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Canonical brand ids covered by this group, in catalog / report order.
pub const GLOBAL_BRANDS: &[&str] = &[
    "subaru",
    "suzuki",
    "volvo",
    "polestar",
    "land-rover",
    "jaguar",
    "tesla",
];

/// Priority tier: A = mainstream model families, B = niche / regional / new
/// EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalTier {
    A,
    B,
}

impl GlobalTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            GlobalTier::A => "A",
            GlobalTier::B => "B",
        }
    }
}

/// One global established-brand model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: GlobalTier,
}

/// Global established-brand model families (WP4 brand group #15a).
///
/// Brands use the canonical ids `subaru`, `suzuki`, `volvo`, `polestar`,
/// `land-rover`, `jaguar` and `tesla`; ids are unique lowercase-kebab and
/// prefixed with the brand id. Tier A covers mainstream families (Subaru
/// Forester, XV/Crosstrek, Impreza, Outback, Legacy, WRX, BRZ; Suzuki Swift,
/// Vitara, S-Cross, Jimny, Vitara Brezza, Baleno, Ignis, SX4, Celerio; Volvo
/// XC40, XC60, XC90, S60, V40, S90/V90; Polestar 2; Land Rover Range Rover,
/// Range Rover Sport, Evoque, Velar, Discovery, Discovery Sport, Defender;
/// Jaguar F-Pace, XE, XF; Tesla Model 3, Model Y, Model S, Model X). Tier B
/// covers the optional niche / regional / new EV families (Subaru Ascent,
/// Solterra, Levorg; Suzuki Across/Swace; Volvo EX30, EX90; Polestar 3,
/// Polestar 4; Land Rover Freelander; Jaguar I-Pace, E-Pace; Tesla
/// Cybertruck). Platform strings are descriptive only. Entries are grouped
/// by brand in first-appearance order (used by [`global_report_json`]).
pub static GLOBAL_MODELS: &[GlobalModel] = &[
    // Subaru — Tier A
    GlobalModel {
        id: "subaru-forester",
        brand: "subaru",
        model: "Forester",
        years: "2008–2025",
        platform: "SH / SJ / SK (Forester)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-xv-crosstrek",
        brand: "subaru",
        model: "XV / Crosstrek",
        years: "2012–2025",
        platform: "GP / GT / GU (XV / Crosstrek)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-impreza",
        brand: "subaru",
        model: "Impreza",
        years: "2007–2025",
        platform: "GE/GH / GJ / GK/GT (Impreza)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-outback",
        brand: "subaru",
        model: "Outback",
        years: "2009–2025",
        platform: "BR / BS / BT (Outback)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-legacy",
        brand: "subaru",
        model: "Legacy",
        years: "2009–2024",
        platform: "BM/BR / BN / BW (Legacy)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-wrx",
        brand: "subaru",
        model: "WRX",
        years: "2014–2025",
        platform: "VA / VB (WRX)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "subaru-brz",
        brand: "subaru",
        model: "BRZ",
        years: "2012–2025",
        platform: "ZC6 / ZD8 (BRZ)",
        tier: GlobalTier::A,
    },
    // Subaru — Tier B
    GlobalModel {
        id: "subaru-ascent",
        brand: "subaru",
        model: "Ascent",
        years: "2018–2025",
        platform: "WM (Ascent; US-market SUV)",
        tier: GlobalTier::B,
    },
    GlobalModel {
        id: "subaru-solterra",
        brand: "subaru",
        model: "Solterra",
        years: "2022–2025",
        platform: "e-TNGA (Solterra BEV; bZ4X twin)",
        tier: GlobalTier::B,
    },
    GlobalModel {
        id: "subaru-levorg",
        brand: "subaru",
        model: "Levorg",
        years: "2014–2025",
        platform: "VM / VN (Levorg)",
        tier: GlobalTier::B,
    },
    // Suzuki — Tier A
    GlobalModel {
        id: "suzuki-swift",
        brand: "suzuki",
        model: "Swift",
        years: "2010–2025",
        platform: "ZC72S / ZC82S / ZC33S (Swift)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-vitara",
        brand: "suzuki",
        model: "Vitara",
        years: "2015–2025",
        platform: "LY (Vitara)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-s-cross",
        brand: "suzuki",
        model: "S-Cross",
        years: "2013–2025",
        platform: "JY / YD (S-Cross)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-jimny",
        brand: "suzuki",
        model: "Jimny",
        years: "2018–2025",
        platform: "JB74 (Jimny)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-vitara-brezza",
        brand: "suzuki",
        model: "Vitara Brezza",
        years: "2016–2025",
        platform: "YF (Vitara Brezza)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-baleno",
        brand: "suzuki",
        model: "Baleno",
        years: "2015–2025",
        platform: "WB / EW (Baleno)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-ignis",
        brand: "suzuki",
        model: "Ignis",
        years: "2016–2024",
        platform: "FF (Ignis)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-sx4",
        brand: "suzuki",
        model: "SX4",
        years: "2006–2014",
        platform: "GY / EY (SX4)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "suzuki-celerio",
        brand: "suzuki",
        model: "Celerio",
        years: "2014–2023",
        platform: "LF (Celerio)",
        tier: GlobalTier::A,
    },
    // Suzuki — Tier B
    GlobalModel {
        id: "suzuki-across",
        brand: "suzuki",
        model: "Across / Swace",
        years: "2020–2025",
        platform: "GA-K (Across; RAV4 twin) / E210 (Swace; Corolla twin)",
        tier: GlobalTier::B,
    },
    // Volvo — Tier A
    GlobalModel {
        id: "volvo-xc40",
        brand: "volvo",
        model: "XC40",
        years: "2017–2025",
        platform: "CMA (XC40)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "volvo-xc60",
        brand: "volvo",
        model: "XC60",
        years: "2008–2025",
        platform: "Y20 / SPA (XC60)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "volvo-xc90",
        brand: "volvo",
        model: "XC90",
        years: "2002–2025",
        platform: "P2 / SPA (XC90)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "volvo-s60",
        brand: "volvo",
        model: "S60",
        years: "2010–2025",
        platform: "Y20 / SPA (S60)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "volvo-v40",
        brand: "volvo",
        model: "V40",
        years: "2012–2019",
        platform: "Compact hatchback platform (V40)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "volvo-s90-v90",
        brand: "volvo",
        model: "S90 / V90",
        years: "2016–2025",
        platform: "SPA (S90 / V90)",
        tier: GlobalTier::A,
    },
    // Volvo — Tier B
    GlobalModel {
        id: "volvo-ex30",
        brand: "volvo",
        model: "EX30",
        years: "2024–2025",
        platform: "SEA (EX30 BEV)",
        tier: GlobalTier::B,
    },
    GlobalModel {
        id: "volvo-ex90",
        brand: "volvo",
        model: "EX90",
        years: "2024–2025",
        platform: "SPA2 (EX90 BEV)",
        tier: GlobalTier::B,
    },
    // Polestar — Tier A
    GlobalModel {
        id: "polestar-2",
        brand: "polestar",
        model: "Polestar 2",
        years: "2020–2025",
        platform: "CMA (Polestar 2 BEV)",
        tier: GlobalTier::A,
    },
    // Polestar — Tier B
    GlobalModel {
        id: "polestar-3",
        brand: "polestar",
        model: "Polestar 3",
        years: "2023–2025",
        platform: "SPA2 (Polestar 3 BEV)",
        tier: GlobalTier::B,
    },
    GlobalModel {
        id: "polestar-4",
        brand: "polestar",
        model: "Polestar 4",
        years: "2024–2025",
        platform: "SEA (Polestar 4 BEV)",
        tier: GlobalTier::B,
    },
    // Land Rover — Tier A
    GlobalModel {
        id: "land-rover-range-rover",
        brand: "land-rover",
        model: "Range Rover",
        years: "2012–2025",
        platform: "L405 / L460 (Range Rover)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-range-rover-sport",
        brand: "land-rover",
        model: "Range Rover Sport",
        years: "2013–2025",
        platform: "L494 / L461 (Range Rover Sport)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-evoque",
        brand: "land-rover",
        model: "Evoque",
        years: "2011–2025",
        platform: "L538 / L551 (Evoque)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-velar",
        brand: "land-rover",
        model: "Range Rover Velar",
        years: "2017–2025",
        platform: "L560 (Range Rover Velar)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-discovery",
        brand: "land-rover",
        model: "Discovery",
        years: "2017–2025",
        platform: "L462 (Discovery)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-discovery-sport",
        brand: "land-rover",
        model: "Discovery Sport",
        years: "2014–2025",
        platform: "L550 (Discovery Sport)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "land-rover-defender",
        brand: "land-rover",
        model: "Defender",
        years: "2020–2025",
        platform: "L663 (Defender)",
        tier: GlobalTier::A,
    },
    // Land Rover — Tier B
    GlobalModel {
        id: "land-rover-freelander",
        brand: "land-rover",
        model: "Freelander",
        years: "2010–2015",
        platform: "L359 (Freelander 2 / LR2)",
        tier: GlobalTier::B,
    },
    // Jaguar — Tier A
    GlobalModel {
        id: "jaguar-f-pace",
        brand: "jaguar",
        model: "F-Pace",
        years: "2016–2025",
        platform: "X761 (F-Pace)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "jaguar-xe",
        brand: "jaguar",
        model: "XE",
        years: "2015–2024",
        platform: "X760 (XE)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "jaguar-xf",
        brand: "jaguar",
        model: "XF",
        years: "2015–2025",
        platform: "X260 (XF)",
        tier: GlobalTier::A,
    },
    // Jaguar — Tier B
    GlobalModel {
        id: "jaguar-i-pace",
        brand: "jaguar",
        model: "I-Pace",
        years: "2018–2024",
        platform: "X590 (I-Pace BEV)",
        tier: GlobalTier::B,
    },
    GlobalModel {
        id: "jaguar-e-pace",
        brand: "jaguar",
        model: "E-Pace",
        years: "2017–2024",
        platform: "X540 (E-Pace)",
        tier: GlobalTier::B,
    },
    // Tesla — Tier A
    GlobalModel {
        id: "tesla-model-3",
        brand: "tesla",
        model: "Model 3",
        years: "2017–2025",
        platform: "Tesla compact EV platform (Model 3)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "tesla-model-y",
        brand: "tesla",
        model: "Model Y",
        years: "2020–2025",
        platform: "Tesla compact EV platform (Model Y)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "tesla-model-s",
        brand: "tesla",
        model: "Model S",
        years: "2012–2025",
        platform: "Tesla full-size EV platform (Model S)",
        tier: GlobalTier::A,
    },
    GlobalModel {
        id: "tesla-model-x",
        brand: "tesla",
        model: "Model X",
        years: "2015–2025",
        platform: "Tesla full-size EV platform (Model X)",
        tier: GlobalTier::A,
    },
    // Tesla — Tier B
    GlobalModel {
        id: "tesla-cybertruck",
        brand: "tesla",
        model: "Cybertruck",
        years: "2024–2025",
        platform: "Tesla stainless-steel pickup platform (Cybertruck)",
        tier: GlobalTier::B,
    },
];

/// Tier A (mainstream priority) model families.
pub fn tier_a_models() -> Vec<&'static GlobalModel> {
    GLOBAL_MODELS
        .iter()
        .filter(|model| model.tier == GlobalTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static GlobalModel> {
    GLOBAL_MODELS
        .iter()
        .filter(|model| model.tier == GlobalTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static GlobalModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    GLOBAL_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static GlobalModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    GLOBAL_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local global-brands source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalSources {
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

impl GlobalSources {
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

/// Recursively scan `dir` and aggregate global-brand source counts.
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
pub fn scan_global_dir(dir: &str) -> Result<GlobalSources> {
    let root = Path::new(dir);
    let mut out = GlobalSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut GlobalSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut GlobalSources) {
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

/// Deterministic JSON report for the global-brand catalog (and optionally
/// scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `subaru`,
/// `suzuki`, `volvo`, `polestar`, `land-rover`, `jaguar`, `tesla`), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`GlobalSources::to_json`]).
pub fn global_report_json(sources: Option<&GlobalSources>) -> Json {
    let total = GLOBAL_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in GLOBAL_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = GLOBAL_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = GLOBAL_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == GlobalTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = GLOBAL_MODELS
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

/// Look up a DTC for the seven global established brands through their brand
/// chains (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `brand_manufacturers` has no mapping for any of
/// `subaru`, `suzuki`, `volvo`, `polestar`, `land-rover`, `jaguar` or `tesla`
/// and `data/automotive9/` has no dictionary for them, so the result is always
/// empty; the iteration is already wired for a future mapping or dictionary
/// file.
pub fn global_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in GLOBAL_BRANDS {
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

fn read_text_lossy_opendbc(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn find_dir_opendbc(root: &Path, name: &str) -> Option<PathBuf> {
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
            if let Some(found) = find_dir_opendbc(path, name) {
                return Some(found);
            }
        }
    }
    None
}

fn collect_files_opendbc(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files_opendbc(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// One UDS Data Identifier from `opendbc/car/uds.py`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpendbcDid {
    pub name: String,
    pub value: String,
}

impl OpendbcDid {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("value".into(), Json::String(self.value.clone())),
        ])
    }
}

/// One `(Ecu.<name>, 0x<addr>, <subaddr>)` tuple found in opendbc sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpendbcFingerprint {
    pub brand: String,
    pub file: String,
    pub ecu: String,
    pub address: String,
    pub subaddr: String,
}

impl OpendbcFingerprint {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("brand".into(), Json::String(self.brand.clone())),
            ("file".into(), Json::String(self.file.clone())),
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("address".into(), Json::String(self.address.clone())),
            ("subaddr".into(), Json::String(self.subaddr.clone())),
        ])
    }
}

/// Per-brand summary of the opendbc `car/` tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpendbcBrand {
    pub brand: String,
    pub files: usize,
    pub py_files: usize,
    pub fingerprint_count: usize,
    pub unique_addresses: Vec<String>,
    pub fw_literals: usize,
    pub read_data_by_identifier_refs: usize,
    pub did_refs: Vec<String>,
    pub std_queries: Vec<String>,
    pub request_count: usize,
}

impl OpendbcBrand {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("brand".into(), Json::String(self.brand.clone())),
            ("files".into(), Json::Number(self.files as f64)),
            ("py_files".into(), Json::Number(self.py_files as f64)),
            (
                "fingerprint_count".into(),
                Json::Number(self.fingerprint_count as f64),
            ),
            (
                "unique_addresses".into(),
                Json::Array(
                    self.unique_addresses
                        .iter()
                        .map(|a| Json::String(a.clone()))
                        .collect(),
                ),
            ),
            (
                "fw_literals".into(),
                Json::Number(self.fw_literals as f64),
            ),
            (
                "read_data_by_identifier_refs".into(),
                Json::Number(self.read_data_by_identifier_refs as f64),
            ),
            (
                "did_refs".into(),
                Json::Array(
                    self.did_refs
                        .iter()
                        .map(|d| Json::String(d.clone()))
                        .collect(),
                ),
            ),
            (
                "std_queries".into(),
                Json::Array(
                    self.std_queries
                        .iter()
                        .map(|q| Json::String(q.clone()))
                        .collect(),
                ),
            ),
            (
                "request_count".into(),
                Json::Number(self.request_count as f64),
            ),
        ])
    }
}

/// Parsed opendbc `car/` tree index (UDS 0x22 FW query addresses,
/// fingerprints and DIDs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpendbcCarIndex {
    pub root: String,
    pub files: usize,
    pub py_files: usize,
    pub did_table: Vec<OpendbcDid>,
    pub brands: Vec<OpendbcBrand>,
    pub fingerprints: Vec<OpendbcFingerprint>,
    pub fw_literals: usize,
    pub request_count: usize,
    pub read_data_by_identifier_refs: usize,
}

impl OpendbcCarIndex {
    pub fn summary_json(&self) -> Json {
        let unique_addrs: BTreeSet<String> = self
            .fingerprints
            .iter()
            .map(|f| normalize_opendbc_addr(&f.address))
            .collect();
        Json::Object(vec![
            ("root".into(), Json::String(self.root.clone())),
            ("files".into(), Json::Number(self.files as f64)),
            ("py_files".into(), Json::Number(self.py_files as f64)),
            ("brands".into(), Json::Number(self.brands.len() as f64)),
            (
                "fingerprints".into(),
                Json::Number(self.fingerprints.len() as f64),
            ),
            (
                "unique_addresses".into(),
                Json::Number(unique_addrs.len() as f64),
            ),
            ("dids".into(), Json::Number(self.did_table.len() as f64)),
            (
                "fw_literals".into(),
                Json::Number(self.fw_literals as f64),
            ),
            (
                "requests".into(),
                Json::Number(self.request_count as f64),
            ),
            (
                "read_data_by_identifier_refs".into(),
                Json::Number(self.read_data_by_identifier_refs as f64),
            ),
        ])
    }

    pub fn find_brand(&self, brand: &str) -> Option<&OpendbcBrand> {
        self.brands
            .iter()
            .find(|b| b.brand.eq_ignore_ascii_case(brand.trim()))
    }

    pub fn fingerprints_for_address(&self, address: &str) -> Vec<&OpendbcFingerprint> {
        let wanted = normalize_opendbc_addr(address);
        if wanted.is_empty() {
            return Vec::new();
        }
        self.fingerprints
            .iter()
            .filter(|f| normalize_opendbc_addr(&f.address) == wanted)
            .collect()
    }

    pub fn search_fingerprints(&self, query: &str, limit: usize) -> Vec<&OpendbcFingerprint> {
        let q = query.trim().to_ascii_lowercase();
        self.fingerprints
            .iter()
            .filter(|f| {
                q.is_empty()
                    || f.brand.to_ascii_lowercase().contains(&q)
                    || f.file.to_ascii_lowercase().contains(&q)
                    || f.ecu.to_ascii_lowercase().contains(&q)
                    || f.address.to_ascii_lowercase().contains(&q)
                    || normalize_opendbc_addr(&f.address) == normalize_opendbc_addr(&q)
                    || f.subaddr.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn lookup_did(&self, name_or_hex: &str) -> Option<&OpendbcDid> {
        let q = name_or_hex.trim();
        if q.is_empty() {
            return None;
        }
        let qhex = normalize_opendbc_addr(q);
        self.did_table.iter().find(|d| {
            d.name.eq_ignore_ascii_case(q)
                || normalize_opendbc_addr(&d.value) == qhex
        })
    }
}

fn normalize_opendbc_addr(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    let t = t.strip_prefix("0x").unwrap_or(&t);
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_hexdigit()) {
        // Trim leading zeros but keep at least one digit.
        let trimmed = t.trim_start_matches('0');
        if trimmed.is_empty() {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        t.to_string()
    }
}

fn opendbc_brand_of(rel: &str) -> String {
    if let Some(rest) = rel.strip_prefix("opendbc/car/") {
        if let Some((first, _)) = rest.split_once('/') {
            if first != "tests" {
                return first.to_string();
            }
        }
    }
    "core".to_string()
}

fn parse_opendbc_did_table(uds_text: &str) -> Vec<OpendbcDid> {
    let mut out = Vec::new();
    let mut in_class = false;
    for line in uds_text.lines() {
        let trimmed = line.trim();
        if line.starts_with("class DATA_IDENTIFIER_TYPE") {
            in_class = true;
            continue;
        }
        if !in_class {
            continue;
        }
        if line.starts_with("class ") {
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with(char::is_whitespace) {
            break;
        }
        if let Some((name, value)) = trimmed.split_once('=') {
            let name = name.trim();
            let value = value.trim();
            if !name.is_empty()
                && (value.starts_with("0x") || value.starts_with("0X"))
                && value[2..].chars().all(|c| c.is_ascii_hexdigit())
            {
                out.push(OpendbcDid {
                    name: name.to_string(),
                    value: format!("0x{}", value[2..].to_ascii_uppercase()),
                });
            }
        }
    }
    out
}

fn extract_ident_after(text: &str, start: usize) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len() {
        let c = bytes[end] as char;
        if c.is_ascii_alphanumeric() || c == '_' {
            end += 1;
        } else {
            break;
        }
    }
    (text[start..end].to_string(), end)
}

fn scan_fingerprints_in_text(
    brand: &str,
    rel: &str,
    text: &str,
) -> Vec<OpendbcFingerprint> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(offset) = text[pos..].find("(Ecu.") {
        let start = pos + offset;
        let ecu_start = start + 5;
        let Some(close_rel) = text[start..].find(')') else {
            break;
        };
        let close = start + close_rel;
        let inner = &text[ecu_start..close];
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let ecu = parts[0].trim();
            let addr = parts[1].trim();
            let sub = parts[2].trim();
            let addr_ok = (addr.starts_with("0x") || addr.starts_with("0X"))
                && addr.len() > 2
                && addr[2..].chars().all(|c| c.is_ascii_hexdigit());
            let sub_ok = sub == "None"
                || ((sub.starts_with("0x") || sub.starts_with("0X"))
                    && sub.len() > 2
                    && sub[2..].chars().all(|c| c.is_ascii_hexdigit()))
                || sub.chars().all(|c| c.is_ascii_digit());
            if !ecu.is_empty() && addr_ok && sub_ok {
                out.push(OpendbcFingerprint {
                    brand: brand.to_string(),
                    file: rel.to_string(),
                    ecu: ecu.to_string(),
                    address: addr.to_string(),
                    subaddr: sub.to_string(),
                });
            }
        }
        pos = close + 1;
    }
    out
}

fn count_byte_literals(text: &str) -> usize {
    let mut count = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 2 <= bytes.len() {
        if bytes[i] == b'b' && bytes[i + 1] == b'\'' {
            count += 1;
            i += 2;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\'' {
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    count
}

/// Load and index the opendbc `car/` tree under `root` (recursively finds
/// `opendbc-car`).
pub fn load_opendbc_car(root: &str) -> Result<OpendbcCarIndex> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let dir = find_dir_opendbc(base, "opendbc-car")
        .ok_or_else(|| Error::Io(format!("opendbc-car directory not found under {root}")))?;
    let mut files = Vec::new();
    collect_files_opendbc(&dir, &mut files)?;
    files.sort();
    let mut did_table = Vec::new();
    for path in &files {
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "uds.py")
        {
            did_table = parse_opendbc_did_table(&read_text_lossy_opendbc(path)?);
            break;
        }
    }
    let mut brand_files: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut brand_fps: BTreeMap<String, usize> = BTreeMap::new();
    let mut brand_addrs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut brand_fw: BTreeMap<String, usize> = BTreeMap::new();
    let mut brand_r22: BTreeMap<String, usize> = BTreeMap::new();
    let mut brand_dids: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut brand_std: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut brand_req: BTreeMap<String, usize> = BTreeMap::new();
    let mut fingerprints = Vec::new();
    let mut py_files = 0usize;
    let mut fw_literals = 0usize;
    let mut request_count = 0usize;
    let mut read_data_refs = 0usize;
    for path in &files {
        let rel = path
            .strip_prefix(&dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let brand = opendbc_brand_of(&rel);
        let entry = brand_files.entry(brand.clone()).or_insert((0, 0));
        entry.0 += 1;
        let is_py = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("py"));
        if !is_py {
            continue;
        }
        entry.1 += 1;
        py_files += 1;
        let text = read_text_lossy_opendbc(path)?;
        let fps = scan_fingerprints_in_text(&brand, &rel, &text);
        if !fps.is_empty() {
            *brand_fps.entry(brand.clone()).or_insert(0) += fps.len();
            let addrs = brand_addrs.entry(brand.clone()).or_default();
            for fp in &fps {
                addrs.insert(fp.address.to_ascii_lowercase());
            }
            fingerprints.extend(fps);
        }
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "fingerprints.py")
        {
            let count = count_byte_literals(&text);
            *brand_fw.entry(brand.clone()).or_insert(0) += count;
            fw_literals += count;
        }
        let r22 = text.matches("READ_DATA_BY_IDENTIFIER").count();
        if r22 > 0 {
            *brand_r22.entry(brand.clone()).or_insert(0) += r22;
            read_data_refs += r22;
        }
        let reqs = text.matches("Request(").count();
        if reqs > 0 {
            *brand_req.entry(brand.clone()).or_insert(0) += reqs;
            request_count += reqs;
        }
        let mut pos = 0usize;
        while let Some(off) = text[pos..].find("DATA_IDENTIFIER_TYPE.") {
            let start = pos + off + "DATA_IDENTIFIER_TYPE.".len();
            let (ident, end) = extract_ident_after(&text, start);
            if !ident.is_empty() {
                brand_dids.entry(brand.clone()).or_default().insert(ident);
            }
            pos = end.max(pos + 1);
        }
        let mut pos = 0usize;
        while let Some(off) = text[pos..].find("StdQueries.") {
            let start = pos + off + "StdQueries.".len();
            let (ident, end) = extract_ident_after(&text, start);
            if !ident.is_empty() {
                brand_std.entry(brand.clone()).or_default().insert(ident);
            }
            pos = end.max(pos + 1);
        }
    }
    let mut brands = Vec::new();
    for (brand, (files_count, py_count)) in &brand_files {
        brands.push(OpendbcBrand {
            brand: brand.clone(),
            files: *files_count,
            py_files: *py_count,
            fingerprint_count: brand_fps.get(brand).copied().unwrap_or(0),
            unique_addresses: brand_addrs
                .get(brand)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            fw_literals: brand_fw.get(brand).copied().unwrap_or(0),
            read_data_by_identifier_refs: brand_r22.get(brand).copied().unwrap_or(0),
            did_refs: brand_dids
                .get(brand)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            std_queries: brand_std
                .get(brand)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            request_count: brand_req.get(brand).copied().unwrap_or(0),
        });
    }
    Ok(OpendbcCarIndex {
        root: root.to_string(),
        files: files.len(),
        py_files,
        did_table,
        brands,
        fingerprints,
        fw_literals,
        request_count,
        read_data_by_identifier_refs: read_data_refs,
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
                "openlaunch-oem-global-{tag}-{}-{nanos}",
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
            GLOBAL_MODELS.len() >= 30,
            "expected at least 30 model families (12+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 12, "expected at least 12 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            GLOBAL_MODELS
                .iter()
                .filter(|m| m.tier == GlobalTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            GLOBAL_MODELS
                .iter()
                .filter(|m| m.tier == GlobalTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), GLOBAL_MODELS.len());

        let allowed_brands = [
            "subaru",
            "suzuki",
            "volvo",
            "polestar",
            "land-rover",
            "jaguar",
            "tesla",
        ];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in GLOBAL_MODELS {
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
                (2002..=2025).contains(&start_year),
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
        assert_eq!(brands.len(), 7);
        for brand in allowed_brands {
            assert!(brands.contains(brand), "no models for {brand}");
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("toyota").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        // Brand distribution in catalog order.
        assert_eq!(GLOBAL_MODELS.len(), 49);
        assert_eq!(a.len(), 37);
        assert_eq!(b.len(), 12);
        for (brand, total_count, a_count) in [
            ("subaru", 10, 7),
            ("suzuki", 10, 9),
            ("volvo", 8, 6),
            ("polestar", 3, 1),
            ("land-rover", 8, 7),
            ("jaguar", 5, 3),
            ("tesla", 5, 4),
        ] {
            let models = models_by_brand(brand);
            assert_eq!(models.len(), total_count, "{brand} model count");
            assert_eq!(
                models.iter().filter(|m| m.tier == GlobalTier::A).count(),
                a_count,
                "{brand} Tier A count"
            );
        }

        for id in [
            "subaru-forester",
            "subaru-xv-crosstrek",
            "subaru-impreza",
            "subaru-outback",
            "subaru-legacy",
            "subaru-wrx",
            "subaru-brz",
            "suzuki-swift",
            "suzuki-vitara",
            "suzuki-s-cross",
            "suzuki-jimny",
            "suzuki-vitara-brezza",
            "suzuki-baleno",
            "suzuki-ignis",
            "suzuki-sx4",
            "suzuki-celerio",
            "volvo-xc40",
            "volvo-xc60",
            "volvo-xc90",
            "volvo-s60",
            "volvo-v40",
            "volvo-s90-v90",
            "polestar-2",
            "land-rover-range-rover",
            "land-rover-range-rover-sport",
            "land-rover-evoque",
            "land-rover-velar",
            "land-rover-discovery",
            "land-rover-discovery-sport",
            "land-rover-defender",
            "jaguar-f-pace",
            "jaguar-xe",
            "jaguar-xf",
            "tesla-model-3",
            "tesla-model-y",
            "tesla-model-s",
            "tesla-model-x",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, GlobalTier::A, "{id} should be Tier A");
        }
        for id in [
            "subaru-ascent",
            "subaru-solterra",
            "subaru-levorg",
            "suzuki-across",
            "volvo-ex30",
            "volvo-ex90",
            "polestar-3",
            "polestar-4",
            "land-rover-freelander",
            "jaguar-i-pace",
            "jaguar-e-pace",
            "tesla-cybertruck",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, GlobalTier::B, "{id} should be Tier B");
        }
        // Year anchors for the core families.
        assert_eq!(model_by_id("subaru-forester").unwrap().years, "2008–2025");
        assert_eq!(model_by_id("subaru-legacy").unwrap().years, "2009–2024");
        assert_eq!(model_by_id("suzuki-sx4").unwrap().years, "2006–2014");
        assert_eq!(model_by_id("volvo-xc90").unwrap().years, "2002–2025");
        assert_eq!(model_by_id("land-rover-evoque").unwrap().years, "2011–2025");
        assert_eq!(model_by_id("jaguar-xe").unwrap().years, "2015–2024");
        assert_eq!(model_by_id("tesla-model-3").unwrap().years, "2017–2025");
        assert_eq!(GlobalTier::A.as_str(), "A");
        assert_eq!(GlobalTier::B.as_str(), "B");
    }

    #[test]
    fn scan_global_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/data/ecus/subaru.csv", b"family,kind,request\n");
        tree.write("caruspex/LICENSE", b"MIT");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Subaru-Forester/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Subaru-Forester/generations.yaml", b"generations: []\n");
        tree.write("obdb/Subaru-Forester/README.md", b"notes");
        tree.write("obdb/Subaru-Forester/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Tesla-Model-3/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/global.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/tesla.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("pids/subaru.csv", b"Name,ShortName,ModeAndPID\n");

        let root = tree.str_path();
        let sources = scan_global_dir(&root).unwrap();
        assert_eq!(
            sources,
            GlobalSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 2,
                obdb_repos: 3,
                obdb_commands: 3,
                obdb_signals: 4,
                dtc_files: 2,
                other_files: 8,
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
            Some(8)
        );

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_global_dir(&empty.str_path()).unwrap();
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
        match scan_global_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_global_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn global_report_json_is_deterministic_and_carries_sources() {
        let report = global_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(GLOBAL_MODELS.len() as u32)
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
            vec![
                "subaru",
                "suzuki",
                "volvo",
                "polestar",
                "land-rover",
                "jaguar",
                "tesla"
            ]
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
                    .filter(|m| m.tier == GlobalTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == GlobalTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, GLOBAL_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 12);
        assert!(sum_models >= 30);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), GLOBAL_MODELS.len());
        for (entry, model) in models.iter().zip(GLOBAL_MODELS) {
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
        assert_eq!(text, json::stringify(&global_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", GLOBAL_MODELS.len())));
        assert!(text.contains("\"brand\":\"subaru\""));
        assert!(text.contains("\"brand\":\"suzuki\""));
        assert!(text.contains("\"brand\":\"volvo\""));
        assert!(text.contains("\"brand\":\"polestar\""));
        assert!(text.contains("\"brand\":\"land-rover\""));
        assert!(text.contains("\"brand\":\"jaguar\""));
        assert!(text.contains("\"brand\":\"tesla\""));
        assert!(text.contains("\"id\":\"subaru-forester\""));
        assert!(text.contains("\"id\":\"suzuki-jimny\""));
        assert!(text.contains("\"id\":\"volvo-xc90\""));
        assert!(text.contains("\"id\":\"polestar-2\""));
        assert!(text.contains("\"id\":\"land-rover-defender\""));
        assert!(text.contains("\"id\":\"jaguar-i-pace\""));
        assert!(text.contains("\"id\":\"tesla-model-3\""));
        assert!(text.contains("\"id\":\"tesla-cybertruck\""));

        let sources = GlobalSources {
            root: "data/global".to_string(),
            dbc_files: 25,
            dbc_messages: 1672,
            dbc_signals: 37603,
            caruspex_files: 29,
            obdb_repos: 72,
            obdb_commands: 7192,
            obdb_signals: 10540,
            dtc_files: 10,
            other_files: 236,
        };
        let with_sources = global_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&global_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(GLOBAL_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/global\",\"dbc_files\":25,\"dbc_messages\":1672,\"dbc_signals\":37603,\"caruspex_files\":29,\"obdb_repos\":72,\"obdb_commands\":7192,\"obdb_signals\":10540,\"dtc_files\":10,\"other_files\":236}"
        ));
    }

    #[test]
    fn global_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries: GM (mapped manufacturer) plus one dictionary
        // named after each global brand (currently unmapped; once mapped the
        // conditional expectation below flips without touching the lookup).
        let mut db = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap();
        for (mfr, desc) in [
            ("Subaru", "Subaru misfire"),
            ("Suzuki", "Suzuki misfire"),
            ("Volvo", "Volvo misfire"),
            ("Polestar", "Polestar misfire"),
            ("Land Rover", "Land Rover misfire"),
            ("Jaguar", "Jaguar misfire"),
            ("Tesla", "Tesla misfire"),
        ] {
            db.merge(&Auto9Db::parse_json(mfr, &format!(r#"{{"P0300":"{desc}"}}"#)).unwrap());
        }

        // Current Automotive-9 mapping: `brand_manufacturers` has no entry
        // for any of the seven brand ids yet (gap tracked in
        // docs/gaps_global.md), so the lookup returns empty even though
        // fixture dictionaries exist. Once a mapping is added this branch
        // flips to the expected mapped result without changing the function.
        let mapped: Vec<&str> = GLOBAL_BRANDS
            .iter()
            .copied()
            .filter(|brand| !crate::automotive9::brand_manufacturers(brand).is_empty())
            .collect();
        if mapped.is_empty() {
            assert!(global_dtc_lookup(&db, "P0300").is_empty());
            assert!(global_dtc_lookup(&db, " p0300 ").is_empty());
            assert!(global_dtc_lookup(&db, "\"p0300\"").is_empty());
            assert!(global_dtc_lookup(&db, "P9999").is_empty());
        } else {
            let expected: Vec<(String, String)> = [
                ("Subaru", "Subaru misfire"),
                ("Suzuki", "Suzuki misfire"),
                ("Volvo", "Volvo misfire"),
                ("Polestar", "Polestar misfire"),
                ("Land Rover", "Land Rover misfire"),
                ("Jaguar", "Jaguar misfire"),
                ("Tesla", "Tesla misfire"),
            ]
            .iter()
            .filter(|(mfr, _)| {
                GLOBAL_BRANDS.iter().any(|brand| {
                    crate::automotive9::brand_manufacturers(brand)
                        .iter()
                        .any(|mapped_mfr| mapped_mfr.eq_ignore_ascii_case(mfr))
                })
            })
            .map(|(mfr, desc)| (mfr.to_string(), desc.to_string()))
            .collect();
            assert_eq!(global_dtc_lookup(&db, "P0300"), expected);
            assert_eq!(global_dtc_lookup(&db, " p0300 "), expected);
            assert!(global_dtc_lookup(&db, "P9999").is_empty());
        }

        // GM-only fixture (mapped manufacturer) is never returned for the
        // global-brand chain.
        let gm_only = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap();
        assert!(global_dtc_lookup(&gm_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Tesla", "{}").unwrap();
        assert!(global_dtc_lookup(&empty, "P0300").is_empty());

        // Local flexible DTC dirs merge under these canonical manufacturers.
        for (brand, expected) in [
            ("subaru", "Subaru"),
            ("suzuki", "Suzuki"),
            ("volvo", "Volvo"),
            ("polestar", "Polestar"),
            ("land-rover", "LandRover"),
            ("jaguar", "Jaguar"),
            ("tesla", "Tesla"),
        ] {
            assert_eq!(
                crate::automotive9::brand_manufacturers(brand),
                vec![expected],
                "unexpected mapping for {brand}"
            );
        }
        let _ = GLOBAL_BRANDS;
    }

    #[test]
    fn real_data_global_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(global_dir) = ["data/global", "../../data/global"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_global_dir(global_dir).expect("scan data/global");
        println!(
            "oem_global smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(global_dir)
            .expect("read data/global")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_global_dir(&path) {
                println!(
                    "oem_global source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        collect_files(Path::new(global_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(global_dir))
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
                            println!("oem_global dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_global dbc: {rel} PARSE_FAILED")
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
                                    "oem_global obdb: {rel} EMPTY commands=0 signals={signals}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_global obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_global parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local global-brand DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_global auto9: dir={} total={} manufacturers={} Subaru={:?} Suzuki={:?} Volvo={:?} Polestar={:?} LandRover={:?} Jaguar={:?} Tesla={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("Subaru"),
            auto9.manufacturer_codes("Suzuki"),
            auto9.manufacturer_codes("Volvo"),
            auto9.manufacturer_codes("Polestar"),
            auto9.manufacturer_codes("Land Rover"),
            auto9.manufacturer_codes("Jaguar"),
            auto9.manufacturer_codes("Tesla")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        for mfr in [
            "Subaru",
            "Suzuki",
            "Volvo",
            "Polestar",
            "Land Rover",
            "Jaguar",
            "Tesla",
        ] {
            assert_eq!(auto9.manufacturer_codes(mfr), None);
        }
        assert!(global_dtc_lookup(&auto9, "P0300").is_empty());
        assert!(global_dtc_lookup(&auto9, "P99999").is_empty());
    }

    #[test]
    fn opendbc_car_index_uds_addresses_and_fingerprints() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-opendbc-car-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("opendbc-car").join("opendbc").join("car");
        std::fs::create_dir_all(root.join("toyota")).unwrap();
        std::fs::write(
            root.join("uds.py"),
            "class SERVICE_TYPE(IntEnum):\n  READ_DATA_BY_IDENTIFIER = 0x22\n\nclass DATA_IDENTIFIER_TYPE(IntEnum):\n  VIN = 0xF190\n  APPLICATION_SOFTWARE_IDENTIFICATION = 0xF181\n\nclass NEXT:\n  X = 0x1\n",
        )
        .unwrap();
        std::fs::write(
            root.join("toyota").join("fingerprints.py"),
            "FW_VERSIONS = {\n (Ecu.abs, 0x7b0, None): [b'F152607060', b'F152607110'],\n (Ecu.fwdRadar, 0x750, 0xf): [b'8821F4702000'],\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("toyota").join("values.py"),
            "FW_QUERY_CONFIG = FwQueryConfig(requests=[Request([StdQueries.UDS_VERSION_REQUEST], [StdQueries.UDS_VERSION_RESPONSE])],)\n# DATA_IDENTIFIER_TYPE.VIN\n",
        )
        .unwrap();
        let idx = load_opendbc_car(&tmp.to_string_lossy()).unwrap();
        assert_eq!(idx.files, 3);
        assert_eq!(idx.py_files, 3);
        assert_eq!(idx.did_table.len(), 2);
        assert_eq!(idx.did_table[0].name, "VIN");
        assert_eq!(idx.did_table[0].value, "0xF190");
        assert_eq!(idx.fingerprints.len(), 2);
        assert_eq!(idx.find_brand("toyota").unwrap().fingerprint_count, 2);
        assert_eq!(idx.fingerprints_for_address("7b0").len(), 1);
        assert_eq!(idx.search_fingerprints("fwdRadar", 0).len(), 1);
        assert_eq!(idx.lookup_did("vin").unwrap().value, "0xF190");
        assert_eq!(idx.lookup_did("0xf181").unwrap().name, "APPLICATION_SOFTWARE_IDENTIFICATION");
        assert!(load_opendbc_car("/no-such-opendbc-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/global", "../../data/global"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_opendbc_car(base).unwrap();
            assert_eq!(data.files, 206);
            assert_eq!(data.py_files, 196);
            assert_eq!(data.brands.len(), 21);
            assert_eq!(data.did_table.len(), 31);
            assert_eq!(data.fingerprints.len(), 1037);
            assert_eq!(data.fw_literals, 5556);
            assert_eq!(data.request_count, 41);
            assert_eq!(data.read_data_by_identifier_refs, 34);
            let toyota = data.find_brand("toyota").unwrap();
            assert_eq!(toyota.fingerprint_count, 230);
            assert_eq!(toyota.unique_addresses.len(), 13);
            assert_eq!(toyota.fw_literals, 1378);
            let vw = data.find_brand("volkswagen").unwrap();
            assert_eq!(vw.fingerprint_count, 143);
            assert!(vw.did_refs.contains(&"APPLICATION_DATA_IDENTIFICATION".to_string()));
            assert_eq!(data.fingerprints_for_address("0x7b0").len(), 54);
            assert_eq!(data.lookup_did("VIN").unwrap().value, "0xF190");
            assert_eq!(data.lookup_did("0xF190").unwrap().name, "VIN");
            assert_eq!(data.search_fingerprints("0x7e0", 1).len(), 1);
            assert_eq!(data.fingerprints.len(), 1037);
            eprintln!(
                "opendbc smoke: files={} py={} brands={} dids={} fingerprints={} fw_literals={} requests={}",
                data.files,
                data.py_files,
                data.brands.len(),
                data.did_table.len(),
                data.fingerprints.len(),
                data.fw_literals,
                data.request_count
            );
            break;
        }
    }
}
