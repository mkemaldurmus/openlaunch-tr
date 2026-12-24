//! Mitsubishi OEM depth module (WP4 brand #12).
//!
//! Descriptive model-family catalog for Mitsubishi (PLAN §10.3 priority #12)
//! plus a deterministic scanner for the local-only Mitsubishi source corpus
//! under `data/mitsubishi/` (community `.dbc` databases, Caruspex CSV
//! exports, OBDb signalsets, DTC dictionaries and protocol/PID reference
//! notes). The catalog is metadata only: it contains no CAN IDs, DIDs, DTCs
//! or routines. No data is embedded; everything is read at runtime from the
//! local directory passed to [`scan_mitsubishi_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 `Mitsubishi` dictionary
//! through [`mitsubishi_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the
//! brand id `mitsubishi` via `automotive9::brand_manufacturers` (which maps
//! `mitsubishi` → `Mitsubishi`). `data/automotive9/Mitsubishi.json` holds
//! 3,998 normalized codes (e.g. `B1000` → "Inside temp.sensor performance").
//!
//! `seedkey.rs` has no Mitsubishi/MUT-III-specific algorithm (the 16 catalog
//! entries cover simulator/ESP/RBTM/HU45/XOR/VGS/Daimler/Honda/Hyundai
//! SIMK/Marquardt/Bosch/PSA/VW SA2 only); `data/ddt4all/` has no Mitsubishi
//! vehicle project or ECU JSON (the string "Mitsubishi" only appears as a
//! head-unit manufacturer label inside shared infotainment JSON files), and
//! `commaai/opendbc` master carries no Mitsubishi DBC. See
//! `docs/gaps_mitsubishi.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / regional / new EV families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MitsubishiTier {
    A,
    B,
}

impl MitsubishiTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            MitsubishiTier::A => "A",
            MitsubishiTier::B => "B",
        }
    }
}

/// One Mitsubishi model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MitsubishiModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: MitsubishiTier,
}

