//! GM / Opel OEM depth module (WP4 brand #5).
//!
//! Descriptive model-family catalog for the GM group (Opel, Vauxhall,
//! Chevrolet, Cadillac, GMC, Buick; PLAN §10.3 priority #5) plus a
//! deterministic scanner for the local-only GM source corpus under
//! `data/gm/` (opendbc `.dbc` databases, Caruspex CSV/translation exports,
//! OBDb signalsets and small DTC JSON collections). The catalog is metadata
//! only: it contains no CAN IDs, DIDs, DTCs or routines. No data is
//! embedded; everything is read at runtime from the local directory passed
//! to [`scan_gm_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionary through
//! [`gm_dtc_lookup`] (`Auto9Db::lookup_named`), using the existing
//! `automotive9::brand_manufacturers` corporate mapping: `opel`, `vauxhall`,
//! `chevrolet`, `cadillac`, `gmc` and `buick` all map to `GM` today, so the
//! lookup returns at most one deduplicated `("GM", description)` entry.
//!
//! The existing PSA seed-key transform (`seedkey.rs` + `psa_keys.inc`) is
//! independent of this module; see `docs/gaps_gm.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / new EV / regional families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GmTier {
    A,
    B,
}

impl GmTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            GmTier::A => "A",
            GmTier::B => "B",
        }
    }
}

/// One GM model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GmModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: GmTier,
}

