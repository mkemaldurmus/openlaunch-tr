//! Toyota / Lexus / Daihatsu OEM depth module (WP4 brand #7).
//!
//! Descriptive model-family catalog for Toyota, Lexus and Daihatsu
//! (PLAN §10.3 priority #7) plus a deterministic scanner for the local-only
//! Toyota/Lexus/Daihatsu source corpus under `data/toyota/` (opendbc `.dbc`
//! databases, Caruspex CSV exports, OBDb signalsets, DTC dictionaries and
//! reference notes). The catalog is metadata only: it contains no CAN IDs,
//! DIDs, DTCs or routines. No data is embedded; everything is read at runtime
//! from the local directory passed to [`scan_toyota_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`toyota_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical
//! brand ids `toyota`, `lexus` and `daihatsu` via
//! `automotive9::brand_manufacturers`. Today that corporate mapping has no
//! entry for any of the three brands and `data/automotive9/` has no
//! Toyota/Lexus/Daihatsu dictionary (only AlfaRomeo, BMW, Chrysler, Fiat,
//! Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen), so the lookup returns an
//! empty list; the iteration already covers all three brand ids
//! (deduplicated, order-preserving) so a future mapping/file is picked up
//! without touching this module.
//!
//! `seedkey.rs` currently has no Toyota/Lexus/Daihatsu-specific algorithm
//! (only the generic `xor` helper); `data/ddt4all/` has no Toyota/Lexus/
//! Daihatsu ECU JSON. See `docs/gaps_toyota.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToyotaTier {
    A,
    B,
}

impl ToyotaTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            ToyotaTier::A => "A",
            ToyotaTier::B => "B",
        }
    }
}

/// One Toyota / Lexus / Daihatsu model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToyotaModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: ToyotaTier,
}