/// Mitsubishi model families for the Turkey-market priority list
/// (PLAN §10.3).
///
/// Brand id is `mitsubishi`; ids are unique lowercase-kebab prefixed with
/// `mitsubishi-`. Tier A covers the mainstream families (11: L200/Triton,
/// ASX, Outlander, Eclipse Cross, Space Star/Mirage, Attrage,
/// Pajero/Montero, Pajero Sport, Lancer, Grandis, Colt). Tier B covers the
/// EV / niche / regional / new families (7: Outlander PHEV, Xpander, Xforce,
/// Destinator, eK X EV / eK Wagon, Minicab MiEV, i-MiEV). Platform strings
/// are descriptive only (model/chassis codes or descriptive segment where no
/// stable public code is asserted).
pub static MITSUBISHI_MODELS: &[MitsubishiModel] = &[
    // Tier A — mainstream families
    MitsubishiModel {
        id: "mitsubishi-l200-triton",
        brand: "mitsubishi",
        model: "L200 / Triton",
        years: "2006–2025",
        platform: "KB / KK / KL / MV (ladder frame)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-asx",
        brand: "mitsubishi",
        model: "ASX",
        years: "2010–2023",
        platform: "GA (ASX / RVR / Outlander Sport)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-outlander",
        brand: "mitsubishi",
        model: "Outlander",
        years: "2007–2024",
        platform: "CW / GF / GN (Outlander XL–IV)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-eclipse-cross",
        brand: "mitsubishi",
        model: "Eclipse Cross",
        years: "2017–2025",
        platform: "GK (GS platform)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-space-star-mirage",
        brand: "mitsubishi",
        model: "Space Star / Mirage",
        years: "2013–2024",
        platform: "A03A (Mirage / Space Star)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-attrage",
        brand: "mitsubishi",
        model: "Attrage",
        years: "2013–2023",
        platform: "A13A (Attrage / Mirage G4)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-pajero-montero",
        brand: "mitsubishi",
        model: "Pajero / Montero",
        years: "2006–2021",
        platform: "V80 / V90 (Pajero IV)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-pajero-sport",
        brand: "mitsubishi",
        model: "Pajero Sport",
        years: "2008–2025",
        platform: "KH / KS / QE (ladder frame)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-lancer",
        brand: "mitsubishi",
        model: "Lancer",
        years: "2005–2019",
        platform: "CS / CY (Lancer IX–X); CZ4A (Evolution X)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-grandis",
        brand: "mitsubishi",
        model: "Grandis",
        years: "2005–2011",
        platform: "NA4W (Grandis MPV)",
        tier: MitsubishiTier::A,
    },
    MitsubishiModel {
        id: "mitsubishi-colt",
        brand: "mitsubishi",
        model: "Colt",
        years: "2023–2025",
        platform: "Renault CMF-B (Alliance)",
        tier: MitsubishiTier::A,
    },
    // Tier B — EV / niche / regional / new families
    MitsubishiModel {
        id: "mitsubishi-outlander-phev",
        brand: "mitsubishi",
        model: "Outlander PHEV",
        years: "2013–2025",
        platform: "GG2W / GN (twin-motor 4WD PHEV)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-xpander",
        brand: "mitsubishi",
        model: "Xpander",
        years: "2017–2025",
        platform: "ASEAN compact MPV (Xpander)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-xforce",
        brand: "mitsubishi",
        model: "Xforce",
        years: "2023–2025",
        platform: "ASEAN compact SUV (Xforce)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-destinator",
        brand: "mitsubishi",
        model: "Destinator",
        years: "2025–2026+",
        platform: "ASEAN compact SUV (Destinator)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-ek-x-ev-ek-wagon",
        brand: "mitsubishi",
        model: "eK X EV / eK Wagon",
        years: "2022–2025",
        platform: "Alliance kei EV (eK X EV / eK Wagon)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-minicab-miev",
        brand: "mitsubishi",
        model: "Minicab MiEV",
        years: "2011–2021",
        platform: "i-MiEV-based kei van (Minicab MiEV)",
        tier: MitsubishiTier::B,
    },
    MitsubishiModel {
        id: "mitsubishi-i-miev",
        brand: "mitsubishi",
        model: "i-MiEV",
        years: "2009–2021",
        platform: "HA3W / HA4W (i-MiEV / iOn / C-Zero)",
        tier: MitsubishiTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static MitsubishiModel> {
    MITSUBISHI_MODELS
        .iter()
        .filter(|model| model.tier == MitsubishiTier::A)
        .collect()
}

/// Tier B (niche / regional / new EV) model families.
pub fn tier_b_models() -> Vec<&'static MitsubishiModel> {
    MITSUBISHI_MODELS
        .iter()
        .filter(|model| model.tier == MitsubishiTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static MitsubishiModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    MITSUBISHI_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static MitsubishiModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    MITSUBISHI_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local Mitsubishi source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct MitsubishiSources {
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

impl MitsubishiSources {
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

/// Recursively scan `dir` and aggregate Mitsubishi source counts.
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
pub fn scan_mitsubishi_dir(dir: &str) -> Result<MitsubishiSources> {
    let root = Path::new(dir);
    let mut out = MitsubishiSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut MitsubishiSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut MitsubishiSources) {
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

/// Deterministic JSON report for the Mitsubishi catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order:
/// `mitsubishi`), `models` (`[{id, brand, model, years, platform, tier}]`,
/// catalog order) and `sources` when `sources` is `Some` (see
/// [`MitsubishiSources::to_json`]).
pub fn mitsubishi_report_json(sources: Option<&MitsubishiSources>) -> Json {
    let total = MITSUBISHI_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in MITSUBISHI_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = MITSUBISHI_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = MITSUBISHI_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == MitsubishiTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = MITSUBISHI_MODELS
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

/// Look up a Mitsubishi DTC through the `mitsubishi` brand chain
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. `brand_manufacturers("mitsubishi")` maps to
/// `["Mitsubishi"]`, so a code present in `data/automotive9/Mitsubishi.json`
/// (3,998 codes) resolves to `("Mitsubishi", description)`.
pub fn mitsubishi_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in ["mitsubishi"] {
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
                "openlaunch-oem-mitsubishi-{tag}-{}-{nanos}",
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
    fn catalog_has_unique_ids_valid_brand_and_tiers() {
        assert!(
            MITSUBISHI_MODELS.len() >= 18,
            "expected at least 18 model families (10+ Tier A + Tier B)"
        );
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(a.len() >= 10, "expected at least 10 Tier A families");
        assert!(b.len() >= 7, "expected at least 7 Tier B families");
        assert_eq!(
            a.len(),
            MITSUBISHI_MODELS
                .iter()
                .filter(|m| m.tier == MitsubishiTier::A)
                .count()
        );
        assert_eq!(
            b.len(),
            MITSUBISHI_MODELS
                .iter()
                .filter(|m| m.tier == MitsubishiTier::B)
                .count()
        );
        assert_eq!(a.len() + b.len(), MITSUBISHI_MODELS.len());

        let mut ids = std::collections::HashSet::new();
        for model in MITSUBISHI_MODELS {
            assert!(ids.insert(model.id), "duplicate id {}", model.id);
            assert_eq!(model.brand, "mitsubishi", "unexpected brand for {}", model.id);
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
                model.id.starts_with("mitsubishi-"),
                "id {} should be prefixed with brand mitsubishi",
                model.id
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
        assert_eq!(models_by_brand("mitsubishi").len(), MITSUBISHI_MODELS.len());
        assert!(models_by_brand("nissan").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());
        assert!(model_by_id("   ").is_none());

        for id in [
            "mitsubishi-l200-triton",
            "mitsubishi-asx",
            "mitsubishi-outlander",
            "mitsubishi-eclipse-cross",
            "mitsubishi-space-star-mirage",
            "mitsubishi-attrage",
            "mitsubishi-pajero-montero",
            "mitsubishi-pajero-sport",
            "mitsubishi-lancer",
            "mitsubishi-grandis",
            "mitsubishi-colt",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, MitsubishiTier::A, "{id} should be Tier A");
        }
        for id in [
            "mitsubishi-outlander-phev",
            "mitsubishi-xpander",
            "mitsubishi-xforce",
            "mitsubishi-destinator",
            "mitsubishi-ek-x-ev-ek-wagon",
            "mitsubishi-minicab-miev",
            "mitsubishi-i-miev",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, MitsubishiTier::B, "{id} should be Tier B");
        }
        // Target year anchors from the WP4 brief.
        assert_eq!(model_by_id("mitsubishi-l200-triton").unwrap().years, "2006–2025");
        assert_eq!(model_by_id("mitsubishi-asx").unwrap().years, "2010–2023");
        assert_eq!(model_by_id("mitsubishi-outlander").unwrap().years, "2007–2024");
        assert_eq!(
            model_by_id("mitsubishi-eclipse-cross").unwrap().years,
            "2017–2025"
        );
        assert_eq!(
            model_by_id("mitsubishi-space-star-mirage").unwrap().years,
            "2013–2024"
        );
        assert_eq!(model_by_id("mitsubishi-attrage").unwrap().years, "2013–2023");
        assert_eq!(
            model_by_id("mitsubishi-pajero-montero").unwrap().years,
            "2006–2021"
        );
        assert_eq!(
            model_by_id("mitsubishi-pajero-sport").unwrap().years,
            "2008–2025"
        );
        assert_eq!(model_by_id("mitsubishi-lancer").unwrap().years, "2005–2019");
        assert_eq!(model_by_id("mitsubishi-colt").unwrap().years, "2023–2025");
        assert_eq!(model_by_id("mitsubishi-i-miev").unwrap().years, "2009–2021");
        assert_eq!(MitsubishiTier::A.as_str(), "A");
        assert_eq!(MitsubishiTier::B.as_str(), "B");
    }

    #[test]
    fn scan_mitsubishi_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/ecus/mitsubishi.csv", b"family,kind,request\n");
        tree.write("caruspex/pids/mitsubishi-i-miev.csv", b"#@ id: mitsubishi-i-miev\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Mitsubishi-ASX/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Mitsubishi-ASX/generations.yaml", b"generations: []\n");
        tree.write("obdb/Mitsubishi-ASX/README.md", b"notes");
        tree.write("obdb/Mitsubishi-ASX/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Mitsubishi-Outlander/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        tree.write("obdb/Broken/notes.txt", b"note");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/mitsubishi.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/nested/parhipov.json", b"{\"P0300\":\"Misfire\"}");
        tree.write("dtc/NOTES.txt", b"note");
        // Remaining files.
        tree.write("README.md", b"notes");
        tree.write("refs/plaes/README.rst", b"i-MiEV OBD-II notes");
        tree.write("refs/ecu-explorer/mut3.ts", b"export {};\n");

        let root = tree.str_path();
        let sources = scan_mitsubishi_dir(&root).unwrap();
        assert_eq!(
            sources,
            MitsubishiSources {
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
        let empty_sources = scan_mitsubishi_dir(&empty.str_path()).unwrap();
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
        match scan_mitsubishi_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_mitsubishi_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn mitsubishi_report_json_is_deterministic_and_carries_sources() {
        let report = mitsubishi_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(MITSUBISHI_MODELS.len() as u32)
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
        assert_eq!(brands.len(), 1);
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(brand_names, vec!["mitsubishi"]);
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
                    .filter(|m| m.tier == MitsubishiTier::A)
                    .count()
            );
            assert_eq!(
                b,
                models_by_brand(brand)
                    .iter()
                    .filter(|m| m.tier == MitsubishiTier::B)
                    .count()
            );
            assert_eq!(a + b, models);
            assert_eq!(entry.as_object().unwrap().len(), 4);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, MITSUBISHI_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert!(sum_a >= 10);
        assert!(sum_models >= 18);

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), MITSUBISHI_MODELS.len());
        for (entry, model) in models.iter().zip(MITSUBISHI_MODELS) {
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
        assert_eq!(text, json::stringify(&mitsubishi_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", MITSUBISHI_MODELS.len())));
        assert!(text.contains("\"brand\":\"mitsubishi\""));
        assert!(text.contains("\"id\":\"mitsubishi-l200-triton\""));
        assert!(text.contains("\"id\":\"mitsubishi-outlander-phev\""));
        assert!(text.contains("\"id\":\"mitsubishi-i-miev\""));

        let sources = MitsubishiSources {
            root: "data/mitsubishi".to_string(),
            dbc_files: 5,
            dbc_messages: 120,
            dbc_signals: 800,
            caruspex_files: 5,
            obdb_repos: 15,
            obdb_commands: 100,
            obdb_signals: 900,
            dtc_files: 2,
            other_files: 40,
        };
        let with_sources = mitsubishi_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&mitsubishi_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(MITSUBISHI_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/mitsubishi\",\"dbc_files\":5,\"dbc_messages\":120,\"dbc_signals\":800,\"caruspex_files\":5,\"obdb_repos\":15,\"obdb_commands\":100,\"obdb_signals\":900,\"dtc_files\":2,\"other_files\":40}"
        ));
    }

    #[test]
    fn mitsubishi_dtc_lookup_uses_mitsubishi_mapping_and_real_code() {
        // Fixture dictionaries: Mitsubishi is mapped (`brand_manufacturers(
        // "mitsubishi") == ["Mitsubishi"]`), Ford must never leak in.
        let mut db = Auto9Db::parse_json("Mitsubishi", r#"{"P0300":"Mitsubishi misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap());
        assert_eq!(
            mitsubishi_dtc_lookup(&db, "P0300"),
            vec![("Mitsubishi".to_string(), "Mitsubishi misfire".to_string())]
        );
        assert_eq!(
            mitsubishi_dtc_lookup(&db, " p0300 "),
            vec![("Mitsubishi".to_string(), "Mitsubishi misfire".to_string())]
        );
        assert!(mitsubishi_dtc_lookup(&db, "P9999").is_empty());

        // Real code observed in data/automotive9/Mitsubishi.json (3,998
        // codes): B1000 -> "Inside temp.sensor performance". Kept as an
        // offline fixture so the lookup contract is verified without data/.
        let real = Auto9Db::parse_json(
            "Mitsubishi",
            r#"{"B1000":"Inside temp.sensor performance"}"#,
        )
        .unwrap();
        assert_eq!(
            mitsubishi_dtc_lookup(&real, "B1000"),
            vec![(
                "Mitsubishi".to_string(),
                "Inside temp.sensor performance".to_string()
            )]
        );
        assert_eq!(
            mitsubishi_dtc_lookup(&real, " b1000 "),
            vec![(
                "Mitsubishi".to_string(),
                "Inside temp.sensor performance".to_string()
            )]
        );
        assert!(mitsubishi_dtc_lookup(&real, "P99999").is_empty());

        // Ford-only dictionary is never returned for the Mitsubishi chain.
        let ford_only = Auto9Db::parse_json("Ford", r#"{"P0300":"Ford misfire"}"#).unwrap();
        assert!(mitsubishi_dtc_lookup(&ford_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Mitsubishi", "{}").unwrap();
        assert!(mitsubishi_dtc_lookup(&empty, "B1000").is_empty());

        // Document the actual mapping state the test observed.
        assert_eq!(
            crate::automotive9::brand_manufacturers("mitsubishi"),
            vec!["Mitsubishi"]
        );
        assert_eq!(
            crate::automotive9::brand_manufacturers("Mitsubishi"),
            vec!["Mitsubishi"]
        );
    }

    #[test]
    fn real_data_mitsubishi_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(mitsubishi_dir) = ["data/mitsubishi", "../../data/mitsubishi"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_mitsubishi_dir(mitsubishi_dir).expect("scan data/mitsubishi");
        println!(
            "oem_mitsubishi smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let mut entries: Vec<PathBuf> = std::fs::read_dir(mitsubishi_dir)
            .expect("read data/mitsubishi")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_mitsubishi_dir(&path) {
                println!(
                    "oem_mitsubishi source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        collect_files(Path::new(mitsubishi_dir), &mut files);
        let mut dbc_parsed = 0usize;
        let mut dbc_failed = 0usize;
        let mut obdb_parsed = 0usize;
        let mut obdb_empty = 0usize;
        let mut obdb_failed = 0usize;
        for path in &files {
            let rel = path
                .strip_prefix(Path::new(mitsubishi_dir))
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
                            println!(
                                "oem_mitsubishi dbc: {rel} messages={messages} signals={signals}"
                            )
                        }
                        None => {
                            dbc_failed += 1;
                            println!("oem_mitsubishi dbc: {rel} PARSE_FAILED")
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
                            }
                            println!(
                                "oem_mitsubishi obdb: {rel} commands={commands} signals={signals}"
                            );
                        }
                        None => {
                            obdb_failed += 1;
                            println!("oem_mitsubishi obdb: {rel} PARSE_FAILED");
                        }
                    }
                }
                _ => {}
            }
        }
        println!(
            "oem_mitsubishi parse: dbc_parsed={dbc_parsed} dbc_failed={dbc_failed} obdb_parsed={obdb_parsed} obdb_empty={obdb_empty} obdb_failed={obdb_failed}"
        );
        assert_eq!(dbc_failed, 0, "all local Mitsubishi DBC files parse");
        assert_eq!(obdb_failed, 0, "all local OBDb signalsets parse");

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        println!(
            "oem_mitsubishi auto9: dir={} total={} manufacturers={} Mitsubishi={:?} B1000={:?} P1100={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            auto9.manufacturer_codes("Mitsubishi"),
            mitsubishi_dtc_lookup(&auto9, "B1000"),
            mitsubishi_dtc_lookup(&auto9, "P1100")
        );
        assert_eq!(auto9.manufacturer_names().len(), 10);
        assert_eq!(auto9.manufacturer_codes("Mitsubishi"), Some(3998));
        assert_eq!(
            mitsubishi_dtc_lookup(&auto9, "B1000"),
            vec![(
                "Mitsubishi".to_string(),
                "Inside temp.sensor performance".to_string()
            )]
        );
        assert_eq!(
            mitsubishi_dtc_lookup(&auto9, " b1000 "),
            vec![(
                "Mitsubishi".to_string(),
                "Inside temp.sensor performance".to_string()
            )]
        );
        assert!(mitsubishi_dtc_lookup(&auto9, "P99999").is_empty());
    }
}
