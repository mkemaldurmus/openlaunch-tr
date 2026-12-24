//! Honda / Acura OEM depth module (WP4 brand #11).
//!
//! Descriptive model-family catalog for Honda and Acura (PLAN §10.3 priority
//! #11) plus a deterministic scanner for the local-only Honda/Acura source
//! corpus under `data/honda/` (opendbc `.dbc` databases, Caruspex CSV exports,
//! OBDb signalsets, DTC dictionaries and reference notes). The catalog is
//! metadata only: it contains no CAN IDs, DIDs, DTCs or routines. No data is
//! embedded; everything is read at runtime from the local directory passed to
//! [`scan_honda_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionary through
//! [`honda_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the canonical
//! brand ids `honda` and `acura` via `automotive9::brand_manufacturers`. Both
//! brand ids map to the Automotive-9 manufacturer `Honda` (367 raw keys in
//! `data/automotive9/Honda.json`, 2 malformed keys skipped → 365 normalized
//! codes), so the lookup returns the Honda
//! description for both brands (deduplicated to a single pair) and an empty
//! list for unknown codes or codes present only for other manufacturers.
//!
//! The existing `honda` seed-key algorithm in `seedkey.rs` (`HondaAlgo1`,
//! 2-byte seed, 6-byte xor/mul/mod parameters) is independent of this module;
//! no per-ECU Honda parameter table is embedded here. `data/ddt4all/` has no
//! Honda/Acura ECU JSON. See `docs/gaps_honda.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HondaTier {
    A,
    B,
}

impl HondaTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            HondaTier::A => "A",
            HondaTier::B => "B",
        }
    }
}

/// One Honda / Acura model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HondaModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: HondaTier,
}