/// GM model families for the Turkey-market priority list (PLAN §10.3).
///
/// Brands use the canonical ids `opel`, `vauxhall`, `chevrolet`, `cadillac`,
/// `gmc`, `buick`; ids are unique lowercase-kebab. Tier A covers the PLAN
/// §10.3 target families (Opel Corsa/Astra/Insignia/Mokka/Crossland-
/// Grandland/Zafira/Vivaro/Combo and Chevrolet Aveo/Cruze/Captiva), Tier B
/// covers rebadged Vauxhall, niche/sports, legacy and new EV/truck families.
/// Platform strings are descriptive only. Entries are grouped by brand in
/// first-appearance order (used by [`gm_report_json`]).
pub static GM_MODELS: &[GmModel] = &[
    // Opel — Tier A
    GmModel {
        id: "opel-corsa",
        brand: "opel",
        model: "Corsa (D / E / F)",
        years: "2006–2025",
        platform: "Gamma II / CMP",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-astra",
        brand: "opel",
        model: "Astra (H / J / K / L)",
        years: "2004–2025",
        platform: "Delta / Delta II / D2XX / EMP2",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-insignia",
        brand: "opel",
        model: "Insignia (A / B)",
        years: "2008–2022",
        platform: "Epsilon II / E2XX",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-mokka",
        brand: "opel",
        model: "Mokka (A / B)",
        years: "2012–2025",
        platform: "Gamma II / CMP",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-crossland-grandland",
        brand: "opel",
        model: "Crossland / Grandland (X)",
        years: "2017–2025",
        platform: "PF1 / EMP2 / STLA Medium",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-zafira",
        brand: "opel",
        model: "Zafira (B / Tourer)",
        years: "2005–2019",
        platform: "Delta / Delta II",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-vivaro",
        brand: "opel",
        model: "Vivaro (A / B / C)",
        years: "2001–2025",
        platform: "Renault Trafic / EMP2",
        tier: GmTier::A,
    },
    GmModel {
        id: "opel-combo",
        brand: "opel",
        model: "Combo (C / D / E)",
        years: "2001–2025",
        platform: "Gamma / Fiat Small / EMP2",
        tier: GmTier::A,
    },
    // Opel — Tier B (EV)
    GmModel {
        id: "opel-corsa-e",
        brand: "opel",
        model: "Corsa-e",
        years: "2019–2025+",
        platform: "CMP",
        tier: GmTier::B,
    },
    GmModel {
        id: "opel-mokka-e",
        brand: "opel",
        model: "Mokka-e",
        years: "2020–2025+",
        platform: "CMP",
        tier: GmTier::B,
    },
    GmModel {
        id: "opel-astra-e",
        brand: "opel",
        model: "Astra-e",
        years: "2023–2025+",
        platform: "EMP2",
        tier: GmTier::B,
    },
    GmModel {
        id: "opel-frontera-e",
        brand: "opel",
        model: "Frontera-e",
        years: "2024–2025+",
        platform: "CMP",
        tier: GmTier::B,
    },
    // Vauxhall — Tier B (rebadged Opel, UK market)
    GmModel {
        id: "vauxhall-corsa",
        brand: "vauxhall",
        model: "Corsa",
        years: "2006–2025",
        platform: "Gamma II / CMP",
        tier: GmTier::B,
    },
    GmModel {
        id: "vauxhall-astra",
        brand: "vauxhall",
        model: "Astra",
        years: "2004–2025",
        platform: "Delta / Delta II / D2XX / EMP2",
        tier: GmTier::B,
    },
    // Chevrolet — Tier A
    GmModel {
        id: "chevrolet-aveo",
        brand: "chevrolet",
        model: "Aveo",
        years: "2006–2015",
        platform: "Gamma / Gamma II",
        tier: GmTier::A,
    },
    GmModel {
        id: "chevrolet-cruze",
        brand: "chevrolet",
        model: "Cruze",
        years: "2008–2015",
        platform: "Delta II",
        tier: GmTier::A,
    },
    GmModel {
        id: "chevrolet-captiva",
        brand: "chevrolet",
        model: "Captiva",
        years: "2006–2015",
        platform: "Theta",
        tier: GmTier::A,
    },
    // Chevrolet — Tier B (sports / EV)
    GmModel {
        id: "chevrolet-camaro",
        brand: "chevrolet",
        model: "Camaro",
        years: "2009–2024",
        platform: "Zeta / Alpha",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-corvette",
        brand: "chevrolet",
        model: "Corvette",
        years: "2005–2025",
        platform: "Y-body / C8",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-bolt-ev",
        brand: "chevrolet",
        model: "Bolt EV",
        years: "2016–2023",
        platform: "BEV2 (Gamma II)",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-bolt-euv",
        brand: "chevrolet",
        model: "Bolt EUV",
        years: "2021–2023",
        platform: "BEV2 (Gamma II)",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-equinox-ev",
        brand: "chevrolet",
        model: "Equinox EV",
        years: "2023–2025+",
        platform: "Ultium (BEV3)",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-blazer-ev",
        brand: "chevrolet",
        model: "Blazer EV",
        years: "2023–2025+",
        platform: "Ultium (BEV3)",
        tier: GmTier::B,
    },
    GmModel {
        id: "chevrolet-silverado-ev",
        brand: "chevrolet",
        model: "Silverado EV",
        years: "2023–2025+",
        platform: "BT1",
        tier: GmTier::B,
    },
    // Cadillac — Tier B
    GmModel {
        id: "cadillac-ct5",
        brand: "cadillac",
        model: "CT5",
        years: "2019–2025",
        platform: "Alpha II",
        tier: GmTier::B,
    },
    GmModel {
        id: "cadillac-lyriq",
        brand: "cadillac",
        model: "Lyriq",
        years: "2022–2025+",
        platform: "Ultium (BEV3)",
        tier: GmTier::B,
    },
    // GMC — Tier B
    GmModel {
        id: "gmc-hummer-ev",
        brand: "gmc",
        model: "Hummer EV",
        years: "2022–2025+",
        platform: "BT1",
        tier: GmTier::B,
    },
    GmModel {
        id: "gmc-sierra-ev",
        brand: "gmc",
        model: "Sierra EV",
        years: "2023–2025+",
        platform: "BT1",
        tier: GmTier::B,
    },
    // Buick — Tier B
    GmModel {
        id: "buick-enclave",
        brand: "buick",
        model: "Enclave",
        years: "2007–2025",
        platform: "Lambda / C1XX",
        tier: GmTier::B,
    },
    GmModel {
        id: "buick-encore",
        brand: "buick",
        model: "Encore",
        years: "2012–2025",
        platform: "Gamma II / GEM",
        tier: GmTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static GmModel> {
    GM_MODELS
        .iter()
        .filter(|model| model.tier == GmTier::A)
        .collect()
}

/// Tier B (niche / new EV / regional) model families.
pub fn tier_b_models() -> Vec<&'static GmModel> {
    GM_MODELS
        .iter()
        .filter(|model| model.tier == GmTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static GmModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    GM_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static GmModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    GM_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local GM source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct GmSources {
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
    /// All remaining files (licenses, READMEs, YAML, other JSON, ECU data, …).
    pub other_files: usize,
}

impl GmSources {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".to_string(), Json::String(self.root.clone())),
            ("dbc_files".to_string(), Json::Number(self.dbc_files as f64)),
            ("dbc_messages".to_string(), Json::Number(self.dbc_messages as f64)),
            ("dbc_signals".to_string(), Json::Number(self.dbc_signals as f64)),
            ("caruspex_files".to_string(), Json::Number(self.caruspex_files as f64)),
            ("obdb_repos".to_string(), Json::Number(self.obdb_repos as f64)),
            ("obdb_commands".to_string(), Json::Number(self.obdb_commands as f64)),
            ("obdb_signals".to_string(), Json::Number(self.obdb_signals as f64)),
            ("dtc_files".to_string(), Json::Number(self.dtc_files as f64)),
            ("other_files".to_string(), Json::Number(self.other_files as f64)),
        ])
    }
}

