//! Ford / Mazda OEM depth module (WP4 brand #4).
//!
//! Descriptive model-family catalog for Ford and Mazda (PLAN §10.3 priority
//! #4) plus a deterministic scanner for the local-only Ford/Mazda source
//! corpus under `data/ford/` (opendbc `.dbc` databases, Caruspex CSV/JSON
//! exports, OBDb signalsets, DTC JSON dictionaries and provenance files).
//! The catalog is metadata only: it contains no CAN IDs, DIDs, DTCs or
//! routines. No data is embedded; everything is read at runtime from the
//! local directory passed to [`scan_ford_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionary through
//! [`ford_dtc_lookup`] (`Auto9Db::lookup_named`), using the manufacturers
//! mapped for the `ford` and `mazda` brand ids in
//! `automotive9::brand_manufacturers`. Today only `ford -> Ford` has a
//! mapping and `data/automotive9/` has no `Mazda.json`; the lookup already
//! iterates both brand ids (deduplicated, order-preserving) so a future
//! Mazda mapping/file is picked up without touching this module.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / truck / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FordTier {
    A,
    B,
}

impl FordTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            FordTier::A => "A",
            FordTier::B => "B",
        }
    }
}

/// One Ford or Mazda model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FordModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: FordTier,
}

/// Ford / Mazda model families for the Turkey-market priority list.
///
/// Brands use the canonical ids `ford` and `mazda`; ids are unique
/// lowercase-kebab. Tier A covers the PLAN §10.3 target families (Ford
/// Fiesta/Focus/Mondeo/Kuga/Puma/Transit/Tourneo/Courier/Connect/Ranger and
/// Mazda 3/6/CX-5/CX-30), Tier B covers the optional F-150/Mustang/MX-5 and
/// niche/new EV families (Mustang Mach-E, Explorer EV, F-150 Lightning,
/// Mazda MX-30/CX-60/CX-80/CX-90). Entries are grouped by brand in
/// first-appearance order (used by [`ford_report_json`]).
pub static FORD_MODELS: &[FordModel] = &[
    // Ford — Tier A
    FordModel {
        id: "ford-fiesta",
        brand: "ford",
        model: "Fiesta",
        years: "2002–2023",
        platform: "B2/B3",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-focus",
        brand: "ford",
        model: "Focus Mk2–Mk4",
        years: "2004–2025",
        platform: "C1 / C2",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-mondeo",
        brand: "ford",
        model: "Mondeo Mk4–Mk5",
        years: "2007–2022",
        platform: "EUCD",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-kuga",
        brand: "ford",
        model: "Kuga",
        years: "2008–2025",
        platform: "C1 / C2",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-puma",
        brand: "ford",
        model: "Puma",
        years: "2019–2025",
        platform: "B2E",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-transit-tourneo",
        brand: "ford",
        model: "Transit / Tourneo",
        years: "2006–2025",
        platform: "V347 / V363",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-transit-courier-connect",
        brand: "ford",
        model: "Transit Courier / Connect",
        years: "2006–2025",
        platform: "B2E / C1",
        tier: FordTier::A,
    },
    FordModel {
        id: "ford-ranger",
        brand: "ford",
        model: "Ranger",
        years: "2006–2025",
        platform: "T6",
        tier: FordTier::A,
    },
    // Ford — Tier B
    FordModel {
        id: "ford-mustang",
        brand: "ford",
        model: "Mustang",
        years: "2005–2025",
        platform: "S197 / S550 / S650",
        tier: FordTier::B,
    },
    FordModel {
        id: "ford-f-150",
        brand: "ford",
        model: "F-150",
        years: "2006–2025",
        platform: "P221 / P552 / P702",
        tier: FordTier::B,
    },
    FordModel {
        id: "ford-mustang-mach-e",
        brand: "ford",
        model: "Mustang Mach-E",
        years: "2020–2025+",
        platform: "GE1",
        tier: FordTier::B,
    },
    FordModel {
        id: "ford-explorer-ev",
        brand: "ford",
        model: "Explorer EV",
        years: "2024–2025+",
        platform: "MEB",
        tier: FordTier::B,
    },
    FordModel {
        id: "ford-f-150-lightning",
        brand: "ford",
        model: "F-150 Lightning",
        years: "2022–2025+",
        platform: "P702 Electric",
        tier: FordTier::B,
    },
    // Mazda — Tier A
    FordModel {
        id: "mazda-3",
        brand: "mazda",
        model: "Mazda 3",
        years: "2003–2025",
        platform: "BK/BL / BM/BP (SkyActiv)",
        tier: FordTier::A,
    },
    FordModel {
        id: "mazda-6",
        brand: "mazda",
        model: "Mazda 6",
        years: "2002–2025",
        platform: "GG/GH / GJ/GL (SkyActiv)",
        tier: FordTier::A,
    },
    FordModel {
        id: "mazda-cx-5",
        brand: "mazda",
        model: "CX-5",
        years: "2012–2025",
        platform: "KE/KF (SkyActiv)",
        tier: FordTier::A,
    },
    FordModel {
        id: "mazda-cx-30",
        brand: "mazda",
        model: "CX-30",
        years: "2019–2025",
        platform: "CX-30 (SkyActiv)",
        tier: FordTier::A,
    },
    // Mazda — Tier B
    FordModel {
        id: "mazda-mx-5",
        brand: "mazda",
        model: "MX-5",
        years: "2005–2025",
        platform: "NC / ND (SkyActiv)",
        tier: FordTier::B,
    },
    FordModel {
        id: "mazda-mx-30",
        brand: "mazda",
        model: "MX-30",
        years: "2020–2025",
        platform: "CX-30-based (SkyActiv / EV)",
        tier: FordTier::B,
    },
    FordModel {
        id: "mazda-cx-60",
        brand: "mazda",
        model: "CX-60",
        years: "2022–2025",
        platform: "SkyActiv Multi-Solution (Large)",
        tier: FordTier::B,
    },
    FordModel {
        id: "mazda-cx-80",
        brand: "mazda",
        model: "CX-80",
        years: "2024–2025",
        platform: "SkyActiv Multi-Solution (Large)",
        tier: FordTier::B,
    },
    FordModel {
        id: "mazda-cx-90",
        brand: "mazda",
        model: "CX-90",
        years: "2023–2025",
        platform: "SkyActiv Multi-Solution (Large)",
        tier: FordTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static FordModel> {
    FORD_MODELS
        .iter()
        .filter(|model| model.tier == FordTier::A)
        .collect()
}

/// Tier B (niche / truck / new EV) model families.
pub fn tier_b_models() -> Vec<&'static FordModel> {
    FORD_MODELS
        .iter()
        .filter(|model| model.tier == FordTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static FordModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    FORD_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static FordModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    FORD_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local Ford/Mazda source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct FordSources {
    pub root: String,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-DBC files located under a directory named `caruspex`.
    pub caruspex_files: usize,
    /// Successfully parsed OBDb `default.json` files under `obdb`.
    pub obdb_repos: usize,
    /// Total commands across successfully parsed OBDb signalsets.
    pub obdb_commands: usize,
    /// Total signals across successfully parsed OBDb signalsets.
    pub obdb_signals: usize,
    /// JSON files located under a directory named `dtc`.
    pub dtc_files: usize,
    /// All remaining files (licenses, READMEs, YAML/CSV/JSON notes, …).
    pub other_files: usize,
}

impl FordSources {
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

/// Recursively scan `dir` and aggregate Ford/Mazda source counts.
///
/// * `*.dbc` (case-insensitive) → [`crate::dbc::DbcDatabase::parse`]: file
///   count and message/signal totals for successfully parsed files;
///   malformed or unreadable files count as files but add no messages or
///   signals.
/// * Any other file under a directory component named `caruspex`
///   (case-insensitive) → `caruspex_files`.
/// * `default.json` under a directory component named `obdb` →
///   [`crate::obdb::ObdbFile::parse`]: each successfully parsed file counts
///   as one repo plus its commands and signals. A malformed/unreadable
///   `default.json` is skipped without failing the scan and counted under
///   `other_files`.
/// * `*.json` under a directory component named `dtc` → `dtc_files`
///   (counted as-is, not parsed).
/// * Remaining files → `other_files`.
///
/// A missing or non-directory `dir` returns [`Error::Io`]. Traversal order is
/// sorted so results are deterministic.
pub fn scan_ford_dir(dir: &str) -> Result<FordSources> {
    let root = Path::new(dir);
    let mut out = FordSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut FordSources) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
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

fn scan_file(path: &Path, out: &mut FordSources) {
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
    if extension.as_deref() == Some("json") && under_named_dir(path, "obdb") && is_default_json(path)
    {
        let Some(text) = read_text_lossy(path) else {
            out.other_files += 1;
            return;
        };
        match ObdbFile::parse(&text) {
            Ok(file) => {
                out.obdb_repos += 1;
                out.obdb_commands += file.commands.len();
                out.obdb_signals += file
                    .commands
                    .iter()
                    .map(|command| command.signals.len())
                    .sum::<usize>();
            }
            Err(_) => out.other_files += 1,
        }
        return;
    }
    if extension.as_deref() == Some("json") && under_named_dir(path, "dtc") {
        out.dtc_files += 1;
        return;
    }
    out.other_files += 1;
}

/// Deterministic JSON report for the Ford/Mazda catalog (and optionally
/// scan counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order: `ford`
/// then `mazda`), `models` (`[{id, brand, model, years, platform, tier}]`,
/// catalog order) and `sources` when `sources` is `Some` (see
/// [`FordSources::to_json`]).
pub fn ford_report_json(sources: Option<&FordSources>) -> Json {
    let total = FORD_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in FORD_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = FORD_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = FORD_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == FordTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = FORD_MODELS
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

/// Look up a Ford or Mazda DTC through the `ford` and `mazda` brand chains
/// (`automotive9::brand_manufacturers` → e.g. `Ford`; `mazda` is currently
/// unmapped and has no local Automotive-9 dictionary).
///
/// Returns `(manufacturer, description)` pairs in brand/`Auto9Db` order,
/// deduplicated; empty when the code is unknown or only present for other
/// manufacturers.
pub fn ford_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["ford", "mazda"] {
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
                "openlaunch-oem-ford-{tag}-{}-{nanos}",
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
    fn catalog_has_unique_tiers_and_both_brands() {
        assert!(
            FORD_MODELS.len() >= 18,
            "expected at least 18 model families (12 Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 12, "expected at least 12 Tier A families");
        assert!(!b.is_empty());
        assert_eq!(
            a.len(),
            FORD_MODELS.iter().filter(|m| m.tier == FordTier::A).count()
        );
        assert_eq!(
            b.len(),
            FORD_MODELS.iter().filter(|m| m.tier == FordTier::B).count()
        );
        assert_eq!(a.len() + b.len(), FORD_MODELS.len());

        let allowed_brands = ["ford", "mazda"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in FORD_MODELS {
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
        assert_eq!(brands.len(), 2);
        assert!(brands.contains("ford") && brands.contains("mazda"));
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("lincoln").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "ford-fiesta",
            "ford-focus",
            "ford-mondeo",
            "ford-kuga",
            "ford-puma",
            "ford-transit-tourneo",
            "ford-transit-courier-connect",
            "ford-ranger",
            "mazda-3",
            "mazda-6",
            "mazda-cx-5",
            "mazda-cx-30",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, FordTier::A, "{id} should be Tier A");
        }
        for id in [
            "ford-mustang",
            "ford-f-150",
            "ford-mustang-mach-e",
            "ford-explorer-ev",
            "ford-f-150-lightning",
            "mazda-mx-5",
            "mazda-mx-30",
            "mazda-cx-60",
            "mazda-cx-80",
            "mazda-cx-90",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, FordTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the core families.
        assert_eq!(model_by_id("ford-fiesta").unwrap().years, "2002–2023");
        assert_eq!(model_by_id("ford-focus").unwrap().years, "2004–2025");
        assert_eq!(model_by_id("ford-mondeo").unwrap().years, "2007–2022");
        assert_eq!(model_by_id("ford-kuga").unwrap().years, "2008–2025");
        assert_eq!(model_by_id("ford-puma").unwrap().years, "2019–2025");
        assert_eq!(model_by_id("mazda-3").unwrap().years, "2003–2025");
        assert_eq!(model_by_id("mazda-6").unwrap().years, "2002–2025");
        assert_eq!(model_by_id("mazda-cx-5").unwrap().years, "2012–2025");
        assert_eq!(model_by_id("mazda-cx-30").unwrap().years, "2019–2025");
        assert_eq!(FordTier::A.as_str(), "A");
        assert_eq!(FordTier::B.as_str(), "B");
    }

    #[test]
    fn scan_ford_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid (2 messages / 4 signals) + one malformed.
        tree.write("opendbc/opendbc/dbc/ford_fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/opendbc/dbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // OBDb: two valid repos (3 commands / 4 signals total) + one malformed.
        tree.write(
            "obdb/Ford-Fiesta/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Mazda-3/default.json", OBDB_SMALL.as_bytes());
        tree.write("obdb/Broken/default.json", b"{not json");
        tree.write("obdb/Ford-Fiesta/generations.yaml", b"generations: []\n");
        tree.write("obdb/Ford-Fiesta/README.md", b"readme");
        tree.write("obdb/Ford-Fiesta/LICENSE", b"CC-BY-SA-4.0");
        // Caruspex files at any depth under a `caruspex` directory, including
        // JSON translations that must not fall into the dtc/obdb counters.
        tree.write("caruspex/ecus/ford.csv", b"family,kind,request\n");
        tree.write(
            "caruspex/translations/tr/core_dtcford62.json",
            b"{\"a\":\"b\"}",
        );
        // DTC JSON under a `dtc` directory (+ a non-JSON note there).
        tree.write("dtc/ford.json", b"{\"P0301\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Misc files.
        tree.write("README.md", b"notes");
        tree.write("obd2core/ford_powerstroke_67.yaml", b"spec_version: 1.0\n");

        let root = tree.str_path();
        let sources = scan_ford_dir(&root).unwrap();
        assert_eq!(
            sources,
            FordSources {
                root: root.clone(),
                dbc_files: 2,
                dbc_messages: 2,
                dbc_signals: 4,
                caruspex_files: 2,
                obdb_repos: 2,
                obdb_commands: 3,
                obdb_signals: 4,
                dtc_files: 1,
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
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(
            json_value.get("dbc_messages").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(
            json_value.get("dbc_signals").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(
            json_value.get("caruspex_files").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(
            json_value.get("obdb_repos").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(
            json_value.get("obdb_commands").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            json_value.get("obdb_signals").and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(1));
        assert_eq!(
            json_value.get("other_files").and_then(Json::as_u32),
            Some(8)
        );

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_ford_dir(&empty.str_path()).unwrap();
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
        match scan_ford_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_ford_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn ford_report_json_is_deterministic_and_carries_sources() {
        let report = ford_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(FORD_MODELS.len() as u32)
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
        assert_eq!(
            brands[0].get("brand").and_then(Json::as_str),
            Some("ford")
        );
        assert_eq!(
            brands[1].get("brand").and_then(Json::as_str),
            Some("mazda")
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
                    .filter(|m| m.tier == FordTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == FordTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, FORD_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 12);
        assert!(sum_models >= 18);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), FORD_MODELS.len());
        for (entry, model) in models.iter().zip(FORD_MODELS) {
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
        assert_eq!(text, json::stringify(&ford_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", FORD_MODELS.len())));

        let sources = FordSources {
            root: "data/ford".to_string(),
            dbc_files: 11,
            dbc_messages: 100,
            dbc_signals: 300,
            caruspex_files: 9,
            obdb_repos: 22,
            obdb_commands: 40,
            obdb_signals: 900,
            dtc_files: 2,
            other_files: 72,
        };
        let with_sources = ford_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&ford_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(FORD_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/ford\",\"dbc_files\":11,\"dbc_messages\":100,\"dbc_signals\":300,\"caruspex_files\":9,\"obdb_repos\":22,\"obdb_commands\":40,\"obdb_signals\":900,\"dtc_files\":2,\"other_files\":72}"
        ));
    }

    #[test]
    fn ford_dtc_lookup_uses_ford_dictionary_and_ignores_other_brands() {
        let db = Auto9Db::parse_json(
            "Ford",
            r#"{"P0301":"Ford misfire","B10A2":"CRASH INPUT"}"#,
        )
        .unwrap();
        assert_eq!(
            ford_dtc_lookup(&db, "P0301"),
            vec![("Ford".to_string(), "Ford misfire".to_string())]
        );
        assert_eq!(
            ford_dtc_lookup(&db, " p0301 "),
            vec![("Ford".to_string(), "Ford misfire".to_string())]
        );
        assert_eq!(
            ford_dtc_lookup(&db, "B10A2"),
            vec![("Ford".to_string(), "CRASH INPUT".to_string())]
        );
        assert!(ford_dtc_lookup(&db, "P9999").is_empty());
        // Entries owned by another manufacturer are not returned.
        let other = Auto9Db::parse_json("BMW", r#"{"P0301":"BMW misfire"}"#).unwrap();
        assert!(ford_dtc_lookup(&other, "P0301").is_empty());
        let empty = Auto9Db::parse_json("Ford", "{}").unwrap();
        assert!(ford_dtc_lookup(&empty, "P0301").is_empty());
        // Mazda is currently unmapped in Automotive-9 (no Mazda.json).
        assert!(crate::automotive9::brand_manufacturers("mazda").is_empty());
        assert!(ford_dtc_lookup(&db, "P1309").is_empty());
    }

    #[test]
    fn real_data_ford_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(ford_dir) = ["data/ford", "../../data/ford"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_ford_dir(ford_dir).expect("scan data/ford");
        println!(
            "oem_ford smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(ford_dir)
            .expect("read data/ford")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_ford_dir(&path) {
                println!(
                    "oem_ford source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        let ford_count = auto9.manufacturer_codes("Ford");
        println!(
            "oem_ford auto9: dir={} total={} manufacturers={} Ford={:?} Mazda={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            ford_count,
            auto9.manufacturer_codes("Mazda")
        );
        assert_eq!(ford_count, Some(3315), "Automotive-9 Ford dictionary count");
        assert_eq!(auto9.manufacturer_codes("Mazda"), None);
        assert_eq!(
            ford_dtc_lookup(&auto9, "P0301"),
            vec![(
                "Ford".to_string(),
                "Cylinder #1 Misfire Detected".to_string()
            )]
        );
        assert!(ford_dtc_lookup(&auto9, "P99999").is_empty());

        let mut files = Vec::new();
        collect_files(Path::new(ford_dir), &mut files);
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(ford_dir))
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
                            println!("oem_ford dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => println!("oem_ford dbc: {rel} PARSE_FAILED"),
                    }
                }
                Some("json")
                    if under_named_dir(path, "obdb") && is_default_json(path) =>
                {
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
                            println!(
                                "oem_ford obdb: {rel} commands={commands} signals={signals}"
                            )
                        }
                        None => println!("oem_ford obdb: {rel} PARSE_FAILED"),
                    }
                }
                _ => {}
            }
        }
    }

    fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                collect_files(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
}
