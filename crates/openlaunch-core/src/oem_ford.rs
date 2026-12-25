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
use crate::json::{self, Json};
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::collections::BTreeSet;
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
/// (`automotive9::brand_manufacturers` → `ford -> Ford`, `mazda -> Mazda`;
/// local Mazda JSON dictionaries are merged by `Auto9Db::load_with_local_dirs`).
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

fn read_text_lossy_ford(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn find_file_named_ford(root: &Path, filename: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in &paths {
        if path.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(filename))
        {
            return Some(path.clone());
        }
    }
    for path in &paths {
        if path.is_dir() {
            if let Some(found) = find_file_named_ford(path, filename) {
                return Some(found);
            }
        }
    }
    None
}

/// One AsBuilt block row from `data/ford/cyanlabs/asbuilt_blocks.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordAsBuiltBlock {
    pub address: String,
    pub text: String,
}

/// One CyanLabs AsBuilt module database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordAsBuiltModule {
    pub slug: String,
    pub url: String,
    pub declared_count: usize,
    pub blocks: Vec<FordAsBuiltBlock>,
}

/// Parsed CyanLabs `asbuilt_blocks.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordAsBuiltDataset {
    pub source: String,
    pub modules: Vec<FordAsBuiltModule>,
}

impl FordAsBuiltDataset {
    pub fn block_count(&self) -> usize {
        self.modules.iter().map(|m| m.blocks.len()).sum()
    }

    pub fn unique_addresses(&self) -> usize {
        let mut set = BTreeSet::new();
        for module in &self.modules {
            for block in &module.blocks {
                set.insert(block.address.as_str());
            }
        }
        set.len()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("modules".into(), Json::Number(self.modules.len() as f64)),
            ("blocks".into(), Json::Number(self.block_count() as f64)),
            (
                "unique_addresses".into(),
                Json::Number(self.unique_addresses() as f64),
            ),
        ])
    }

    pub fn find_module(&self, slug: &str) -> Option<&FordAsBuiltModule> {
        self.modules
            .iter()
            .find(|m| m.slug.eq_ignore_ascii_case(slug.trim()))
    }

    /// Case-insensitive substring search over module slug, address and text
    /// (address-only queries like `7D0-01-01` match). Limit 0 = unlimited.
    pub fn search_blocks<'a>(
        &'a self,
        query: &str,
        limit: usize,
    ) -> Vec<(&'a str, &'a FordAsBuiltBlock)> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for module in &self.modules {
            let module_hit = !q.is_empty() && module.slug.to_ascii_lowercase().contains(&q);
            for block in &module.blocks {
                if q.is_empty()
                    || module_hit
                    || block.address.to_ascii_lowercase().contains(&q)
                    || block.text.to_ascii_lowercase().contains(&q)
                {
                    out.push((module.slug.as_str(), block));
                    if limit > 0 && out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    pub fn blocks_for_address(&self, address: &str) -> Vec<(&str, &FordAsBuiltBlock)> {
        let wanted = address.trim().to_ascii_uppercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for module in &self.modules {
            for block in &module.blocks {
                if block.address.eq_ignore_ascii_case(&wanted) {
                    out.push((module.slug.as_str(), block));
                }
            }
        }
        out
    }
}

/// Parse `cyanlabs/asbuilt_blocks.json`.
pub fn parse_cyanlabs_asbuilt_blocks(text: &str) -> Result<FordAsBuiltDataset> {
    let root = json::parse(text)?;
    let items = root
        .get("modules")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("cyanlabs asbuilt: missing modules array".into()))?;
    let mut modules = Vec::new();
    for item in items {
        if item.as_object().is_none() {
            continue;
        }
        let mut blocks = Vec::new();
        for block in item
            .get("blocks")
            .and_then(Json::as_array)
            .unwrap_or(&[])
        {
            if block.as_object().is_none() {
                continue;
            }
            let address = block
                .get("address")
                .and_then(Json::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let text = block
                .get("text")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            if address.is_empty() || text.is_empty() {
                continue;
            }
            blocks.push(FordAsBuiltBlock { address, text });
        }
        let declared_count = item
            .get("block_count")
            .and_then(Json::as_f64)
            .filter(|v| *v >= 0.0)
            .map(|v| v as usize)
            .unwrap_or(blocks.len());
        modules.push(FordAsBuiltModule {
            slug: item
                .get("slug")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            url: item
                .get("url")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string(),
            declared_count,
            blocks,
        });
    }
    Ok(FordAsBuiltDataset {
        source: root
            .get("source")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        modules,
    })
}

/// Locate and parse `asbuilt_blocks.json` under `root`.
pub fn load_cyanlabs_asbuilt(root: &str) -> Result<FordAsBuiltDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let path = find_file_named_ford(base, "asbuilt_blocks.json")
        .ok_or_else(|| Error::Protocol(format!("asbuilt_blocks.json not found under {root}")))?;
    parse_cyanlabs_asbuilt_blocks(&read_text_lossy_ford(&path)?)
}

/// One Mazda DTC code from LibreTuner `codes.xml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MazdaCodeEntry {
    pub code: String,
    pub description: String,
}