/// Recursively scan `dir` and aggregate GM source counts.
///
/// * `*.dbc` (case-insensitive) → [`DbcDatabase::parse`]: file count and
///   message/signal totals for successfully parsed files; malformed or
///   unreadable files are counted as `dbc_files` but add no messages/signals
///   and are skipped without failing the scan. Bytes are decoded as UTF-8,
///   falling back to lossy UTF-8.
/// * Non-DBC files anywhere under a directory component named `caruspex`
///   (case-insensitive) → `caruspex_files`.
/// * Files named `default.json` (case-insensitive) under an `obdb` component →
///   `obdb_repos`, parsed with [`ObdbFile::parse`] for `obdb_commands` and
///   `obdb_signals`; malformed or unreadable files still count as one repo
///   but add no commands/signals.
/// * `.json` files (case-insensitive) under a `dtc` component → `dtc_files`.
/// * Every other file → `other_files`.
///
/// A missing, unreadable or non-directory `dir` returns [`Error::Io`].
/// Traversal order is sorted so results are deterministic.
pub fn scan_gm_dir(dir: &str) -> Result<GmSources> {
    let root = Path::new(dir);
    let mut out = GmSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut GmSources) -> Result<()> {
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

fn under_component(path: &Path, component: &str) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|part| {
            part.as_os_str()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(component))
        })
    })
}

fn scan_file(path: &Path, out: &mut GmSources) {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());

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

    if under_component(path, "caruspex") {
        out.caruspex_files += 1;
        return;
    }

    let is_default_json = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("default.json"));
    if under_component(path, "obdb") && is_default_json {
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

    if under_component(path, "dtc") && extension.as_deref() == Some("json") {
        out.dtc_files += 1;
        return;
    }

    out.other_files += 1;
}