/// Toyota / Lexus / Daihatsu model families for the Turkey-market priority
/// list (PLAN §10.3).
///
/// Brands use the canonical ids `toyota`, `lexus`, `daihatsu`; ids are unique
/// lowercase-kebab. Tier A covers the PLAN §10.3 target families (14
/// families: Toyota Yaris, Corolla E150–E210, C-HR, RAV4, Auris,
/// Camry, Hilux/Proace, Land Cruiser/Prado; Lexus UX, NX, RX, ES, IS, LS).
/// Tier B covers the optional EV / niche / regional families (Toyota bZ4X,
/// bZ3, Prius PHEV, Yaris Cross, Corolla Cross, Crown, Mirai, GR Yaris;
/// Lexus RZ, LBX, LX600; Daihatsu Hijet, Terios, Move). Platform strings are
/// descriptive only. Entries are grouped by brand in first-appearance order
/// (used by [`toyota_report_json`]).
pub static TOYOTA_MODELS: &[ToyotaModel] = &[
    // Toyota — Tier A
    ToyotaModel {
        id: "toyota-yaris",
        brand: "toyota",
        model: "Yaris",
        years: "2005–2025",
        platform: "XP90 / XP130 / XP210 (TNGA-B)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-corolla",
        brand: "toyota",
        model: "Corolla E150–E210",
        years: "2007–2025",
        platform: "E150 / E160 / E170 / E180 / E210 (TNGA-C)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-c-hr",
        brand: "toyota",
        model: "C-HR",
        years: "2016–2025",
        platform: "NGX10 / NGX50 / AX20 (TNGA-C)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-rav4",
        brand: "toyota",
        model: "RAV4",
        years: "2006–2025",
        platform: "XA30 / XA40 / XA50 (TNGA-K)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-auris",
        brand: "toyota",
        model: "Auris",
        years: "2007–2018",
        platform: "E150 / E170 / E180",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-camry",
        brand: "toyota",
        model: "Camry",
        years: "2006–2025",
        platform: "XV40 / XV50 / XV70 / XV80 (TNGA-K)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-hilux-proace",
        brand: "toyota",
        model: "Hilux / Proace",
        years: "2005–2025",
        platform: "AN10 / AN120 / AN130 (Hilux) / EMP2 (Proace)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "toyota-land-cruiser-prado",
        brand: "toyota",
        model: "Land Cruiser / Prado",
        years: "2005–2025",
        platform: "J120 / J150 / J200 / J250 (TNGA-F)",
        tier: ToyotaTier::A,
    },
    // Toyota — Tier B
    ToyotaModel {
        id: "toyota-bz4x",
        brand: "toyota",
        model: "bZ4X",
        years: "2022–2025",
        platform: "e-TNGA (bZ4X)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-bz3",
        brand: "toyota",
        model: "bZ3",
        years: "2023–2025",
        platform: "e-TNGA (bZ3 sedan)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-prius-phev",
        brand: "toyota",
        model: "Prius PHEV / Prius Prime",
        years: "2012–2025",
        platform: "XW30 / XW50 / XW60 (Prius PHEV)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-yaris-cross",
        brand: "toyota",
        model: "Yaris Cross",
        years: "2020–2025",
        platform: "XP210 / TNGA-B (Yaris Cross)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-corolla-cross",
        brand: "toyota",
        model: "Corolla Cross",
        years: "2020–2025",
        platform: "XG10 / TNGA-C (Corolla Cross)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-crown",
        brand: "toyota",
        model: "Crown",
        years: "2018–2025",
        platform: "TNGA-N / TNGA-K (Crown series)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-mirai",
        brand: "toyota",
        model: "Mirai",
        years: "2014–2025",
        platform: "JPD10 / JPD20 (Mirai FCEV)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "toyota-gr-yaris",
        brand: "toyota",
        model: "GR Yaris",
        years: "2020–2025",
        platform: "XP210 (GR-Four)",
        tier: ToyotaTier::B,
    },
    // Lexus — Tier A
    ToyotaModel {
        id: "lexus-ux",
        brand: "lexus",
        model: "UX",
        years: "2018–2025",
        platform: "GA-C (TNGA-C)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "lexus-nx",
        brand: "lexus",
        model: "NX",
        years: "2014–2025",
        platform: "AZ10 / AZ20 (TNGA-K)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "lexus-rx",
        brand: "lexus",
        model: "RX",
        years: "2015–2025",
        platform: "TNGA-K (RX)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "lexus-es",
        brand: "lexus",
        model: "ES",
        years: "2018–2025",
        platform: "GA-K (ES)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "lexus-is",
        brand: "lexus",
        model: "IS",
        years: "2013–2025",
        platform: "N / GA-L (IS)",
        tier: ToyotaTier::A,
    },
    ToyotaModel {
        id: "lexus-ls",
        brand: "lexus",
        model: "LS",
        years: "2017–2025",
        platform: "GA-L (LS)",
        tier: ToyotaTier::A,
    },
    // Lexus — Tier B
    ToyotaModel {
        id: "lexus-rz",
        brand: "lexus",
        model: "RZ",
        years: "2023–2025",
        platform: "e-TNGA (RZ)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "lexus-lbx",
        brand: "lexus",
        model: "LBX",
        years: "2023–2025",
        platform: "TNGA-B (LBX)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "lexus-lx600",
        brand: "lexus",
        model: "LX 600 / LX 700h",
        years: "2021–2025",
        platform: "GA-F / TNGA-F (LX)",
        tier: ToyotaTier::B,
    },
    // Daihatsu — Tier B
    ToyotaModel {
        id: "daihatsu-hijet",
        brand: "daihatsu",
        model: "Hijet",
        years: "2005–2025",
        platform: "S320 / S321 / S500 / S510 (DNGA)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "daihatsu-terios",
        brand: "daihatsu",
        model: "Terios",
        years: "2006–2025",
        platform: "J200 / J300 / D670 (DNGA)",
        tier: ToyotaTier::B,
    },
    ToyotaModel {
        id: "daihatsu-move",
        brand: "daihatsu",
        model: "Move",
        years: "2005–2025",
        platform: "L150 / L175 / L185 / LA150 (DNGA)",
        tier: ToyotaTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static ToyotaModel> {
    TOYOTA_MODELS
        .iter()
        .filter(|model| model.tier == ToyotaTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static ToyotaModel> {
    TOYOTA_MODELS
        .iter()
        .filter(|model| model.tier == ToyotaTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static ToyotaModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    TOYOTA_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static ToyotaModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    TOYOTA_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local Toyota/Lexus/Daihatsu source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct ToyotaSources {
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

impl ToyotaSources {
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

/// Recursively scan `dir` and aggregate Toyota/Lexus/Daihatsu source counts.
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
pub fn scan_toyota_dir(dir: &str) -> Result<ToyotaSources> {
    let root = Path::new(dir);
    let mut out = ToyotaSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut ToyotaSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut ToyotaSources) {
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

/// Deterministic JSON report for the Toyota/Lexus/Daihatsu catalog (and
/// optionally scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `toyota`,
/// `lexus`, `daihatsu`), `models` (`[{id, brand, model, years, platform,
/// tier}]`, catalog order) and `sources` when `sources` is `Some` (see
/// [`ToyotaSources::to_json`]).
pub fn toyota_report_json(sources: Option<&ToyotaSources>) -> Json {
    let total = TOYOTA_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in TOYOTA_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = TOYOTA_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = TOYOTA_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == ToyotaTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = TOYOTA_MODELS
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

/// Look up a Toyota / Lexus / Daihatsu DTC through the `toyota`, `lexus` and
/// `daihatsu` brand chains (`automotive9::brand_manufacturers` →
/// `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `brand_manufacturers` has no mapping for any of
/// the three brand ids and `data/automotive9/` has no Toyota/Lexus/Daihatsu
/// dictionary, so the result is always empty; the iteration is already wired
/// for a future mapping or dictionary file.
pub fn toyota_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["toyota", "lexus", "daihatsu"] {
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
                "openlaunch-oem-toyota-{tag}-{}-{nanos}",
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
            TOYOTA_MODELS.len() >= 20,
            "expected at least 20 model families (10+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 10, "expected at least 10 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            TOYOTA_MODELS
                .iter()
                .filter(|m| m.tier == ToyotaTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            TOYOTA_MODELS
                .iter()
                .filter(|m| m.tier == ToyotaTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), TOYOTA_MODELS.len());

        let allowed_brands = ["toyota", "lexus", "daihatsu"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in TOYOTA_MODELS {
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
                (2005..=2025).contains(&start_year),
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
        assert!(brands.contains("toyota") && brands.contains("lexus") && brands.contains("daihatsu"));
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("scion").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "toyota-yaris",
            "toyota-corolla",
            "toyota-c-hr",
            "toyota-rav4",
            "toyota-auris",
            "toyota-camry",
            "toyota-hilux-proace",
            "toyota-land-cruiser-prado",
            "lexus-ux",
            "lexus-nx",
            "lexus-rx",
            "lexus-es",
            "lexus-is",
            "lexus-ls",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, ToyotaTier::A, "{id} should be Tier A");
        }
        for id in [
            "toyota-bz4x",
            "toyota-bz3",
            "toyota-prius-phev",
            "toyota-yaris-cross",
            "toyota-corolla-cross",
            "toyota-crown",
            "toyota-mirai",
            "toyota-gr-yaris",
            "lexus-rz",
            "lexus-lbx",
            "lexus-lx600",
            "daihatsu-hijet",
            "daihatsu-terios",
            "daihatsu-move",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, ToyotaTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the core families.
        assert_eq!(model_by_id("toyota-yaris").unwrap().years, "2005–2025");
        assert_eq!(model_by_id("toyota-corolla").unwrap().years, "2007–2025");
        assert_eq!(model_by_id("toyota-c-hr").unwrap().years, "2016–2025");
        assert_eq!(model_by_id("toyota-rav4").unwrap().years, "2006–2025");
        assert_eq!(model_by_id("toyota-auris").unwrap().years, "2007–2018");
        assert_eq!(model_by_id("toyota-camry").unwrap().years, "2006–2025");
        assert_eq!(
            model_by_id("toyota-hilux-proace").unwrap().years,
            "2005–2025"
        );
        assert_eq!(
            model_by_id("toyota-land-cruiser-prado").unwrap().years,
            "2005–2025"
        );
        assert_eq!(model_by_id("lexus-nx").unwrap().years, "2014–2025");
        assert_eq!(ToyotaTier::A.as_str(), "A");
        assert_eq!(ToyotaTier::B.as_str(), "B");
    }

    #[test]
    fn scan_toyota_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/ecus/toyota.csv", b"family,kind,request\n");
        tree.write("caruspex/opendbc/opendbc-toyota.csv", b"#@ id: opendbc-toyota\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Toyota-RAV4/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Toyota-RAV4/generations.yaml", b"generations: []\n");
        tree.write("obdb/Toyota-RAV4/README.md", b"notes");
        tree.write("obdb/Toyota-RAV4/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Toyota-Yaris/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/toyota.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/lexus.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("pids/prius.csv", b"Name,ShortName,ModeAndPID\n");
        tree.write("refs/etnga-obd/README.md", b"# notes");

        let root = tree.str_path();
        let sources = scan_toyota_dir(&root).unwrap();
        assert_eq!(
            sources,
            ToyotaSources {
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
        let empty_sources = scan_toyota_dir(&empty.str_path()).unwrap();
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
        match scan_toyota_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_toyota_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn toyota_report_json_is_deterministic_and_carries_sources() {
        let report = toyota_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(TOYOTA_MODELS.len() as u32)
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
        assert_eq!(brand_names, vec!["toyota", "lexus", "daihatsu"]);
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
                    .filter(|m| m.tier == ToyotaTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == ToyotaTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, TOYOTA_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 10);
        assert!(sum_models >= 20);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), TOYOTA_MODELS.len());
        for (entry, model) in models.iter().zip(TOYOTA_MODELS) {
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
        assert_eq!(text, json::stringify(&toyota_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", TOYOTA_MODELS.len())));
        assert!(text.contains("\"brand\":\"toyota\""));
        assert!(text.contains("\"brand\":\"lexus\""));
        assert!(text.contains("\"brand\":\"daihatsu\""));
        assert!(text.contains("\"id\":\"toyota-corolla\""));
        assert!(text.contains("\"id\":\"toyota-bz4x\""));
        assert!(text.contains("\"id\":\"lexus-rx\""));
        assert!(text.contains("\"id\":\"lexus-lbx\""));
        assert!(text.contains("\"id\":\"daihatsu-hijet\""));

        let sources = ToyotaSources {
            root: "data/toyota".to_string(),
            dbc_files: 13,
            dbc_messages: 300,
            dbc_signals: 2000,
            caruspex_files: 10,
            obdb_repos: 92,
            obdb_commands: 5000,
            obdb_signals: 30000,
            dtc_files: 5,
            other_files: 334,
        };
        let with_sources = toyota_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&toyota_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(TOYOTA_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/toyota\",\"dbc_files\":13,\"dbc_messages\":300,\"dbc_signals\":2000,\"caruspex_files\":10,\"obdb_repos\":92,\"obdb_commands\":5000,\"obdb_signals\":30000,\"dtc_files\":5,\"other_files\":334}"
        ));
    }

    #[test]
    fn toyota_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries for the three brands plus an already-mapped
        // manufacturer (Ford) that must never leak into the result.
        let mut db = Auto9Db::parse_json("Toyota", r#"{"P0300":"Toyota misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("Lexus", r#"{"P0300":"Lexus misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Daihatsu", r#"{"P0300":"Daihatsu misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap());

        // Current Automotive-9 mapping: `brand_manufacturers` has no entry
        // for toyota/lexus/daihatsu yet (gap tracked in docs/gaps_toyota.md),
        // so the lookup must return empty even though fixture dictionaries
        // exist. Once a mapping is added this branch flips to the expected
        // mapped result without changing the function.
        let mapped: Vec<&str> = ["toyota", "lexus", "daihatsu"]
            .into_iter()
            .filter(|brand| !crate::automotive9::brand_manufacturers(brand).is_empty())
            .collect();
        if mapped.is_empty() {
            assert!(toyota_dtc_lookup(&db, "P0300").is_empty());
            assert!(toyota_dtc_lookup(&db, " p0300 ").is_empty());
            assert!(toyota_dtc_lookup(&db, "P9999").is_empty());
        } else {
            let expected: Vec<(String, String)> = [
                ("Toyota", "Toyota misfire"),
                ("Lexus", "Lexus misfire"),
                ("Daihatsu", "Daihatsu misfire"),
            ]
            .iter()
            .filter(|(mfr, _)| {
                ["toyota", "lexus", "daihatsu"].iter().any(|brand| {
                    crate::automotive9::brand_manufacturers(brand)
                        .iter()
                        .any(|mapped_mfr| mapped_mfr.eq_ignore_ascii_case(mfr))
                })
            })
            .map(|(mfr, desc)| (mfr.to_string(), desc.to_string()))
            .collect();
            assert_eq!(toyota_dtc_lookup(&db, "P0300"), expected);
            assert_eq!(toyota_dtc_lookup(&db, " p0300 "), expected);
            assert!(toyota_dtc_lookup(&db, "P9999").is_empty());
        }

        // Ford-only dictionary (mapped brand) is never returned for the
        // Toyota/Lexus/Daihatsu chain.
        let ford_only = Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap();
        assert!(toyota_dtc_lookup(&ford_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Toyota", "{}").unwrap();
        assert!(toyota_dtc_lookup(&empty, "P0300").is_empty());

        // Document the actual mapping state the test observed.
        for brand in ["toyota", "lexus", "daihatsu"] {
            assert_eq!(
                crate::automotive9::brand_manufacturers(brand),
                Vec::<&str>::new(),
                "Automotive-9 has no {brand} manufacturer mapping yet"
            );
        }
    }

    #[test]
    fn real_data_toyota_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(toyota_dir) = ["data/toyota", "../../data/toyota"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_toyota_dir(toyota_dir).expect("scan data/toyota");
        println!(
            "oem_toyota smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(toyota_dir)
            .expect("read data/toyota")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_toyota_dir(&path) {
                println!(
                    "oem_toyota source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        collect_files(Path::new(toyota_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(toyota_dir))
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
                            println!("oem_toyota dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_toyota dbc: {rel} PARSE_FAILED")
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
                                    "oem_toyota obdb: {rel} EMPTY commands=0 signals={signals}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_toyota obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_toyota parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local Toyota/Lexus/Daihatsu DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_toyota auto9: dir={} total={} manufacturers={} Toyota={:?} Lexus={:?} Daihatsu={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("Toyota"),
            auto9.manufacturer_codes("Lexus"),
            auto9.manufacturer_codes("Daihatsu")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        assert_eq!(auto9.manufacturer_codes("Toyota"), None);
        assert_eq!(auto9.manufacturer_codes("Lexus"), None);
        assert_eq!(auto9.manufacturer_codes("Daihatsu"), None);
        assert!(toyota_dtc_lookup(&auto9, "P0300").is_empty());
        assert!(toyota_dtc_lookup(&auto9, "P99999").is_empty());
    }
}