impl MazdaCodeEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            (
                "description".into(),
                Json::String(self.description.clone()),
            ),
        ])
    }
}

/// Parse LibreTuner `codes.xml` (`<codes><code code="B1200">…</code>…`).
pub fn parse_mazda_codes_xml(text: &str) -> Result<Vec<MazdaCodeEntry>> {
    let root = crate::xml::parse(text)?;
    let mut out = Vec::new();
    for element in root.find_all("code") {
        let code = element.attr("code").unwrap_or("").trim();
        let description = element.text_trimmed().trim();
        if code.is_empty() || description.is_empty() {
            continue;
        }
        out.push(MazdaCodeEntry {
            code: code.to_string(),
            description: description.to_string(),
        });
    }
    if out.is_empty() {
        return Err(Error::Protocol(
            "mazda codes.xml: no <code code=...> entries found".into(),
        ));
    }
    Ok(out)
}

/// One table entry inside a LibreTuner Mazda definition JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MazdaTable {
    pub key: String,
    pub name: String,
    pub category: String,
    pub datatype: String,
    pub width: Option<usize>,
    pub height: Option<usize>,
}

/// One parsed LibreTuner Mazda definition file (`definitions/<dir>/<file>.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MazdaDefinition {
    pub path: String,
    pub id: String,
    pub name: String,
    pub tables: Vec<MazdaTable>,
    pub axes: usize,
    pub identifiers: usize,
    pub checksums: usize,
}

impl MazdaDefinition {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("path".into(), Json::String(self.path.clone())),
            ("id".into(), Json::String(self.id.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("tables".into(), Json::Number(self.tables.len() as f64)),
            ("axes".into(), Json::Number(self.axes as f64)),
            (
                "identifiers".into(),
                Json::Number(self.identifiers as f64),
            ),
            ("checksums".into(), Json::Number(self.checksums as f64)),
        ])
    }
}

fn container_len(value: Option<&Json>) -> usize {
    match value {
        Some(Json::Array(items)) => items.len(),
        Some(Json::Object(items)) => items.len(),
        _ => 0,
    }
}

/// Parse one LibreTuner Mazda definition JSON (`path` is stored verbatim).
pub fn parse_mazda_definition_json(path: &str, text: &str) -> Result<MazdaDefinition> {
    let root = json::parse(text)?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "mazda definition {path}: expected JSON object"
        )));
    }
    let mut tables = Vec::new();
    if let Some(Json::Object(entries)) = root.get("tables") {
        for (key, value) in entries {
            let name = value
                .get("name")
                .and_then(Json::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(key.as_str())
                .to_string();
            let num = |field: &str| -> Option<usize> {
                value
                    .get(field)
                    .and_then(Json::as_f64)
                    .filter(|v| *v >= 0.0)
                    .map(|v| v as usize)
            };
            tables.push(MazdaTable {
                key: key.clone(),
                name,
                category: value
                    .get("category")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                datatype: value
                    .get("datatype")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_string(),
                width: num("width"),
                height: num("height"),
            });
        }
    }
    let id = root
        .get("id")
        .and_then(Json::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(path)
        .to_string();
    let name = root
        .get("name")
        .and_then(Json::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&id)
        .to_string();
    Ok(MazdaDefinition {
        path: path.to_string(),
        id,
        name,
        tables,
        axes: container_len(root.get("axes")),
        identifiers: container_len(root.get("identifiers")),
        checksums: container_len(root.get("checksums")),
    })
}

/// Parsed Mazda LibreTuner corpus (DTC XML + definitions). `index` maps codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MazdaLibreTunerDataset {
    pub codes: Vec<MazdaCodeEntry>,
    pub definitions: Vec<MazdaDefinition>,
}

