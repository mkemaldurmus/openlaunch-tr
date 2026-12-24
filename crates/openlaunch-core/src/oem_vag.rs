//! Volkswagen Group (VAG) OEM depth module (WP4 brand #2).
//!
//! Descriptive model-family catalog for VW, Audi, Seat, Cupra, Skoda and
//! Porsche (PLAN §10.3 priority #2) plus a deterministic scanner for the
//! local-only VAG source corpus under `data/vag/` (VCDS `.lbl` label files,
//! opendbc `.dbc` databases, Caruspex CSV exports and other provenance
//! files). The catalog is metadata only: it contains no CAN IDs, DIDs, DTCs
//! or routines. No data is embedded; everything is read at runtime from the
//! local directory passed to [`scan_vag_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 `Volkswagen` dictionary
//! through [`vag_dtc_lookup`] (`Auto9Db::lookup_named`), matching the `vag`
//! brand chain in `automotive9::brand_manufacturers`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::Json;
use crate::lbl::LblFile;
use crate::transport::{Error, Result};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / new EV / SFD-era families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VagTier {
    A,
    B,
}

impl VagTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            VagTier::A => "A",
            VagTier::B => "B",
        }
    }
}

/// One Volkswagen Group model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VagModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: VagTier,
}

/// Volkswagen Group model families for the Turkey-market priority list.
///
/// Brands use the canonical ids `volkswagen`, `audi`, `seat`, `cupra`,
/// `skoda`, `porsche`; ids are unique lowercase-kebab. Tier A covers the
/// PLAN §10.3 target families, Tier B covers niche/new EV/SFD-era families.
/// Entries are grouped by brand in first-appearance order (used by
/// [`vag_report_json`]).
pub static VAG_MODELS: &[VagModel] = &[
    // Volkswagen
    VagModel {
        id: "volkswagen-polo",
        brand: "volkswagen",
        model: "Polo",
        years: "2001–2025",
        platform: "PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-golf",
        brand: "volkswagen",
        model: "Golf IV–VIII",
        years: "1997–2025",
        platform: "PQ34 / PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-passat",
        brand: "volkswagen",
        model: "Passat B5–B9",
        years: "1996–2025",
        platform: "PL45 / PQ46 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-jetta",
        brand: "volkswagen",
        model: "Jetta",
        years: "2005–2018",
        platform: "PQ35",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-tiguan",
        brand: "volkswagen",
        model: "Tiguan",
        years: "2007–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-t-roc-taigo",
        brand: "volkswagen",
        model: "T-Roc / Taigo",
        years: "2017–2025",
        platform: "MQB / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-caddy-transporter",
        brand: "volkswagen",
        model: "Caddy / Transporter T5–T7",
        years: "2003–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-id3-id5",
        brand: "volkswagen",
        model: "ID.3 / ID.4 / ID.5",
        years: "2020–2025",
        platform: "MEB",
        tier: VagTier::A,
    },
    VagModel {
        id: "volkswagen-id7",
        brand: "volkswagen",
        model: "ID.7",
        years: "2023–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Audi
    VagModel {
        id: "audi-a3",
        brand: "audi",
        model: "A3 8P / 8V / 8Y",
        years: "2003–2025",
        platform: "PQ35 / MQB / MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-a4",
        brand: "audi",
        model: "A4 B6–B9",
        years: "2000–2025",
        platform: "PL46 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-a6",
        brand: "audi",
        model: "A6 C6–C8",
        years: "2004–2025",
        platform: "C6 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q2",
        brand: "audi",
        model: "Q2",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q3",
        brand: "audi",
        model: "Q3",
        years: "2011–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q5",
        brand: "audi",
        model: "Q5",
        years: "2008–2025",
        platform: "MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q7",
        brand: "audi",
        model: "Q7",
        years: "2006–2025",
        platform: "PL71 / MLB / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "audi-q4-e-tron",
        brand: "audi",
        model: "Q4 e-tron",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    VagModel {
        id: "audi-q8-e-tron",
        brand: "audi",
        model: "Q8 e-tron",
        years: "2019–2025+",
        platform: "MLB evo",
        tier: VagTier::B,
    },
    // Skoda
    VagModel {
        id: "skoda-fabia",
        brand: "skoda",
        model: "Fabia",
        years: "2000–2025",
        platform: "PQ24 / PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-octavia",
        brand: "skoda",
        model: "Octavia",
        years: "2000–2025",
        platform: "PQ35 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-superb",
        brand: "skoda",
        model: "Superb",
        years: "2001–2025",
        platform: "PQ46 / MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-kodiaq",
        brand: "skoda",
        model: "Kodiaq",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-kamiq",
        brand: "skoda",
        model: "Kamiq",
        years: "2019–2025",
        platform: "MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "skoda-enyaq",
        brand: "skoda",
        model: "Enyaq",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Seat
    VagModel {
        id: "seat-ibiza",
        brand: "seat",
        model: "Ibiza",
        years: "2002–2025",
        platform: "PQ25 / MQB-A0",
        tier: VagTier::A,
    },
    VagModel {
        id: "seat-leon",
        brand: "seat",
        model: "Leon",
        years: "2005–2025",
        platform: "PQ35 / MQB / MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "seat-ateca",
        brand: "seat",
        model: "Ateca",
        years: "2016–2025",
        platform: "MQB",
        tier: VagTier::A,
    },
    // Cupra
    VagModel {
        id: "cupra-formentor",
        brand: "cupra",
        model: "Formentor",
        years: "2020–2025",
        platform: "MQB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "cupra-born",
        brand: "cupra",
        model: "Born",
        years: "2021–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    VagModel {
        id: "cupra-tavascan",
        brand: "cupra",
        model: "Tavascan",
        years: "2024–2025+",
        platform: "MEB",
        tier: VagTier::B,
    },
    // Porsche
    VagModel {
        id: "porsche-911",
        brand: "porsche",
        model: "911",
        years: "2005–2025",
        platform: "997 / 991 / 992",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-cayenne",
        brand: "porsche",
        model: "Cayenne",
        years: "2003–2025",
        platform: "PL71 / MLB evo",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-macan",
        brand: "porsche",
        model: "Macan",
        years: "2014–2025",
        platform: "MLB",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-panamera",
        brand: "porsche",
        model: "Panamera",
        years: "2009–2025",
        platform: "MSB",
        tier: VagTier::A,
    },
    VagModel {
        id: "porsche-taycan",
        brand: "porsche",
        model: "Taycan",
        years: "2019–2025+",
        platform: "J1",
        tier: VagTier::B,
    },
    VagModel {
        id: "porsche-macan-ev",
        brand: "porsche",
        model: "Macan EV",
        years: "2024–2025+",
        platform: "PPE",
        tier: VagTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static VagModel> {
    VAG_MODELS
        .iter()
        .filter(|model| model.tier == VagTier::A)
        .collect()
}

/// Tier B (niche / new EV / SFD-era) model families.
pub fn tier_b_models() -> Vec<&'static VagModel> {
    VAG_MODELS
        .iter()
        .filter(|model| model.tier == VagTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static VagModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    VAG_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static VagModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    VAG_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Aggregated counts for a local VAG source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct VagSources {
    pub root: String,
    /// Number of `.lbl` files discovered (case-insensitive extension).
    pub label_files: usize,
    /// `.lbl` files parsed successfully with [`crate::lbl::LblFile::parse`].
    pub labels_parsed: usize,
    /// Total label blocks across successfully parsed `.lbl` files.
    pub label_blocks: usize,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-label/non-DBC files located under a directory named `caruspex`.
    pub caruspex_files: usize,
    /// All remaining files (licenses, READMEs, JSON/CSV notes, ODX, …).
    pub other_files: usize,
}

impl VagSources {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".to_string(), Json::String(self.root.clone())),
            ("label_files".to_string(), Json::Number(self.label_files as f64)),
            ("labels_parsed".to_string(), Json::Number(self.labels_parsed as f64)),
            ("label_blocks".to_string(), Json::Number(self.label_blocks as f64)),
            ("dbc_files".to_string(), Json::Number(self.dbc_files as f64)),
            ("dbc_messages".to_string(), Json::Number(self.dbc_messages as f64)),
            ("dbc_signals".to_string(), Json::Number(self.dbc_signals as f64)),
            ("caruspex_files".to_string(), Json::Number(self.caruspex_files as f64)),
            ("other_files".to_string(), Json::Number(self.other_files as f64)),
        ])
    }
}

/// Recursively scan `dir` and aggregate VAG source counts.
///
/// * `*.lbl` (case-insensitive) → [`crate::lbl::LblFile::parse`]: file count,
///   successful parse count and total label blocks; malformed or unreadable
///   files are skipped without failing the scan. Label files are decoded as
///   UTF-8, falling back to lossy UTF-8 for legacy ANSI/Windows-1252 bytes
///   (e.g. `°C` degree signs in real VCDS `.lbl` files); block structure is
///   ASCII, so block counts are unaffected.
/// * `*.dbc` (case-insensitive) → [`crate::dbc::DbcDatabase::parse`]: file
///   count and message/signal totals for successfully parsed files.
/// * Any other file directly or indirectly under a directory component named
///   `caruspex` → `caruspex_files`; remaining files → `other_files`.
///
/// A missing or non-directory `dir` returns [`Error::Io`]. Traversal order is
/// sorted so results are deterministic.
pub fn scan_vag_dir(dir: &str) -> Result<VagSources> {
    let root = Path::new(dir);
    let mut out = VagSources {
        root: dir.to_string(),
        label_files: 0,
        labels_parsed: 0,
        label_blocks: 0,
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut VagSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut VagSources) {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("lbl") => {
            out.label_files += 1;
            let Some(text) = read_text_lossy(path) else {
                return;
            };
            if let Ok(label) = LblFile::parse(&text) {
                out.labels_parsed += 1;
                out.label_blocks += label.blocks.len();
            }
        }
        Some("dbc") => {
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
        }
        _ => {
            if under_caruspex(path) {
                out.caruspex_files += 1;
            } else {
                out.other_files += 1;
            }
        }
    }
}

fn under_caruspex(path: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case("caruspex"))
        })
    })
}