/// Honda / Acura model families for the Turkey-market priority list
/// (PLAN §10.3).
///
/// Brands use the canonical ids `honda` and `acura`; ids are unique
/// lowercase-kebab. Tier A covers the PLAN §10.3 target families plus the
/// broader Honda/Acura mainstream range (12 families: Honda Civic FD/FB/FC/FE,
/// City, Jazz/Fit, HR-V, CR-V, Accord, Insight, ZR-V; Acura Integra, TLX, MDX,
/// RDX). Tier B covers the optional niche / regional / new EV families
/// (Honda Civic Type R, e, e:Ny1/e:NP1, Prologue, CR-Z, S660, BR-V,
/// Brio/Amaze, Pilot, Odyssey, Ridgeline, Clarity; Acura ZDX, NSX). Platform
/// strings are descriptive only. Entries are grouped by brand in
/// first-appearance order (used by [`honda_report_json`]).
pub static HONDA_MODELS: &[HondaModel] = &[
    // Honda — Tier A
    HondaModel {
        id: "honda-civic",
        brand: "honda",
        model: "Civic FD/FB/FC/FE",
        years: "2006–2025",
        platform: "FD / FB / FC / FE",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-city",
        brand: "honda",
        model: "City",
        years: "2009–2025",
        platform: "GM2 / GM6 / GN2 / GR9 (City)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-jazz-fit",
        brand: "honda",
        model: "Jazz / Fit",
        years: "2008–2025",
        platform: "GE / GK / GR (Fit/Jazz)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-hr-v",
        brand: "honda",
        model: "HR-V",
        years: "2015–2025",
        platform: "RU / RV (HR-V)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-cr-v",
        brand: "honda",
        model: "CR-V",
        years: "2007–2025",
        platform: "RE / RM / RW / RT (CR-V)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-accord",
        brand: "honda",
        model: "Accord",
        years: "2008–2022",
        platform: "CU / CR / CV (Accord)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-insight",
        brand: "honda",
        model: "Insight",
        years: "2009–2022",
        platform: "ZE2 / ZE4 (Insight hybrid)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "honda-zr-v",
        brand: "honda",
        model: "ZR-V",
        years: "2022–2025",
        platform: "RZ (ZR-V; Civic-based SUV)",
        tier: HondaTier::A,
    },
    // Honda — Tier B
    HondaModel {
        id: "honda-civic-type-r",
        brand: "honda",
        model: "Civic Type R",
        years: "2015–2025",
        platform: "FK2 / FK8 / FL5 (Civic Type R)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-e",
        brand: "honda",
        model: "e",
        years: "2020–2023",
        platform: "e:Platform (Honda e BEV)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-e-ny1",
        brand: "honda",
        model: "e:Ny1 / e:NP1",
        years: "2023–2025",
        platform: "e:N Architecture F (e:Ny1 / e:NP1)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-prologue",
        brand: "honda",
        model: "Prologue",
        years: "2024–2025",
        platform: "Ultium (Prologue BEV; GM Ultium-based)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-cr-z",
        brand: "honda",
        model: "CR-Z",
        years: "2010–2016",
        platform: "ZF1 / ZF2 (CR-Z hybrid)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-s660",
        brand: "honda",
        model: "S660",
        years: "2015–2022",
        platform: "JW5 (S660 kei roadster)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-br-v",
        brand: "honda",
        model: "BR-V",
        years: "2016–2025",
        platform: "Brio-derived SUV platform (BR-V)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-brio-amaze",
        brand: "honda",
        model: "Brio / Amaze",
        years: "2011–2025",
        platform: "Brio platform (Brio / Amaze)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-pilot",
        brand: "honda",
        model: "Pilot",
        years: "2008–2025",
        platform: "Honda large SUV platform (Pilot)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-odyssey",
        brand: "honda",
        model: "Odyssey",
        years: "2008–2025",
        platform: "RB / RC / RL (Odyssey)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-ridgeline",
        brand: "honda",
        model: "Ridgeline",
        years: "2008–2025",
        platform: "Pilot-derived pickup platform (Ridgeline)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "honda-clarity",
        brand: "honda",
        model: "Clarity",
        years: "2017–2021",
        platform: "Clarity FCV / PHEV / EV platform",
        tier: HondaTier::B,
    },
    // Acura — Tier A
    HondaModel {
        id: "acura-integra",
        brand: "acura",
        model: "Integra",
        years: "2022–2025",
        platform: "DE4 / DE5 (Integra)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "acura-tlx",
        brand: "acura",
        model: "TLX",
        years: "2014–2025",
        platform: "UB (TLX)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "acura-mdx",
        brand: "acura",
        model: "MDX",
        years: "2007–2025",
        platform: "YD2 / YD3 / YE1 (MDX)",
        tier: HondaTier::A,
    },
    HondaModel {
        id: "acura-rdx",
        brand: "acura",
        model: "RDX",
        years: "2006–2025",
        platform: "TB / TC (RDX)",
        tier: HondaTier::A,
    },
    // Acura — Tier B
    HondaModel {
        id: "acura-zdx",
        brand: "acura",
        model: "ZDX",
        years: "2023–2025",
        platform: "Ultium (ZDX BEV; GM Ultium-based)",
        tier: HondaTier::B,
    },
    HondaModel {
        id: "acura-nsx",
        brand: "acura",
        model: "NSX",
        years: "2016–2022",
        platform: "NC1 (NSX hybrid)",
        tier: HondaTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static HondaModel> {
    HONDA_MODELS
        .iter()
        .filter(|model| model.tier == HondaTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static HondaModel> {
    HONDA_MODELS
        .iter()
        .filter(|model| model.tier == HondaTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static HondaModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    HONDA_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static HondaModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    HONDA_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local Honda/Acura source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct HondaSources {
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

impl HondaSources {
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

/// Recursively scan `dir` and aggregate Honda/Acura source counts.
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
pub fn scan_honda_dir(dir: &str) -> Result<HondaSources> {
    let root = Path::new(dir);
    let mut out = HondaSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut HondaSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut HondaSources) {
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

/// Deterministic JSON report for the Honda/Acura catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `honda`,
/// `acura`), `models` (`[{id, brand, model, years, platform, tier}]`, catalog
/// order) and `sources` when `sources` is `Some` (see [`HondaSources::to_json`]).
pub fn honda_report_json(sources: Option<&HondaSources>) -> Json {
    let total = HONDA_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in HONDA_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = HONDA_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = HONDA_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == HondaTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = HONDA_MODELS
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

/// Look up a Honda / Acura DTC through the `honda` and `acura` brand chains
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Both canonical brand ids currently map to the
/// Automotive-9 manufacturer `Honda`, so a known Honda code yields exactly
/// `[("Honda", <description>)]`; the dedupe keeps it a single pair even though
/// both brand chains resolve to the same dictionary.
pub fn honda_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["honda", "acura"] {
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
                "openlaunch-oem-honda-{tag}-{}-{nanos}",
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
            HONDA_MODELS.len() >= 22,
            "expected at least 22 model families (10+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 10, "expected at least 10 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            HONDA_MODELS
                .iter()
                .filter(|m| m.tier == HondaTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            HONDA_MODELS
                .iter()
                .filter(|m| m.tier == HondaTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), HONDA_MODELS.len());

        let allowed_brands = ["honda", "acura"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in HONDA_MODELS {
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
                (2006..=2025).contains(&start_year),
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
        assert_eq!(brands.len(), 2);
        assert!(brands.contains("honda") && brands.contains("acura"));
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
            "honda-civic",
            "honda-city",
            "honda-jazz-fit",
            "honda-hr-v",
            "honda-cr-v",
            "honda-accord",
            "honda-insight",
            "honda-zr-v",
            "acura-integra",
            "acura-tlx",
            "acura-mdx",
            "acura-rdx",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, HondaTier::A, "{id} should be Tier A");
        }
        for id in [
            "honda-civic-type-r",
            "honda-e",
            "honda-e-ny1",
            "honda-prologue",
            "honda-cr-z",
            "honda-s660",
            "honda-br-v",
            "honda-brio-amaze",
            "honda-pilot",
            "honda-odyssey",
            "honda-ridgeline",
            "honda-clarity",
            "acura-zdx",
            "acura-nsx",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, HondaTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the core families.
        assert_eq!(model_by_id("honda-civic").unwrap().years, "2006–2025");
        assert_eq!(model_by_id("honda-city").unwrap().years, "2009–2025");
        assert_eq!(model_by_id("honda-jazz-fit").unwrap().years, "2008–2025");
        assert_eq!(model_by_id("honda-hr-v").unwrap().years, "2015–2025");
        assert_eq!(model_by_id("honda-cr-v").unwrap().years, "2007–2025");
        assert_eq!(model_by_id("honda-accord").unwrap().years, "2008–2022");
        assert_eq!(model_by_id("acura-integra").unwrap().years, "2022–2025");
        assert_eq!(model_by_id("acura-tlx").unwrap().years, "2014–2025");
        assert_eq!(model_by_id("acura-mdx").unwrap().years, "2007–2025");
        assert_eq!(model_by_id("acura-rdx").unwrap().years, "2006–2025");
        assert_eq!(HondaTier::A.as_str(), "A");
        assert_eq!(HondaTier::B.as_str(), "B");
    }

    #[test]
    fn scan_honda_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/data/ecus/honda.csv", b"family,kind,request\n");
        tree.write("caruspex/data/pids/honda-eny1.csv", b"#@ id: honda-eny1\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Honda-Civic/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Honda-Civic/generations.yaml", b"generations: []\n");
        tree.write("obdb/Honda-Civic/README.md", b"notes");
        tree.write("obdb/Honda-Civic/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Acura-MDX/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/honda.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/acura.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("pids/honda.csv", b"Name,ShortName,ModeAndPID\n");
        tree.write("refs/honda-obd/README.md", b"# notes");

        let root = tree.str_path();
        let sources = scan_honda_dir(&root).unwrap();
        assert_eq!(
            sources,
            HondaSources {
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
        let empty_sources = scan_honda_dir(&empty.str_path()).unwrap();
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
        match scan_honda_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_honda_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn honda_report_json_is_deterministic_and_carries_sources() {
        let report = honda_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(HONDA_MODELS.len() as u32)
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
        assert_eq!(brands.len(), 2);
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(brand_names, vec!["honda", "acura"]);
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
                    .filter(|m| m.tier == HondaTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == HondaTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, HONDA_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 10);
        assert!(sum_models >= 22);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), HONDA_MODELS.len());
        for (entry, model) in models.iter().zip(HONDA_MODELS) {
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
        assert_eq!(text, json::stringify(&honda_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", HONDA_MODELS.len())));
        assert!(text.contains("\"brand\":\"honda\""));
        assert!(text.contains("\"brand\":\"acura\""));
        assert!(text.contains("\"id\":\"honda-civic\""));
        assert!(text.contains("\"id\":\"honda-cr-v\""));
        assert!(text.contains("\"id\":\"honda-e-ny1\""));
        assert!(text.contains("\"id\":\"acura-integra\""));
        assert!(text.contains("\"id\":\"acura-zdx\""));

        let sources = HondaSources {
            root: "data/honda".to_string(),
            dbc_files: 32,
            dbc_messages: 300,
            dbc_signals: 2000,
            caruspex_files: 8,
            obdb_repos: 40,
            obdb_commands: 5000,
            obdb_signals: 30000,
            dtc_files: 5,
            other_files: 130,
        };
        let with_sources = honda_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&honda_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(HONDA_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/honda\",\"dbc_files\":32,\"dbc_messages\":300,\"dbc_signals\":2000,\"caruspex_files\":8,\"obdb_repos\":40,\"obdb_commands\":5000,\"obdb_signals\":30000,\"dtc_files\":5,\"other_files\":130}"
        ));
    }

    #[test]
    fn honda_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Both canonical brand ids map to the same Automotive-9 manufacturer
        // `Honda`; `Acura` is not a separate Automotive-9 manufacturer.
        assert_eq!(
            crate::automotive9::brand_manufacturers("honda"),
            vec!["Honda"]
        );
        assert_eq!(
            crate::automotive9::brand_manufacturers("acura"),
            vec!["Honda"]
        );

        // Fixture dictionaries: Honda (mapped), a separate Acura dictionary
        // (not mapped, must never leak) and Ford (mapped, must never leak).
        let mut db = Auto9Db::parse_json("Honda", r#"{"P0300":"Honda misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("Acura", r#"{"P0300":"Acura misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap());

        // Both `honda` and `acura` resolve to the Honda dictionary; the
        // result is deduplicated to a single pair and Acura/Ford never leak.
        let expected = vec![("Honda".to_string(), "Honda misfire".to_string())];
        assert_eq!(honda_dtc_lookup(&db, "P0300"), expected);
        assert_eq!(honda_dtc_lookup(&db, " p0300 "), expected);
        assert_eq!(honda_dtc_lookup(&db, "\"p0300\""), expected);
        // Unknown code returns empty.
        assert!(honda_dtc_lookup(&db, "P9999").is_empty());

        // Acura-only dictionary (not mapped) is never returned.
        let acura_only =
            Auto9Db::parse_json("Acura", r#"{"P0300":"Acura misfire"}"#).unwrap();
        assert!(honda_dtc_lookup(&acura_only, "P0300").is_empty());

        // Ford-only dictionary (mapped brand) is never returned for the
        // Honda/Acura chain.
        let ford_only = Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap();
        assert!(honda_dtc_lookup(&ford_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Honda", "{}").unwrap();
        assert!(honda_dtc_lookup(&empty, "P0300").is_empty());
    }

    #[test]
    fn real_data_honda_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(honda_dir) = ["data/honda", "../../data/honda"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_honda_dir(honda_dir).expect("scan data/honda");
        println!(
            "oem_honda smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(honda_dir)
            .expect("read data/honda")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_honda_dir(&path) {
                println!(
                    "oem_honda source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        collect_files(Path::new(honda_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(honda_dir))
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
                            println!("oem_honda dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_honda dbc: {rel} PARSE_FAILED")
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
                                    "oem_honda obdb: {rel} EMPTY commands=0 signals={signals}"
                                );
                            }
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_honda obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_honda parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local Honda/Acura DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_honda auto9: dir={} total={} manufacturers={} Honda={:?} Acura={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("Honda"),
            auto9.manufacturer_codes("Acura")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        // 367 raw keys in Honda.json; 2 malformed keys ("Press", "Valve") are
        // skipped by Auto9Db::parse_json, leaving 365 normalized codes.
        assert_eq!(auto9.manufacturer_codes("Honda"), Some(365));
        assert_eq!(auto9.manufacturer_codes("Acura"), None);

        // Real Honda-specific code from data/automotive9/Honda.json:
        // P1253 -> "VTEC System Circuit Fault".
        let vtec = honda_dtc_lookup(&auto9, "P1253");
        println!("oem_honda dtc: P1253 -> {vtec:?}");
        assert_eq!(
            vtec,
            vec![(
                "Honda".to_string(),
                "VTEC System Circuit Fault".to_string()
            )]
        );
        // Lowercase/trimmed input resolves the same single Honda pair.
        assert_eq!(honda_dtc_lookup(&auto9, " p1253 "), vtec);
        // Generic Honda code present in the dictionary.
        let misfire = honda_dtc_lookup(&auto9, "P0300");
        println!("oem_honda dtc: P0300 -> {misfire:?}");
        assert_eq!(
            misfire,
            vec![("Honda".to_string(), "Random Misfire".to_string())]
        );
        // Unknown code returns empty.
        assert!(honda_dtc_lookup(&auto9, "P99999").is_empty());
    }
}