impl MazdaLibreTunerDataset {
    pub fn table_count(&self) -> usize {
        self.definitions.iter().map(|d| d.tables.len()).sum()
    }

    pub fn axis_count(&self) -> usize {
        self.definitions.iter().map(|d| d.axes).sum()
    }

    pub fn identifier_count(&self) -> usize {
        self.definitions.iter().map(|d| d.identifiers).sum()
    }

    pub fn checksum_count(&self) -> usize {
        self.definitions.iter().map(|d| d.checksums).sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("codes".into(), Json::Number(self.codes.len() as f64)),
            (
                "definitions".into(),
                Json::Number(self.definitions.len() as f64),
            ),
            ("tables".into(), Json::Number(self.table_count() as f64)),
            ("axes".into(), Json::Number(self.axis_count() as f64)),
            (
                "identifiers".into(),
                Json::Number(self.identifier_count() as f64),
            ),
            (
                "checksums".into(),
                Json::Number(self.checksum_count() as f64),
            ),
        ])
    }

    pub fn lookup_code(&self, code: &str) -> Option<&str> {
        let wanted = code.trim();
        self.codes
            .iter()
            .find(|c| c.code.eq_ignore_ascii_case(wanted))
            .map(|c| c.description.as_str())
    }

    pub fn search_codes(&self, query: &str, limit: usize) -> Vec<&MazdaCodeEntry> {
        let q = query.trim().to_ascii_lowercase();
        self.codes
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.code.to_ascii_lowercase().contains(&q)
                    || c.description.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn find_definition(&self, query: &str) -> Option<&MazdaDefinition> {
        let q = query.trim();
        self.definitions.iter().find(|d| {
            d.id.eq_ignore_ascii_case(q)
                || d.path.eq_ignore_ascii_case(q)
                || d.name.eq_ignore_ascii_case(q)
        })
    }

    pub fn definitions_in_dir(&self, dir: &str) -> Vec<&MazdaDefinition> {
        let prefix = format!("{}/", dir.trim().trim_end_matches('/'));
        self.definitions
            .iter()
            .filter(|d| d.path.starts_with(&prefix))
            .collect()
    }

    pub fn search_tables<'a>(
        &'a self,
        query: &str,
        limit: usize,
    ) -> Vec<(&'a MazdaDefinition, &'a MazdaTable)> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for definition in &self.definitions {
            let def_hit = !q.is_empty()
                && (definition.id.to_ascii_lowercase().contains(&q)
                    || definition.name.to_ascii_lowercase().contains(&q)
                    || definition.path.to_ascii_lowercase().contains(&q));
            for table in &definition.tables {
                if q.is_empty()
                    || def_hit
                    || table.key.to_ascii_lowercase().contains(&q)
                    || table.name.to_ascii_lowercase().contains(&q)
                    || table.category.to_ascii_lowercase().contains(&q)
                    || table.datatype.to_ascii_lowercase().contains(&q)
                {
                    out.push((definition, table));
                    if limit > 0 && out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}

/// Locate and parse LibreTuner Mazda resources under `root` (finds
/// `codes.xml` and its sibling `definitions/**/*.json`).
pub fn load_libretuner_mazda(root: &str) -> Result<MazdaLibreTunerDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let codes_path = find_file_named_ford(base, "codes.xml")
        .ok_or_else(|| Error::Protocol(format!("codes.xml not found under {root}")))?;
    let resources = codes_path
        .parent()
        .ok_or_else(|| Error::Protocol("codes.xml has no parent directory".into()))?;
    let codes = parse_mazda_codes_xml(&read_text_lossy_ford(&codes_path)?)?;
    let defs_dir = resources.join("definitions");
    if !defs_dir.is_dir() {
        return Err(Error::Protocol(format!(
            "definitions directory not found next to {}",
            codes_path.display()
        )));
    }
    let mut files = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                walk(&path, out)?;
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
    walk(&defs_dir, &mut files)?;
    let mut definitions = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&defs_dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = read_text_lossy_ford(&path)?;
        definitions.push(parse_mazda_definition_json(&rel, &text)?);
    }
    Ok(MazdaLibreTunerDataset {
        codes,
        definitions,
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
        // Mazda is now mapped to its own `Mazda` dictionary; lookup returns
        // Mazda rows without attributing them to Ford.
        assert_eq!(
            crate::automotive9::brand_manufacturers("mazda"),
            vec!["Mazda"]
        );
        assert!(ford_dtc_lookup(&db, "P1309").is_empty());
        let mut both = db.clone();
        both.merge(
            &Auto9Db::parse_json("Mazda", r#"{"P1309":"Mazda misfire"}"#).unwrap(),
        );
        assert_eq!(
            ford_dtc_lookup(&both, "P1309"),
            vec![("Mazda".to_string(), "Mazda misfire".to_string())]
        );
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

    #[test]
    fn cyanlabs_asbuilt_parser_and_search() {
        let parsed = parse_cyanlabs_asbuilt_blocks(
            r#"{"source":"https://cyanlabs.net/asbuilt-db/","modules":[
              {"slug":"sync-4","url":"https://cyanlabs.net/x/","block_count":2,"blocks":[
                {"address":"7D0-01-01","text":"7D0-01-01 * xxx-xxxx-xx-- Lo"},
                {"address":"7D0-01-02","text":"7D0-01-02: Values 0=Disabled, 1=Enabled"}]},
              {"slug":"empty","url":"","block_count":0,"blocks":[]}]}"#,
        )
        .unwrap();
        assert_eq!(parsed.modules.len(), 2);
        assert_eq!(parsed.block_count(), 2);
        assert_eq!(parsed.unique_addresses(), 2);
        assert_eq!(parsed.find_module("SYNC-4").unwrap().declared_count, 2);
        assert_eq!(parsed.search_blocks("7d0-01-01", 0).len(), 1);
        assert_eq!(parsed.search_blocks("enabled", 0).len(), 1);
        assert_eq!(parsed.search_blocks("", 1).len(), 1);
        assert_eq!(parsed.blocks_for_address("7d0-01-02").len(), 1);
        assert!(parsed.blocks_for_address("").is_empty());
        assert_eq!(parsed.summary_json().get("modules").and_then(Json::as_u32), Some(2));
        assert!(parse_cyanlabs_asbuilt_blocks("{}").is_err());
        assert!(parse_cyanlabs_asbuilt_blocks("{bad").is_err());

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ford-cyanlabs-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("cyanlabs")).unwrap();
        std::fs::write(
            tmp.join("cyanlabs").join("asbuilt_blocks.json"),
            r#"{"source":"fixture","modules":[{"slug":"m1","url":"","block_count":1,"blocks":[{"address":"720-01-01","text":"720-01-01: Value"}]}]}"#,
        )
        .unwrap();
        let loaded = load_cyanlabs_asbuilt(&tmp.to_string_lossy()).unwrap();
        assert_eq!(loaded.modules.len(), 1);
        assert_eq!(loaded.block_count(), 1);
        assert!(load_cyanlabs_asbuilt("/no-such-cyanlabs-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/ford", "../../data/ford"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_cyanlabs_asbuilt(base).unwrap();
            assert_eq!(data.source, "https://cyanlabs.net/asbuilt-db/");
            assert_eq!(data.modules.len(), 55);
            assert_eq!(data.block_count(), 8214);
            assert_eq!(data.unique_addresses(), 333);
            assert!(data
                .modules
                .iter()
                .all(|m| m.declared_count == m.blocks.len()));
            assert!(data.modules.iter().all(|m| m
                .blocks
                .iter()
                .all(|b| b.address.len() == 9 && b.address.as_bytes()[3] == b'-')));
            let sync4 = data.find_module("sync-4-apim-database-2024").unwrap();
            assert_eq!(sync4.blocks.len(), 432);
            assert!(!data.blocks_for_address("7D0-01-01").is_empty());
            assert_eq!(data.search_blocks("7D0-01-01", 1).len(), 1);
            assert!(!data.search_blocks("SDSP", 1).is_empty());
            eprintln!(
                "cyanlabs asbuilt smoke: modules={} blocks={} unique_addresses={}",
                data.modules.len(),
                data.block_count(),
                data.unique_addresses()
            );
            break;
        }
    }

    #[test]
    fn mazda_libretuner_codes_and_definitions_parser() {
        let codes = parse_mazda_codes_xml(
            r#"<codes><code code="B1200">Climate Control Pushbutton Circuit Failure</code><code code="P0BDC">Inverter &amp; Sensor</code></codes>"#,
        )
        .unwrap();
        assert_eq!(codes.len(), 2);
        assert_eq!(codes[0].code, "B1200");
        assert_eq!(codes[1].description, "Inverter & Sensor");
        assert!(parse_mazda_codes_xml("<codes></codes>").is_err());
        assert!(parse_mazda_codes_xml("<codes>").is_err());

        let def = parse_mazda_definition_json(
            "mx5_nc/L831ED.json",
            r#"{"id":"L831ED","name":"L831ED","axes":{"a1":1,"a2":2},
               "identifiers":[{"data":"L831ED","offset":1}],
               "tables":{
                 "APP to Throttle Duty Desired - Max_18_1":{"name":"APP to Throttle Duty Desired - Max",
                   "category":"Data Integrity","datatype":"float","width":18,"height":1},
                 "plain":{}}}"#,
        )
        .unwrap();
        assert_eq!(def.id, "L831ED");
        assert_eq!(def.tables.len(), 2);
        assert_eq!(def.tables[0].name, "APP to Throttle Duty Desired - Max");
        assert_eq!(def.tables[0].width, Some(18));
        assert_eq!(def.tables[1].name, "plain");
        assert_eq!(def.axes, 2);
        assert_eq!(def.identifiers, 1);
        assert_eq!(def.checksums, 0);
        assert!(parse_mazda_definition_json("bad.json", "[]").is_err());

        let dataset = MazdaLibreTunerDataset {
            codes,
            definitions: vec![def],
        };
        assert_eq!(dataset.lookup_code("b1200"), Some("Climate Control Pushbutton Circuit Failure"));
        assert_eq!(dataset.search_codes("inverter", 0).len(), 1);
        assert_eq!(dataset.search_tables("throttle", 0).len(), 1);
        assert_eq!(dataset.find_definition("L831ED").unwrap().axes, 2);
        assert_eq!(dataset.definitions_in_dir("mx5_nc").len(), 1);
        assert_eq!(dataset.table_count(), 2);
        assert_eq!(dataset.axis_count(), 2);

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ford-mazda-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let res = tmp.join("ui").join("resources");
        std::fs::create_dir_all(res.join("definitions").join("mx5_nc")).unwrap();
        std::fs::write(
            res.join("codes.xml"),
            r#"<codes><code code="B1200">Circuit failure</code></codes>"#,
        )
        .unwrap();
        std::fs::write(
            res.join("definitions").join("mx5_nc").join("L831ED.json"),
            r#"{"id":"L831ED","name":"L831ED","tables":{"t1":{"name":"Table One"}}}"#,
        )
        .unwrap();
        let loaded = load_libretuner_mazda(&tmp.to_string_lossy()).unwrap();
        assert_eq!(loaded.codes.len(), 1);
        assert_eq!(loaded.definitions.len(), 1);
        assert_eq!(loaded.definitions[0].path, "mx5_nc/L831ED.json");
        assert_eq!(loaded.table_count(), 1);
        assert!(load_libretuner_mazda("/no-such-libretuner-dir").is_err());
        let _ = std::fs::remove_dir_all(&tmp);

        for base in ["data/ford", "../../data/ford"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_libretuner_mazda(base).unwrap();
            assert_eq!(data.codes.len(), 6665);
            assert_eq!(data.definitions.len(), 50);
            assert_eq!(data.table_count(), 44867);
            assert_eq!(data.axis_count(), 26210);
            assert_eq!(data.identifier_count(), 48);
            assert_eq!(data.checksum_count(), 1);
            assert_eq!(data.definitions_in_dir("mx5_nc").len(), 48);
            assert_eq!(data.definitions_in_dir("mazdaspeed6").len(), 2);
            assert_eq!(
                data.lookup_code("B1200"),
                Some("Climate Control Pushbutton Circuit Failure")
            );
            assert!(data.lookup_code("B1200").is_some());
            assert!(data.search_codes("B1200", 0).len() == 1);
            let l831 = data.find_definition("L831ED").unwrap();
            assert_eq!(l831.tables.len(), 870);
            assert_eq!(l831.axes, 516);
            assert_eq!(l831.identifiers, 1);
            assert!(data.find_definition("mx5_nc/main.json").is_some());
            assert_eq!(data.search_tables("Throttle Duty Desired", 1).len(), 1);
            assert!(data.search_tables("Throttle Duty Desired", 0).len() >= 14);
            assert_eq!(data.search_tables("", 1).len(), 1);
            eprintln!(
                "libretuner mazda smoke: codes={} definitions={} tables={} axes={} identifiers={}",
                data.codes.len(),
                data.definitions.len(),
                data.table_count(),
                data.axis_count(),
                data.identifier_count()
            );
            break;
        }
    }
}