/// Deterministic JSON report for the VAG catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`VagSources::to_json`]).
pub fn vag_report_json(sources: Option<&VagSources>) -> Json {
    let total = VAG_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in VAG_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = VAG_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = VAG_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == VagTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = VAG_MODELS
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

/// Look up a manufacturer-specific Volkswagen DTC through the `vag` brand
/// chain (`automotive9::brand_manufacturers("vag")` → `Volkswagen`).
///
/// Returns `(manufacturer, description)` pairs in `Auto9Db` order; empty
/// when the code is unknown or only present for other manufacturers.
pub fn vag_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for manufacturer in crate::automotive9::brand_manufacturers("vag") {
        if let Some((name, description)) = auto9.lookup_named(manufacturer, code) {
            out.push((name.to_string(), description.to_string()));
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
                "openlaunch-oem-vag-{tag}-{}-{nanos}",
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

    const LBL_A: &str = "; VCDS Label File\n001,0,General\n001,1,Engine Speed,(G28),Range: 0...6800 RPM\n001,2,Coolant Temperature,(G62)\n002,0,Idle\n002,1,Idle Speed\nA001,0,Adaptation\nA001,1,Channel 1 value\nREDIRECT,fixture-002.LBL,ZZ\n";
    const LBL_B: &str = "003,0,Second File\n003,1,Value\n";
    const DBC_FIXTURE: &str = r#"
VERSION ""

NS_ :
    CM_
    BA_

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

    #[test]
    fn catalog_has_unique_tiers_and_all_brands() {
        assert!(VAG_MODELS.len() >= 25, "expected at least 25 model families");
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(!a.is_empty());
        assert!(!b.is_empty());
        assert_eq!(a.len(), VAG_MODELS.iter().filter(|m| m.tier == VagTier::A).count());
        assert_eq!(b.len(), VAG_MODELS.iter().filter(|m| m.tier == VagTier::B).count());
        assert_eq!(a.len() + b.len(), VAG_MODELS.len());
        // Target families are all Tier A; the brand gate requires them.
        assert!(a.len() >= 25);

        let allowed_brands = ["volkswagen", "audi", "seat", "cupra", "skoda", "porsche"];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in VAG_MODELS {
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
            let start_year: u32 = model
                .years
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or_else(|_| panic!("years should start with a year: {}", model.years));
            assert!(
                (1996..=2025).contains(&start_year),
                "year start {} out of range for {}",
                start_year,
                model.id
            );
            assert!(model.years.contains('–'), "years should be a range: {}", model.years);
            assert_eq!(model_by_id(model.id), Some(model));
            assert_eq!(model_by_id(&model.id.to_ascii_uppercase()), Some(model));
            assert_eq!(model_by_id(&format!("  {}  ", model.id)), Some(model));
            assert!(models_by_brand(model.brand).iter().any(|m| m.id == model.id));
            assert!(models_by_brand(&model.brand.to_ascii_uppercase())
                .iter()
                .any(|m| m.id == model.id));
        }
        assert_eq!(brands.len(), 6);
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("bmw").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());

        for id in [
            "volkswagen-polo",
            "volkswagen-golf",
            "volkswagen-passat",
            "volkswagen-jetta",
            "volkswagen-tiguan",
            "volkswagen-t-roc-taigo",
            "volkswagen-caddy-transporter",
            "volkswagen-id3-id5",
            "audi-a3",
            "audi-a4",
            "audi-a6",
            "audi-q2",
            "audi-q3",
            "audi-q5",
            "audi-q7",
            "skoda-fabia",
            "skoda-octavia",
            "skoda-superb",
            "skoda-kodiaq",
            "skoda-kamiq",
            "seat-ibiza",
            "seat-leon",
            "seat-ateca",
            "cupra-formentor",
            "porsche-911",
            "porsche-cayenne",
            "porsche-macan",
            "porsche-panamera",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, VagTier::A, "{id} should be Tier A");
        }
        for id in [
            "volkswagen-id7",
            "audi-q4-e-tron",
            "audi-q8-e-tron",
            "skoda-enyaq",
            "cupra-born",
            "cupra-tavascan",
            "porsche-taycan",
            "porsche-macan-ev",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, VagTier::B, "{id} should be Tier B");
        }
        assert_eq!(VagTier::A.as_str(), "A");
        assert_eq!(VagTier::B.as_str(), "B");
    }

    #[test]
    fn scan_vag_dir_aggregates_lbl_dbc_caruspex_and_other_files() {
        let tree = TempTree::new("scan");
        // Label files: valid UTF-8, uppercase extension, legacy Windows-1252
        // (° = 0xB0) and a malformed file rejected by LblFile::parse.
        tree.write("labels/fixture-001.lbl", LBL_A.as_bytes());
        tree.write("labels/nested/fixture-002.LBL", LBL_B.as_bytes());
        tree.write(
            "labels/latin1.lbl",
            b"004,0,Coolant\n004,1,Coolant Temp \xb0C\n",
        );
        tree.write("labels/bad.lbl", b"001,x,oops\n");
        // DBC files: one valid + one malformed.
        tree.write("dbc/vw_fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("dbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/vag.csv", b"brand,model\n");
        tree.write("caruspex/nested/porsche.csv", b"brand,model\n");
        // Miscellaneous files.
        tree.write("README.md", b"notes");
        tree.write("opendbc/LICENSE", b"MIT");

        let root = tree.str_path();
        let sources = scan_vag_dir(&root).unwrap();
        assert_eq!(
            sources,
            VagSources {
                root: root.clone(),
                label_files: 4,
                labels_parsed: 3,
                label_blocks: 5,
                dbc_files: 2,
                dbc_messages: 2,
                dbc_signals: 4,
                caruspex_files: 2,
                other_files: 2,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 9);
        assert_eq!(json_value.get("root").and_then(Json::as_str), Some(root.as_str()));
        assert_eq!(json_value.get("label_files").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("labels_parsed").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("label_blocks").and_then(Json::as_u32), Some(5));
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("dbc_messages").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("dbc_signals").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("caruspex_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("other_files").and_then(Json::as_u32), Some(2));

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_vag_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(empty_sources.label_files, 0);
        assert_eq!(empty_sources.labels_parsed, 0);
        assert_eq!(empty_sources.label_blocks, 0);
        assert_eq!(empty_sources.dbc_files, 0);
        assert_eq!(empty_sources.dbc_messages, 0);
        assert_eq!(empty_sources.dbc_signals, 0);
        assert_eq!(empty_sources.caruspex_files, 0);
        assert_eq!(empty_sources.other_files, 0);

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_vag_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_vag_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn vag_report_json_is_deterministic_and_carries_sources() {
        let report = vag_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(VAG_MODELS.len() as u32)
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
            assert_eq!(a, models_by_brand(brand).iter().filter(|m| m.tier == VagTier::A).count());
            assert_eq!(b, models_by_brand(brand).iter().filter(|m| m.tier == VagTier::B).count());
            assert_eq!(a + b, models);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, VAG_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        assert_eq!(
            brands[0].get("brand").and_then(Json::as_str),
            Some("volkswagen")
        );

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), VAG_MODELS.len());
        for (entry, model) in models.iter().zip(VAG_MODELS) {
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
        assert_eq!(text, json::stringify(&vag_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", VAG_MODELS.len())));

        let sources = VagSources {
            root: "data/vag".to_string(),
            label_files: 5,
            labels_parsed: 4,
            label_blocks: 9,
            dbc_files: 2,
            dbc_messages: 7,
            dbc_signals: 21,
            caruspex_files: 3,
            other_files: 1,
        };
        let with_sources = vag_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&vag_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(VAG_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/vag\",\"label_files\":5,\"labels_parsed\":4,\"label_blocks\":9,\"dbc_files\":2,\"dbc_messages\":7,\"dbc_signals\":21,\"caruspex_files\":3,\"other_files\":1}"
        ));
    }

    #[test]
    fn vag_dtc_lookup_uses_volkswagen_dictionary() {
        let db = Auto9Db::parse_json(
            "Volkswagen",
            r#"{"P0301":"VW misfire","00003":"Brake control unit"}"#,
        )
        .unwrap();
        assert_eq!(
            vag_dtc_lookup(&db, "P0301"),
            vec![("Volkswagen".to_string(), "VW misfire".to_string())]
        );
        assert_eq!(
            vag_dtc_lookup(&db, " p0301 "),
            vec![("Volkswagen".to_string(), "VW misfire".to_string())]
        );
        assert_eq!(
            vag_dtc_lookup(&db, "00003"),
            vec![("Volkswagen".to_string(), "Brake control unit".to_string())]
        );
        assert!(vag_dtc_lookup(&db, "P9999").is_empty());
        // Entries owned by another manufacturer are not returned for `vag`.
        let other = Auto9Db::parse_json("BMW", r#"{"P0301":"BMW misfire"}"#).unwrap();
        assert!(vag_dtc_lookup(&other, "P0301").is_empty());
        let empty = Auto9Db::parse_json("Volkswagen", "{}").unwrap();
        assert!(vag_dtc_lookup(&empty, "P0301").is_empty());
    }

    #[test]
    fn real_data_smoke_vag_and_auto9() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(vag_dir) = ["data/vag", "../../data/vag"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_vag_dir(vag_dir).expect("scan data/vag");
        println!(
            "oem_vag smoke: root={} label_files={} labels_parsed={} label_blocks={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} other_files={}",
            sources.root,
            sources.label_files,
            sources.labels_parsed,
            sources.label_blocks,
            sources.dbc_files,
            sources.dbc_messages,
            sources.dbc_signals,
            sources.caruspex_files,
            sources.other_files
        );
        assert!(sources.label_files > 0);
        assert!(sources.labels_parsed > 0);
        assert!(sources.dbc_files > 0);

        let mut entries: Vec<PathBuf> = std::fs::read_dir(vag_dir)
            .expect("read data/vag")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_vag_dir(&path) {
                println!(
                    "oem_vag source: {} label_files={} labels_parsed={} label_blocks={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} other_files={}",
                    entry.file_name().unwrap_or_default().to_string_lossy(),
                    counts.label_files,
                    counts.labels_parsed,
                    counts.label_blocks,
                    counts.dbc_files,
                    counts.dbc_messages,
                    counts.dbc_signals,
                    counts.caruspex_files,
                    counts.other_files
                );
            }
        }

        for (dir, part_number) in [
            (format!("{vag_dir}/vag-blocks/Labels"), "03G 906 018 DT"),
            (format!("{vag_dir}/gnits-vag-labels"), "070 906 016 DE"),
            (format!("{vag_dir}/vagdroid/labels"), "038 906 016 H"),
        ] {
            match crate::lbl::resolve_in_dir(&dir, part_number, None) {
                Ok(resolved) => println!(
                    "oem_vag sample: pn={} file={} blocks={} chain={} redirected={} title={:?}",
                    part_number,
                    resolved.file,
                    resolved.label.blocks.len(),
                    resolved.chain.len(),
                    resolved.redirected,
                    resolved.label.block(1).and_then(|block| block.title())
                ),
                Err(err) => println!("oem_vag sample: pn={} error={err:?}", part_number),
            }
        }

        let Some(auto9_dir) = ["data/automotive9", "../../data/automotive9"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let auto9 = Auto9Db::load(auto9_dir).expect("load data/automotive9");
        let vw_count = auto9.manufacturer_codes("Volkswagen");
        println!(
            "oem_vag auto9: dir={} total={} manufacturers={} Volkswagen={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            vw_count
        );
        assert_eq!(vw_count, Some(9137), "Automotive-9 Volkswagen dictionary count");
        assert_eq!(
            vag_dtc_lookup(&auto9, "P0301"),
            vec![(
                "Volkswagen".to_string(),
                "Cylinder 1 Misfire Detected".to_string()
            )]
        );
        assert!(vag_dtc_lookup(&auto9, "P99999").is_empty());
    }
}