/// Deterministic JSON report for the GM catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`GmSources::to_json`]).
pub fn gm_report_json(sources: Option<&GmSources>) -> Json {
    let total = GM_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in GM_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = GM_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = GM_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == GmTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = GM_MODELS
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

/// Look up a GM DTC across every GM brand dictionary mapped by
/// `automotive9::brand_manufacturers`: `opel`, `vauxhall`, `chevrolet`,
/// `cadillac`, `gmc` and `buick` all currently map to `GM`.
///
/// Returns unique `(manufacturer, description)` pairs in first-appearance
/// brand/manufacturer order (deduped by pair), empty when the code is
/// unknown or only present for other manufacturers. Code normalization
/// (trim, case) is handled by [`Auto9Db::lookup_named`].
pub fn gm_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    const BRANDS: [&str; 6] = ["opel", "vauxhall", "chevrolet", "cadillac", "gmc", "buick"];
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in BRANDS {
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
                "openlaunch-oem-gm-{tag}-{}-{nanos}",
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

    const OBDB_FIXTURE: &str = r#"{
  "notice": "fixture",
  "commands": [
    {
      "hdr": "7E0",
      "rax": "7E8",
      "cmd": {"22": "0101"},
      "signals": [
        {"id": "SIG_A", "path": "Engine", "name": "A", "fmt": {"len": 8, "unit": "rpm"}},
        {"id": "SIG_B", "path": "Engine", "name": "B", "fmt": {"len": 16, "bix": 8, "unit": "%", "div": 10}}
      ]
    },
    {
      "hdr": "7E1",
      "cmd": {"22": "0102"},
      "signals": [
        {"id": "SIG_C", "path": "Body", "name": "C", "fmt": {"len": 8}}
      ]
    }
  ]
}"#;

    const OBDB_SECOND_FIXTURE: &str = r#"{
  "commands": [
    {
      "cmd": {"22": "0103"},
      "signals": [
        {"id": "OTHER_A", "path": "Body", "name": "Other", "fmt": {"len": 8}}
      ]
    }
  ]
}"#;

    #[test]
    fn catalog_has_unique_ids_valid_brands_and_tiers() {
        assert!(GM_MODELS.len() >= 18, "expected at least 18 model families");
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(!a.is_empty());
        assert!(!b.is_empty());
        assert!(a.len() >= 10, "expected at least 10 Tier A model families");
        assert_eq!(
            a.len(),
            GM_MODELS.iter().filter(|m| m.tier == GmTier::A).count()
        );
        assert_eq!(
            b.len(),
            GM_MODELS.iter().filter(|m| m.tier == GmTier::B).count()
        );
        assert_eq!(a.len() + b.len(), GM_MODELS.len());

        let allowed_brands = ["opel", "vauxhall", "chevrolet", "cadillac", "gmc", "buick"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in GM_MODELS {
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
                "id {} should be prefixed by brand {}",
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
                (2001..=2025).contains(&start_year),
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
        assert_eq!(brands.len(), allowed_brands.len());
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("bmw").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "opel-corsa",
            "opel-astra",
            "opel-insignia",
            "opel-mokka",
            "opel-crossland-grandland",
            "opel-zafira",
            "opel-vivaro",
            "opel-combo",
            "chevrolet-aveo",
            "chevrolet-cruze",
            "chevrolet-captiva",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, GmTier::A, "{id} should be Tier A");
        }
        for id in [
            "opel-corsa-e",
            "opel-mokka-e",
            "opel-astra-e",
            "opel-frontera-e",
            "vauxhall-astra",
            "chevrolet-camaro",
            "chevrolet-corvette",
            "chevrolet-bolt-ev",
            "chevrolet-bolt-euv",
            "chevrolet-equinox-ev",
            "chevrolet-blazer-ev",
            "chevrolet-silverado-ev",
            "cadillac-ct5",
            "cadillac-lyriq",
            "gmc-hummer-ev",
            "gmc-sierra-ev",
            "buick-enclave",
            "buick-encore",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, GmTier::B, "{id} should be Tier B");
        }
        // PLAN §10.3 year anchors for the GM target families.
        assert_eq!(model_by_id("opel-corsa").unwrap().years, "2006–2025");
        assert_eq!(model_by_id("opel-astra").unwrap().years, "2004–2025");
        assert_eq!(model_by_id("opel-insignia").unwrap().years, "2008–2022");
        assert_eq!(model_by_id("opel-mokka").unwrap().years, "2012–2025");
        assert_eq!(model_by_id("opel-zafira").unwrap().years, "2005–2019");
        assert_eq!(model_by_id("opel-vivaro").unwrap().years, "2001–2025");
        assert_eq!(model_by_id("chevrolet-aveo").unwrap().years, "2006–2015");
        assert_eq!(model_by_id("chevrolet-cruze").unwrap().years, "2008–2015");
        assert_eq!(model_by_id("chevrolet-captiva").unwrap().years, "2006–2015");
        assert_eq!(GmTier::A.as_str(), "A");
        assert_eq!(GmTier::B.as_str(), "B");
    }

    #[test]
    fn scan_gm_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC files: valid lowercase, valid uppercase extension, malformed.
        tree.write("opendbc/opendbc/dbc/gm_fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/opendbc/dbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/opendbc/dbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory; JSON
        // translations there count as caruspex, never as dtc.
        tree.write("caruspex/ecus/gm.csv", b"family,kind,request\n");
        tree.write("caruspex/ecus/opel.csv", b"family,kind,request\n");
        tree.write("caruspex/translations/tr/core_dtcgm50.json", b"{\"a\":\"b\"}");
        // OBDb repos: two valid signalsets and one malformed default.json.
        tree.write(
            "obdb/Chevrolet-Cruze/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Chevrolet-Cruze/generations.yaml", b"generations: []\n");
        tree.write("obdb/Chevrolet-Cruze/README.md", b"notes");
        tree.write("obdb/VauxhallOpel-Corsa-e/signalsets/v3/default.json", OBDB_SECOND_FIXTURE.as_bytes());
        tree.write("obdb/VauxhallOpel-Corsa-e/signalsets/v3/extra.json", b"{}");
        tree.write("obdb/VauxhallOpel-Corsa-e/LICENSE", b"CC-BY-SA-4.0");
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/opel.json", b"{\"P1300\":\"Opel code\"}");
        tree.write("dtc/nested/gm.json", b"{\"P0300\":\"GM misfire\"}");
        tree.write("dtc/LICENSE", b"MIT");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("obd2core/chevy_duramax_lbz.yaml", b"spec_version: 1.0\n");
        tree.write("caruspex-not/notes.txt", b"note");

        let root = tree.str_path();
        let sources = scan_gm_dir(&root).unwrap();
        assert_eq!(
            sources,
            GmSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 3,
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
        assert_eq!(json_value.get("root").and_then(Json::as_str), Some(root.as_str()));
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("dbc_messages").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dbc_signals").and_then(Json::as_u32), Some(8));
        assert_eq!(json_value.get("caruspex_files").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_repos").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_commands").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_signals").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("other_files").and_then(Json::as_u32), Some(9));

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_gm_dir(&empty.str_path()).unwrap();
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
        match scan_gm_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_gm_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn gm_report_json_is_deterministic_and_carries_sources() {
        let report = gm_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(GM_MODELS.len() as u32)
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
        assert_eq!(brands.len(), 6);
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
                    .filter(|m| m.tier == GmTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == GmTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, GM_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            brand_names,
            vec!["opel", "vauxhall", "chevrolet", "cadillac", "gmc", "buick"]
        );

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), GM_MODELS.len());
        for (entry, model) in models.iter().zip(GM_MODELS) {
            assert_eq!(entry.get("id").and_then(Json::as_str), Some(model.id));
            assert_eq!(entry.get("brand").and_then(Json::as_str), Some(model.brand));
            assert_eq!(entry.get("model").and_then(Json::as_str), Some(model.model));
            assert_eq!(entry.get("years").and_then(Json::as_str), Some(model.years));
            assert_eq!(entry.get("platform").and_then(Json::as_str), Some(model.platform));
            assert_eq!(entry.get("tier").and_then(Json::as_str), Some(model.tier.as_str()));
            assert_eq!(entry.as_object().unwrap().len(), 6);
        }
        // No invented identifiers: catalog strings only describe metadata.
        let text = json::stringify(&report);
        assert_eq!(text, json::stringify(&gm_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", GM_MODELS.len())));
        assert!(text.contains("\"brand\":\"opel\""));
        assert!(text.contains("\"id\":\"opel-corsa\""));
        assert!(text.contains("\"platform\":\"BT1\""));

        let sources = GmSources {
            root: "data/gm".to_string(),
            dbc_files: 12,
            dbc_messages: 100,
            dbc_signals: 300,
            caruspex_files: 8,
            obdb_repos: 65,
            obdb_commands: 40,
            obdb_signals: 900,
            dtc_files: 6,
            other_files: 10,
        };
        let with_sources = gm_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&gm_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(GM_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/gm\",\"dbc_files\":12,\"dbc_messages\":100,\"dbc_signals\":300,\"caruspex_files\":8,\"obdb_repos\":65,\"obdb_commands\":40,\"obdb_signals\":900,\"dtc_files\":6,\"other_files\":10}"
        ));
    }

    #[test]
    fn gm_dtc_lookup_uses_gm_dictionary_once_and_ignores_other_brands() {
        let db = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap();
        assert_eq!(
            gm_dtc_lookup(&db, "P0300"),
            vec![("GM".to_string(), "GM misfire".to_string())]
        );
        assert_eq!(
            gm_dtc_lookup(&db, " p0300 "),
            vec![("GM".to_string(), "GM misfire".to_string())]
        );
        assert!(gm_dtc_lookup(&db, "P9999").is_empty());
        let other = Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap();
        assert!(gm_dtc_lookup(&other, "P0300").is_empty());
        let empty = Auto9Db::parse_json("GM", "{}").unwrap();
        assert!(gm_dtc_lookup(&empty, "P0300").is_empty());

        // Every GM brand id maps to the single GM manufacturer (deduped).
        for brand in ["opel", "vauxhall", "chevrolet", "cadillac", "gmc", "buick"] {
            assert_eq!(crate::automotive9::brand_manufacturers(brand), vec!["GM"]);
        }
        let mut db = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("GM", r#"{"P0301":"GM misfire 2"}"#).unwrap());
        assert_eq!(
            gm_dtc_lookup(&db, "P0301"),
            vec![("GM".to_string(), "GM misfire 2".to_string())]
        );
    }

    #[test]
    fn real_data_gm_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(gm_dir) = ["data/gm", "../../data/gm"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_gm_dir(gm_dir).expect("scan data/gm");
        println!(
            "oem_gm smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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

        let mut entries: Vec<PathBuf> = std::fs::read_dir(gm_dir)
            .expect("read data/gm")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_gm_dir(&path) {
                println!(
                    "oem_gm source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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

        // Per-file parse evidence for DBC and OBDb signalsets.
        let mut files = Vec::new();
        collect_files(Path::new(gm_dir), &mut files);
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(gm_dir))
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
                            println!("oem_gm dbc: {rel} messages={messages} signals={signals}")
                        }
                        None => println!("oem_gm dbc: {rel} PARSE_FAILED"),
                    }
                }
                Some("json")
                    if under_component(path, "obdb")
                        && path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.eq_ignore_ascii_case("default.json")) =>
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
                                "oem_gm obdb: {rel} commands={commands} signals={signals}"
                            )
                        }
                        None => println!("oem_gm obdb: {rel} PARSE_FAILED"),
                    }
                }
                _ => {}
            }
        }

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        let gm = auto9.manufacturer_codes("GM");
        println!(
            "oem_gm auto9: dir={} total={} manufacturers={} GM={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            gm
        );
        // 5,325 raw keys in GM.json, 5,323 loaded after Auto9Db filtering.
        assert_eq!(gm, Some(5323), "Automotive-9 GM dictionary count");
        let p1172 = gm_dtc_lookup(&auto9, "P1172");
        println!("oem_gm sample: code=P1172 results={:?}", p1172);
        assert_eq!(
            p1172,
            vec![(
                "GM".to_string(),
                "Fuel Transfer Pump Flow Insufficient".to_string()
            )]
        );
        assert!(gm_dtc_lookup(&auto9, "P99999").is_empty());
    }

    fn extension_lower(path: &Path) -> Option<String> {
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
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
