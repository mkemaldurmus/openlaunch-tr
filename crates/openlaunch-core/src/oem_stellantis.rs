//! Fiat / Stellantis OEM depth module (WP4 brand #3).
//!
//! Descriptive model-family catalog for the Stellantis group (Fiat, Alfa
//! Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS,
//! Opel, Vauxhall; PLAN §10.3 priority #3) plus a deterministic scanner for
//! the local-only Stellantis source corpus under `data/stellantis/` (opendbc
//! `.dbc` databases, Caruspex CSV exports, OBDb signalsets and small DTC JSON
//! collections). The catalog is metadata only: it contains no CAN IDs, DIDs,
//! DTCs or routines. No data is embedded; everything is read at runtime from
//! the local directory passed to [`scan_stellantis_dir`].
//!
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`stellantis_dtc_lookup`] (`Auto9Db::lookup_named`), using the existing
//! `automotive9::brand_manufacturers` corporate mapping: `fiat` →
//! `Fiat`, `AlfaRomeo`, `Chrysler`; `alfa-romeo` → `AlfaRomeo`;
//! `chrysler`/`jeep`/`dodge`/`ram` → `Chrysler`; `opel`/`vauxhall` → `GM`.
//! Peugeot/Citroën/DS have no Automotive-9 dictionary yet (local data has no
//! such manufacturer files), so they contribute no entries.
//!
//! The existing PSA seed-key transform (`seedkey.rs` + `psa_keys.inc`) is
//! independent of this module; see `docs/gaps_stellantis.md`.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::json::{self, Json};
use crate::obdb::ObdbFile;
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / new EV / regional families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StellantisTier {
    A,
    B,
}

impl StellantisTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            StellantisTier::A => "A",
            StellantisTier::B => "B",
        }
    }
}

/// One Fiat / Stellantis Group model family (descriptive metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StellantisModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub tier: StellantisTier,
}

/// Fiat / Stellantis Group model families for the Turkey-market priority
/// list (PLAN §10.3).
///
/// Brands use the canonical ids `fiat`, `alfa-romeo`, `lancia`, `jeep`,
/// `chrysler`, `dodge`, `ram`, `maserati`, `peugeot`, `citroen`, `ds`,
/// `opel`, `vauxhall`; ids are unique lowercase-kebab. Tier A covers the
/// PLAN §10.3 target families, Tier B covers niche/new EV/regional families.
/// Platform strings are descriptive only. Entries are grouped by brand in
/// first-appearance order (used by [`stellantis_report_json`]).
pub static STELLANTIS_MODELS: &[StellantisModel] = &[
    // Fiat
    StellantisModel {
        id: "fiat-egea-tipo",
        brand: "fiat",
        model: "Egea / Tipo",
        years: "2015–2025",
        platform: "SCCS / Firefly",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-linea",
        brand: "fiat",
        model: "Linea",
        years: "2007–2018",
        platform: "SCCS",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-punto",
        brand: "fiat",
        model: "Punto (Grande Punto / Evo)",
        years: "2005–2018",
        platform: "SCCS (Fiat Small)",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-doblo",
        brand: "fiat",
        model: "Doblò",
        years: "2000–2025",
        platform: "Fiat Small / Small Wide",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-fiorino",
        brand: "fiat",
        model: "Fiorino",
        years: "2007–2025",
        platform: "Fiat Small",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-500-panda",
        brand: "fiat",
        model: "500 / Panda",
        years: "2007–2025",
        platform: "Fiat Mini (SUSW)",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "fiat-600e",
        brand: "fiat",
        model: "600e",
        years: "2023–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    // Alfa Romeo
    StellantisModel {
        id: "alfa-romeo-giulietta",
        brand: "alfa-romeo",
        model: "Giulietta",
        years: "2010–2020",
        platform: "FCA Compact",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "alfa-romeo-giulia",
        brand: "alfa-romeo",
        model: "Giulia",
        years: "2016–2025",
        platform: "GIULIA",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "alfa-romeo-stelvio",
        brand: "alfa-romeo",
        model: "Stelvio",
        years: "2017–2025",
        platform: "GIULIA",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "alfa-romeo-tonale",
        brand: "alfa-romeo",
        model: "Tonale",
        years: "2022–2025",
        platform: "Small Wide 4x4",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "alfa-romeo-junior",
        brand: "alfa-romeo",
        model: "Junior",
        years: "2024–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    // Lancia
    StellantisModel {
        id: "lancia-ypsilon",
        brand: "lancia",
        model: "Ypsilon",
        years: "2011–2025+",
        platform: "Fiat Mini / CMP",
        tier: StellantisTier::B,
    },
    // Jeep
    StellantisModel {
        id: "jeep-renegade",
        brand: "jeep",
        model: "Renegade",
        years: "2014–2025",
        platform: "Small Wide 4x4",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "jeep-compass",
        brand: "jeep",
        model: "Compass",
        years: "2007–2025",
        platform: "Small Wide 4x4",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "jeep-avenger",
        brand: "jeep",
        model: "Avenger",
        years: "2022–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "jeep-grand-cherokee",
        brand: "jeep",
        model: "Grand Cherokee",
        years: "2010–2025+",
        platform: "FCA US Wide",
        tier: StellantisTier::B,
    },
    // Chrysler
    StellantisModel {
        id: "chrysler-pacifica",
        brand: "chrysler",
        model: "Pacifica",
        years: "2016–2025",
        platform: "FCA US Wide",
        tier: StellantisTier::B,
    },
    // Dodge
    StellantisModel {
        id: "dodge-charger",
        brand: "dodge",
        model: "Charger",
        years: "2011–2023",
        platform: "FCA US Wide",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "dodge-hornet",
        brand: "dodge",
        model: "Hornet",
        years: "2023–2025+",
        platform: "Small Wide 4x4",
        tier: StellantisTier::B,
    },
    // RAM
    StellantisModel {
        id: "ram-1500",
        brand: "ram",
        model: "1500",
        years: "2018–2025+",
        platform: "FCA US Wide",
        tier: StellantisTier::B,
    },
    // Maserati
    StellantisModel {
        id: "maserati-ghibli",
        brand: "maserati",
        model: "Ghibli",
        years: "2013–2025",
        platform: "Maserati M156/M157",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "maserati-grecale",
        brand: "maserati",
        model: "Grecale",
        years: "2022–2025+",
        platform: "Giorgio",
        tier: StellantisTier::B,
    },
    // Peugeot
    StellantisModel {
        id: "peugeot-206",
        brand: "peugeot",
        model: "206",
        years: "1998–2012",
        platform: "PF1",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-207",
        brand: "peugeot",
        model: "207",
        years: "2006–2014",
        platform: "PF1",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-208",
        brand: "peugeot",
        model: "208",
        years: "2012–2025",
        platform: "PF1 / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-301",
        brand: "peugeot",
        model: "301",
        years: "2012–2025",
        platform: "PF1 / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-308",
        brand: "peugeot",
        model: "308",
        years: "2007–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-2008",
        brand: "peugeot",
        model: "2008",
        years: "2013–2025",
        platform: "PF1 / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-3008",
        brand: "peugeot",
        model: "3008",
        years: "2009–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-5008",
        brand: "peugeot",
        model: "5008",
        years: "2009–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-partner-rifter",
        brand: "peugeot",
        model: "Partner / Rifter",
        years: "2008–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "peugeot-e-208",
        brand: "peugeot",
        model: "e-208",
        years: "2019–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "peugeot-e-2008",
        brand: "peugeot",
        model: "e-2008",
        years: "2019–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    // Citroën
    StellantisModel {
        id: "citroen-c3",
        brand: "citroen",
        model: "C3",
        years: "2002–2025",
        platform: "PF1 / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "citroen-c4",
        brand: "citroen",
        model: "C4",
        years: "2004–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "citroen-c5",
        brand: "citroen",
        model: "C5 / C5 X",
        years: "2001–2025",
        platform: "PF2 / PF3 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "citroen-c-elysee",
        brand: "citroen",
        model: "C-Elysée",
        years: "2012–2025",
        platform: "PF1 / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "citroen-berlingo",
        brand: "citroen",
        model: "Berlingo",
        years: "2002–2025",
        platform: "PF2 / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "citroen-e-c3",
        brand: "citroen",
        model: "ë-C3",
        years: "2023–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "citroen-e-c4",
        brand: "citroen",
        model: "ë-C4",
        years: "2021–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    // DS
    StellantisModel {
        id: "ds-3",
        brand: "ds",
        model: "DS 3",
        years: "2019–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "ds-7",
        brand: "ds",
        model: "DS 7",
        years: "2017–2025+",
        platform: "EMP2",
        tier: StellantisTier::B,
    },
    // Opel
    StellantisModel {
        id: "opel-corsa",
        brand: "opel",
        model: "Corsa (D / E / F)",
        years: "2006–2025",
        platform: "Gamma / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "opel-astra",
        brand: "opel",
        model: "Astra (H / J / K / L)",
        years: "2004–2025",
        platform: "Delta / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "opel-insignia",
        brand: "opel",
        model: "Insignia (A / B)",
        years: "2008–2022",
        platform: "Epsilon II / EMP2",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "opel-mokka",
        brand: "opel",
        model: "Mokka (A / B)",
        years: "2012–2025",
        platform: "Gamma / CMP",
        tier: StellantisTier::A,
    },
    StellantisModel {
        id: "opel-corsa-e",
        brand: "opel",
        model: "Corsa-e",
        years: "2019–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    StellantisModel {
        id: "opel-mokka-e",
        brand: "opel",
        model: "Mokka-e",
        years: "2020–2025+",
        platform: "CMP",
        tier: StellantisTier::B,
    },
    // Vauxhall
    StellantisModel {
        id: "vauxhall-astra",
        brand: "vauxhall",
        model: "Astra",
        years: "2004–2025",
        platform: "Delta / EMP2",
        tier: StellantisTier::B,
    },
];

/// Tier A (mainstream / Turkey-market priority) model families.
pub fn tier_a_models() -> Vec<&'static StellantisModel> {
    STELLANTIS_MODELS
        .iter()
        .filter(|model| model.tier == StellantisTier::A)
        .collect()
}

/// Tier B (niche / new EV / regional) model families.
pub fn tier_b_models() -> Vec<&'static StellantisModel> {
    STELLANTIS_MODELS
        .iter()
        .filter(|model| model.tier == StellantisTier::B)
        .collect()
}

/// All model families of one brand (case-insensitive, trimmed), in catalog
/// order. Unknown brands yield an empty list.
pub fn models_by_brand(brand: &str) -> Vec<&'static StellantisModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    STELLANTIS_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Find a model family by its unique id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static StellantisModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    STELLANTIS_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Summary of one PyPSADiag PSA ECU JSON configuration file
/// (`data/stellantis/psa-ecu/pypsadiag/json/**/*.json`).
///
/// Metadata only: `tx_id`/`rx_id` are preserved as strings from the file;
/// no CAN requests are synthesized or sent. `zones` counts object-valued
/// entries under `"zones"`; `fields` counts direct field objects inside each
/// zone (dict entries that look like field definitions: `name`/`byte`/`mask`/
/// `type`/`bit`/`bits`, excluding zone metadata keys) plus `params` array
/// items; `keys` keeps valid 4-hex-digit application keys (placeholder values
/// such as `****` are ignored).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaEcuSummary {
    pub file: String,
    pub name: String,
    pub protocol: String,
    pub tx_id: String,
    pub rx_id: String,
    pub key_type: String,
    pub keys: Vec<String>,
    pub tabs: usize,
    pub zones: usize,
    pub fields: usize,
    pub coding: bool,
    pub errors: bool,
    pub has_dtc_lookup: bool,
}

impl PsaEcuSummary {
    /// Deterministic JSON object for this summary.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".to_string(), Json::String(self.file.clone())),
            ("name".to_string(), Json::String(self.name.clone())),
            ("protocol".to_string(), Json::String(self.protocol.clone())),
            ("tx_id".to_string(), Json::String(self.tx_id.clone())),
            ("rx_id".to_string(), Json::String(self.rx_id.clone())),
            ("key_type".to_string(), Json::String(self.key_type.clone())),
            (
                "keys".to_string(),
                Json::Array(
                    self.keys
                        .iter()
                        .map(|key| Json::String(key.clone()))
                        .collect(),
                ),
            ),
            ("tabs".to_string(), Json::Number(self.tabs as f64)),
            ("zones".to_string(), Json::Number(self.zones as f64)),
            ("fields".to_string(), Json::Number(self.fields as f64)),
            ("coding".to_string(), Json::Bool(self.coding)),
            ("errors".to_string(), Json::Bool(self.errors)),
            (
                "has_dtc_lookup".to_string(),
                Json::Bool(self.has_dtc_lookup),
            ),
        ])
    }
}

fn psa_json_text(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => {
            if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Some(Json::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn psa_json_flag(value: Option<&Json>) -> bool {
    match value {
        Some(Json::Bool(b)) => *b,
        Some(Json::String(s)) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes"
        ),
        Some(Json::Number(n)) => *n != 0.0,
        _ => false,
    }
}

fn psa_hex_key(raw: &str) -> Option<String> {
    let key = raw.trim().to_ascii_uppercase();
    if key.len() == 4 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(key)
    } else {
        None
    }
}

fn psa_json_len(value: Option<&Json>) -> usize {
    match value {
        Some(Json::Object(entries)) => entries.len(),
        Some(Json::Array(items)) => items.len(),
        _ => 0,
    }
}

const PSA_ZONE_META_KEYS: &[&str] = &[
    "id",
    "name",
    "tab",
    "type",
    "form_type",
    "tooltip",
    "read_only",
    "byte",
    "bit",
    "mask",
    "available_logic",
    "length",
    "offset",
    "bytes",
    "encoding",
    "unit",
    "comment",
    "description",
    "min",
    "max",
    "scale",
    "factor",
    "choices",
    "values",
];

/// Parse one PyPSADiag PSA ECU JSON document into a [`PsaEcuSummary`].
///
/// Requires a JSON object root with a `"zones"` object; malformed JSON or a
/// missing `"zones"` object returns `Error::Protocol`. Tolerant of missing
/// optional metadata (`name`, `protocol`, `tx_id`, `rx_id`, `key_type`,
/// `keys`, `tabs`, `coding`, `errors`, `dtc_lookup`).
pub fn parse_psa_ecu_json(text: &str) -> Result<PsaEcuSummary> {
    let root = crate::json::parse(text)?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::Protocol("psa ecu json: root must be an object".into()))?;
    let _ = object;
    let zones_entries = root
        .get("zones")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol("psa ecu json: missing zones object".into()))?;

    let mut zones = 0usize;
    let mut fields = 0usize;
    for (_, zone) in zones_entries {
        let Some(zone_object) = zone.as_object() else {
            continue;
        };
        zones += 1;
        for (key, value) in zone_object {
            if key == "params" {
                if let Some(items) = value.as_array() {
                    fields += items.len();
                }
                continue;
            }
            if PSA_ZONE_META_KEYS.contains(&key.as_str()) {
                continue;
            }
            if let Some(field_object) = value.as_object() {
                if field_object.iter().any(|(k, _)| {
                    matches!(k.as_str(), "name" | "byte" | "mask" | "type" | "bit" | "bits")
                }) {
                    fields += 1;
                }
            }
        }
    }

    let keys_value = root.get("keys");
    let mut keys = Vec::new();
    match keys_value {
        Some(Json::Object(entries)) => {
            for (_, value) in entries {
                if let Some(raw) = value.as_str() {
                    if let Some(key) = psa_hex_key(raw) {
                        keys.push(key);
                    }
                }
            }
        }
        Some(Json::String(raw)) => {
            if let Some(key) = psa_hex_key(raw) {
                keys.push(key);
            }
        }
        Some(Json::Array(items)) => {
            for value in items {
                if let Some(raw) = value.as_str() {
                    if let Some(key) = psa_hex_key(raw) {
                        keys.push(key);
                    }
                }
            }
        }
        _ => {}
    }

    let has_dtc_lookup = root
        .get("dtc_lookup")
        .and_then(Json::as_str)
        .is_some_and(|value| !value.trim().is_empty());

    Ok(PsaEcuSummary {
        file: String::new(),
        name: psa_json_text(root.get("name")),
        protocol: psa_json_text(root.get("protocol")),
        tx_id: psa_json_text(root.get("tx_id")),
        rx_id: psa_json_text(root.get("rx_id")),
        key_type: psa_json_text(root.get("key_type")),
        keys,
        tabs: psa_json_len(root.get("tabs")),
        zones,
        fields,
        coding: psa_json_flag(root.get("coding")),
        errors: psa_json_flag(root.get("errors")),
        has_dtc_lookup,
    })
}

/// Recursively collect and parse every `.json` file under a directory
/// component named `psa-ecu`, sorted by relative path. Malformed files are
/// skipped (use [`scan_stellantis_dir`] for counts). A missing/non-directory
/// `dir` returns `Error::Io`.
pub fn psa_ecu_summaries(dir: &str) -> Result<Vec<PsaEcuSummary>> {
    let root = Path::new(dir);
    let mut paths = Vec::new();
    collect_psa_ecu_json(root, &mut paths)?;
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let Some(text) = read_text_lossy(&path) else {
            continue;
        };
        if let Ok(mut summary) = parse_psa_ecu_json(&text) {
            summary.file = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(summary);
        }
    }
    Ok(out)
}

fn collect_psa_ecu_json(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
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
            collect_psa_ecu_json(&path, out)?;
        } else if file_type.is_file() {
            let is_json = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
            if is_json && under_component(&path, "psa-ecu") {
                out.push(path);
            }
        } else if file_type.is_symlink() {
            if let Ok(target) = std::fs::metadata(&path) {
                if target.is_file() {
                    let is_json = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
                    if is_json && under_component(&path, "psa-ecu") {
                        out.push(path);
                    }
                }
            }
        }
    }
    Ok(())
}

fn json_localized_text(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(text)) => text.clone(),
        Some(Json::Object(_)) => value
            .and_then(|v| v.get("en"))
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

/// One Chrysler Pacifica (RU, 2021) module entry from `pacifica.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacificaModule {
    pub name: String,
    pub ecu: String,
    pub years: String,
    pub request: String,
    pub response: String,
}

/// One DID-group entry (PID or routine name) from `pacifica.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PacificaEntry {
    pub module: String,
    pub kind: String,
    pub name: String,
    pub unit: String,
}

/// Parsed `data/stellantis/fca-ecu/pacifica-obd/pacifica.json` dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct PacificaDataset {
    pub platform: String,
    pub modules: Vec<PacificaModule>,
    pub did_groups: Vec<(String, usize)>,
    pub entries: Vec<PacificaEntry>,
    pub pids: usize,
    pub routines: usize,
    pub adaptation_entries: usize,
    pub dtc_text: std::collections::BTreeMap<String, String>,
    pub seed_key_note: Option<String>,
}

impl PacificaDataset {
    /// Case-insensitive lookup in the 4-hex `dtc_text` map.
    pub fn dtc_lookup(&self, code: &str) -> Option<&str> {
        let key = code.trim().trim_matches('"').to_ascii_uppercase();
        self.dtc_text.get(&key).map(String::as_str)
    }

    /// Case-insensitive substring filter over module/kind/name/unit.
    pub fn search_entries(&self, filter: &str) -> Vec<&PacificaEntry> {
        let needle = filter.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || entry.module.to_ascii_lowercase().contains(&needle)
                    || entry.kind.to_ascii_lowercase().contains(&needle)
                    || entry.name.to_ascii_lowercase().contains(&needle)
                    || entry.unit.to_ascii_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("platform".into(), Json::String(self.platform.clone())),
            ("modules".into(), Json::Number(self.modules.len() as f64)),
            ("did_groups".into(), Json::Number(self.did_groups.len() as f64)),
            ("did_entries".into(), Json::Number(self.entries.len() as f64)),
            ("pids".into(), Json::Number(self.pids as f64)),
            ("routines".into(), Json::Number(self.routines as f64)),
            (
                "adaptation_entries".into(),
                Json::Number(self.adaptation_entries as f64),
            ),
            (
                "dtc_text".into(),
                Json::Number(self.dtc_text.len() as f64),
            ),
            (
                "has_seed_key_note".into(),
                Json::Bool(self.seed_key_note.is_some()),
            ),
        ])
    }
}

/// Parse one Pacifica OBD dataset JSON (`schema`, `platform`, `modules`,
/// `dids`, `adaptations`, `dtc_text`, `seed_key`). Requires an object root
/// with `modules` array and `dids` object; other sections are tolerant.
pub fn parse_pacifica_json(text: &str) -> Result<PacificaDataset> {
    let root = crate::json::parse(text)?;
    let modules_value = root
        .get("modules")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("pacifica json: missing modules array".into()))?;
    let mut modules = Vec::new();
    for item in modules_value {
        if item.as_object().is_none() {
            continue;
        }
        modules.push(PacificaModule {
            name: item.get("name").and_then(Json::as_str).unwrap_or("").to_string(),
            ecu: item.get("ecu").and_then(Json::as_str).unwrap_or("").to_string(),
            years: item.get("years").and_then(Json::as_str).unwrap_or("").to_string(),
            request: item.get("request").and_then(Json::as_str).unwrap_or("").to_string(),
            response: item.get("response").and_then(Json::as_str).unwrap_or("").to_string(),
        });
    }
    let dids_value = root
        .get("dids")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol("pacifica json: missing dids object".into()))?;
    let mut did_groups = Vec::new();
    let mut entries = Vec::new();
    let mut pids = 0usize;
    let mut routines = 0usize;
    for (module, list) in dids_value {
        let items = list.as_array().unwrap_or(&[]);
        did_groups.push((module.clone(), items.len()));
        for item in items {
            if item.as_object().is_none() {
                continue;
            }
            let kind = item.get("kind").and_then(Json::as_str).unwrap_or("").to_string();
            if kind == "pid" {
                pids += 1;
            } else if kind == "routine" {
                routines += 1;
            }
            entries.push(PacificaEntry {
                module: module.clone(),
                kind,
                name: item.get("name").and_then(Json::as_str).unwrap_or("").to_string(),
                unit: item.get("unit").and_then(Json::as_str).unwrap_or("").to_string(),
            });
        }
    }
    let adaptation_entries = root
        .get("adaptations")
        .and_then(Json::as_object)
        .map(|map| {
            map.iter()
                .map(|(_, list)| list.as_array().map(|a| a.len()).unwrap_or(0))
                .sum::<usize>()
        })
        .unwrap_or(0);
    let mut dtc_text = std::collections::BTreeMap::new();
    if let Some(map) = root.get("dtc_text").and_then(Json::as_object) {
        for (code, description) in map {
            if let Some(text) = description.as_str() {
                dtc_text.insert(code.trim().to_ascii_uppercase(), text.to_string());
            }
        }
    }
    let seed_key_note = root
        .get("seed_key")
        .and_then(|value| value.get("note"))
        .and_then(Json::as_str)
        .map(str::to_string);
    Ok(PacificaDataset {
        platform: root.get("platform").and_then(Json::as_str).unwrap_or("").to_string(),
        modules,
        did_groups,
        entries,
        pids,
        routines,
        adaptation_entries,
        dtc_text,
        seed_key_note,
    })
}

/// One ECU entry from `stellantis-ecmp.json` (e-CMP EV platform).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcmpEcu {
    pub id: String,
    pub name: String,
    pub request: String,
    pub response: String,
    pub did_count: usize,
}

/// One DID definition from an e-CMP ECU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcmpDid {
    pub ecu: String,
    pub did: String,
    pub name: String,
    pub unit: String,
    pub expression: String,
}

/// One live polling definition (`live` map) from `stellantis-ecmp.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcmpLive {
    pub key: String,
    pub ecu: String,
    pub did: String,
}

/// Parsed `data/stellantis/ev-ecu/esco-ev-obd/stellantis-ecmp.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct EcmpDataset {
    pub ecus: Vec<EcmpEcu>,
    pub dids: Vec<EcmpDid>,
    pub live: Vec<EcmpLive>,
    pub blocks: usize,
}

impl EcmpDataset {
    pub fn live_did(&self, key: &str) -> Option<&EcmpLive> {
        self.live.iter().find(|entry| entry.key.eq_ignore_ascii_case(key))
    }

    /// Find a DID definition by `0xD410` / `D410` style string.
    pub fn find_did(&self, did: &str) -> Option<&EcmpDid> {
        let needle = did.trim().to_ascii_uppercase();
        self.dids.iter().find(|entry| entry.did.to_ascii_uppercase() == needle)
    }

    pub fn search_dids(&self, filter: &str) -> Vec<&EcmpDid> {
        let needle = filter.trim().to_ascii_lowercase();
        self.dids
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || entry.ecu.to_ascii_lowercase().contains(&needle)
                    || entry.did.to_ascii_lowercase().contains(&needle)
                    || entry.name.to_ascii_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("ecus".into(), Json::Number(self.ecus.len() as f64)),
            ("dids".into(), Json::Number(self.dids.len() as f64)),
            ("live".into(), Json::Number(self.live.len() as f64)),
            ("blocks".into(), Json::Number(self.blocks as f64)),
        ])
    }
}

/// Parse `stellantis-ecmp.json` (schema 2, e-CMP EV platform). Requires an
/// object root with an `ecus` array; `live`/`blocks` are tolerant.
pub fn parse_ecmp_json(text: &str) -> Result<EcmpDataset> {
    let root = crate::json::parse(text)?;
    let ecus_value = root
        .get("ecus")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("ecmp json: missing ecus array".into()))?;
    let mut ecus = Vec::new();
    let mut dids = Vec::new();
    for ecu in ecus_value {
        if ecu.as_object().is_none() {
            continue;
        }
        let id = ecu.get("id").and_then(Json::as_str).unwrap_or("").to_string();
        let ecu_dids: Vec<Json> = ecu
            .get("dids")
            .and_then(Json::as_array)
            .map(|a| a.to_vec())
            .unwrap_or_default();
        ecus.push(EcmpEcu {
            id: id.clone(),
            name: json_localized_text(ecu.get("name")),
            request: ecu.get("request").and_then(Json::as_str).unwrap_or("").to_string(),
            response: ecu.get("response").and_then(Json::as_str).unwrap_or("").to_string(),
            did_count: ecu_dids.len(),
        });
        for did in &ecu_dids {
            if did.as_object().is_none() {
                continue;
            }
            dids.push(EcmpDid {
                ecu: id.clone(),
                did: did.get("did").and_then(Json::as_str).unwrap_or("").to_string(),
                name: json_localized_text(did.get("name")),
                unit: did.get("unit").and_then(Json::as_str).unwrap_or("").to_string(),
                expression: did.get("expression").and_then(Json::as_str).unwrap_or("").to_string(),
            });
        }
    }
    let mut live = Vec::new();
    if let Some(map) = root.get("live").and_then(Json::as_object) {
        for (key, value) in map {
            live.push(EcmpLive {
                key: key.clone(),
                ecu: value.get("ecu").and_then(Json::as_str).unwrap_or("").to_string(),
                did: value.get("did").and_then(Json::as_str).unwrap_or("").to_string(),
            });
        }
    }
    let blocks = root.get("blocks").and_then(Json::as_array).map(|a| a.len()).unwrap_or(0);
    Ok(EcmpDataset {
        ecus,
        dids,
        live,
        blocks,
    })
}

fn find_named_json_file(root: &Path, filename: &str) -> Result<PathBuf> {
    if root.is_file() {
        return Ok(root.to_path_buf());
    }
    let entries = std::fs::read_dir(root)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", root.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", root.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in &paths {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            continue;
        };
        if meta.is_dir() {
            if let Ok(found) = find_named_json_file(path, filename) {
                return Ok(found);
            }
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(filename))
        {
            return Ok(path.clone());
        }
    }
    Err(Error::Protocol(format!(
        "file '{filename}' not found under {}",
        root.display()
    )))
}

/// Locate and parse `pacifica.json` under `dir` (or use `dir` as the file).
pub fn load_pacifica_dataset(dir: &str) -> Result<PacificaDataset> {
    let root = Path::new(dir);
    if !root.exists() {
        return Err(Error::Io(format!("stat {dir}: no such path")));
    }
    let path = find_named_json_file(root, "pacifica.json")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    parse_pacifica_json(&text)
}

/// Locate and parse `stellantis-ecmp.json` under `dir` (or use `dir` as the file).
pub fn load_ecmp_dataset(dir: &str) -> Result<EcmpDataset> {
    let root = Path::new(dir);
    if !root.exists() {
        return Err(Error::Io(format!("stat {dir}: no such path")));
    }
    let path = find_named_json_file(root, "stellantis-ecmp.json")?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    parse_ecmp_json(&text)
}

fn read_text_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn json_text(item: &Json, key: &str) -> String {
    item.get(key)
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string()
}

fn json_usize(item: &Json, key: &str) -> usize {
    item.get(key)
        .and_then(Json::as_f64)
        .filter(|v| *v >= 0.0)
        .map(|v| v as usize)
        .unwrap_or(0)
}

fn json_i64(item: &Json, key: &str) -> i64 {
    item.get(key).and_then(Json::as_f64).map(|v| v as i64).unwrap_or(0)
}

/// One field inside a `stellantis-config-messer/zones.json` zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserZoneField {
    pub en: String,
    pub fi: String,
    pub byte_start: usize,
    pub mask: String,
    pub kind: String,
    pub options: usize,
}

impl MesserZoneField {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("en".into(), Json::String(self.en.clone())),
            ("fi".into(), Json::String(self.fi.clone())),
            ("byte_start".into(), Json::Number(self.byte_start as f64)),
            ("mask".into(), Json::String(self.mask.clone())),
            ("type".into(), Json::String(self.kind.clone())),
            ("options".into(), Json::Number(self.options as f64)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserZone {
    pub id: String,
    pub name: String,
    pub fields: Vec<MesserZoneField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserModule {
    pub id: String,
    pub name: String,
    pub tx: String,
    pub rx: String,
    pub key: String,
    pub traceability: String,
    pub byte_offset: i64,
    pub zones: Vec<MesserZone>,
}

impl MesserModule {
    pub fn field_count(&self) -> usize {
        self.zones.iter().map(|z| z.fields.len()).sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("tx".into(), Json::String(self.tx.clone())),
            ("rx".into(), Json::String(self.rx.clone())),
            ("key".into(), Json::String(self.key.clone())),
            (
                "traceability".into(),
                Json::String(self.traceability.clone()),
            ),
            ("byte_offset".into(), Json::Number(self.byte_offset as f64)),
            ("zones".into(), Json::Number(self.zones.len() as f64)),
            ("fields".into(), Json::Number(self.field_count() as f64)),
        ])
    }
}

/// Parsed `stellantis-config-messer/zones.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserZones {
    pub info: String,
    pub seedkeys: Vec<(String, Vec<u8>)>,
    pub modules: Vec<MesserModule>,
}

impl MesserZones {
    pub fn zone_count(&self) -> usize {
        self.modules.iter().map(|m| m.zones.len()).sum()
    }

    pub fn field_count(&self) -> usize {
        self.modules.iter().map(|m| m.field_count()).sum()
    }

    pub fn option_count(&self) -> usize {
        self.modules
            .iter()
            .flat_map(|m| m.zones.iter())
            .flat_map(|z| z.fields.iter())
            .map(|f| f.options)
            .sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("modules".into(), Json::Number(self.modules.len() as f64)),
            ("zones".into(), Json::Number(self.zone_count() as f64)),
            ("fields".into(), Json::Number(self.field_count() as f64)),
            ("options".into(), Json::Number(self.option_count() as f64)),
            (
                "seedkeys".into(),
                Json::Number(self.seedkeys.len() as f64),
            ),
        ])
    }

    pub fn find_module(&self, id: &str) -> Option<&MesserModule> {
        self.modules
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id.trim()))
    }

    pub fn find_zone(&self, module: &str, zone: &str) -> Option<&MesserZone> {
        self.find_module(module)?
            .zones
            .iter()
            .find(|z| z.id.eq_ignore_ascii_case(zone.trim()))
    }

    /// Case-insensitive field search across modules/zones (module id/name,
    /// zone id/name, field en/fi). Limit 0 means unlimited.
    pub fn search_fields(&self, query: &str, limit: usize) -> Vec<Json> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for module in &self.modules {
            for zone in &module.zones {
                let context_hit = q.is_empty()
                    || module.id.to_ascii_lowercase().contains(&q)
                    || module.name.to_ascii_lowercase().contains(&q)
                    || zone.id.to_ascii_lowercase().contains(&q)
                    || zone.name.to_ascii_lowercase().contains(&q);
                for field in &zone.fields {
                    if context_hit
                        || field.en.to_ascii_lowercase().contains(&q)
                        || field.fi.to_ascii_lowercase().contains(&q)
                    {
                        let mut obj = vec![
                            ("module".into(), Json::String(module.id.clone())),
                            ("module_name".into(), Json::String(module.name.clone())),
                            ("zone".into(), Json::String(zone.id.clone())),
                            ("zone_name".into(), Json::String(zone.name.clone())),
                        ];
                        if let Json::Object(fields) = field.to_json() {
                            obj.extend(fields);
                        }
                        out.push(Json::Object(obj));
                        if limit > 0 && out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }
}

/// Parse `stellantis-config-messer/zones.json`.
pub fn parse_messer_zones_json(text: &str) -> Result<MesserZones> {
    let root = json::parse(text)?;
    let info = json_text(&root, "_info");
    let mut seedkeys = Vec::new();
    if let Some(Json::Object(entries)) = root.get("seedkey") {
        for (name, value) in entries {
            let bytes: Vec<u8> = value
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Json::as_f64)
                        .map(|n| n as u8)
                        .collect()
                })
                .unwrap_or_default();
            seedkeys.push((name.clone(), bytes));
        }
    }
    let modules_json = root
        .get("modules")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("messer zones: missing modules array".into()))?;
    let mut modules = Vec::new();
    for module in modules_json {
        if module.as_object().is_none() {
            continue;
        }
        let mut zones = Vec::new();
        for zone in module
            .get("zones")
            .and_then(Json::as_array)
            .unwrap_or(&[])
        {
            if zone.as_object().is_none() {
                continue;
            }
            let mut fields = Vec::new();
            for field in zone
                .get("fields")
                .and_then(Json::as_array)
                .unwrap_or(&[])
            {
                if field.as_object().is_none() {
                    continue;
                }
                fields.push(MesserZoneField {
                    en: json_text(field, "en"),
                    fi: json_text(field, "fi"),
                    byte_start: json_usize(field, "byteStart"),
                    mask: json_text(field, "mask"),
                    kind: json_text(field, "type"),
                    options: field
                        .get("options")
                        .and_then(Json::as_array)
                        .map(|a| a.len())
                        .unwrap_or(0),
                });
            }
            zones.push(MesserZone {
                id: json_text(zone, "id"),
                name: json_text(zone, "name"),
                fields,
            });
        }
        modules.push(MesserModule {
            id: json_text(module, "id"),
            name: json_text(module, "name"),
            tx: json_text(module, "tx"),
            rx: json_text(module, "rx"),
            key: json_text(module, "key"),
            traceability: json_text(module, "traceability"),
            byte_offset: json_i64(module, "byteOffset"),
            zones,
        });
    }
    Ok(MesserZones {
        info,
        seedkeys,
        modules,
    })
}

/// One parameter from `bsi-mapped-params.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiMappedParam {
    pub zone: String,
    pub index: usize,
    pub len: usize,
    pub kind: String,
    pub label: String,
    pub values: Vec<(String, String)>,
}

impl BsiMappedParam {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("zone".into(), Json::String(self.zone.clone())),
            ("index".into(), Json::Number(self.index as f64)),
            ("len".into(), Json::Number(self.len as f64)),
            ("type".into(), Json::String(self.kind.clone())),
            ("label".into(), Json::String(self.label.clone())),
            (
                "values".into(),
                Json::Array(
                    self.values
                        .iter()
                        .map(|(val, en)| {
                            Json::Object(vec![
                                ("val".into(), Json::String(val.clone())),
                                ("en".into(), Json::String(en.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiMappedDataset {
    pub note: String,
    pub root_read: String,
    pub params: Vec<BsiMappedParam>,
}

impl BsiMappedDataset {
    pub fn zone_count(&self) -> usize {
        self.params
            .iter()
            .map(|p| p.zone.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn value_count(&self) -> usize {
        self.params.iter().map(|p| p.values.len()).sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("zones".into(), Json::Number(self.zone_count() as f64)),
            ("params".into(), Json::Number(self.params.len() as f64)),
            ("values".into(), Json::Number(self.value_count() as f64)),
        ])
    }

    pub fn params_for_zone(&self, zone: &str) -> Vec<&BsiMappedParam> {
        let wanted = zone.trim().to_ascii_uppercase();
        self.params
            .iter()
            .filter(|p| p.zone.eq_ignore_ascii_case(&wanted))
            .collect()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&BsiMappedParam> {
        let q = query.trim().to_ascii_lowercase();
        self.params
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.zone.to_ascii_lowercase().contains(&q)
                    || p.label.to_ascii_lowercase().contains(&q)
                    || p.kind.to_ascii_lowercase().contains(&q)
                    || p.values
                        .iter()
                        .any(|(_, en)| en.to_ascii_lowercase().contains(&q))
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }
}

/// Parse `stellantis-config-messer/bsi-mapped-params.json`.
pub fn parse_bsi_mapped_json(text: &str) -> Result<BsiMappedDataset> {
    let root = json::parse(text)?;
    let zones = root
        .get("zones")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol("bsi mapped: missing zones object".into()))?;
    let mut params = Vec::new();
    for (zone, items) in zones {
        for item in items.as_array().unwrap_or(&[]) {
            if item.as_object().is_none() {
                continue;
            }
            let values = item
                .get("values")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            v.as_object().map(|_| {
                                (json_text(v, "val"), json_text(v, "en"))
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            params.push(BsiMappedParam {
                zone: zone.clone(),
                index: json_usize(item, "index"),
                len: json_usize(item, "len"),
                kind: json_text(item, "type"),
                label: json_text(item, "label"),
                values,
            });
        }
    }
    Ok(BsiMappedDataset {
        note: json_text(&root, "note"),
        root_read: json_text(&root, "root_read"),
        params,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiOpenField {
    pub en: String,
    pub fi: String,
    pub byte_start: usize,
    pub mask: String,
    pub kind: String,
    pub options: usize,
}

impl BsiOpenField {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("en".into(), Json::String(self.en.clone())),
            ("fi".into(), Json::String(self.fi.clone())),
            ("byte_start".into(), Json::Number(self.byte_start as f64)),
            ("mask".into(), Json::String(self.mask.clone())),
            ("type".into(), Json::String(self.kind.clone())),
            ("options".into(), Json::Number(self.options as f64)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiOpenZone {
    pub id: String,
    pub name: String,
    pub read: String,
    pub write: String,
    pub fields: Vec<BsiOpenField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiOpenPlatform {
    pub key: String,
    pub car: String,
    pub bus: String,
    pub zones: Vec<BsiOpenZone>,
}

impl BsiOpenPlatform {
    pub fn field_count(&self) -> usize {
        self.zones.iter().map(|z| z.fields.len()).sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BsiOpenDataset {
    pub note: String,
    pub platforms: Vec<BsiOpenPlatform>,
}

impl BsiOpenDataset {
    pub fn zone_count(&self) -> usize {
        self.platforms.iter().map(|p| p.zones.len()).sum()
    }

    pub fn field_count(&self) -> usize {
        self.platforms.iter().map(|p| p.field_count()).sum()
    }

    pub fn option_count(&self) -> usize {
        self.platforms
            .iter()
            .flat_map(|p| p.zones.iter())
            .flat_map(|z| z.fields.iter())
            .map(|f| f.options)
            .sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            (
                "platforms".into(),
                Json::Number(self.platforms.len() as f64),
            ),
            ("zones".into(), Json::Number(self.zone_count() as f64)),
            ("fields".into(), Json::Number(self.field_count() as f64)),
            ("options".into(), Json::Number(self.option_count() as f64)),
        ])
    }

    pub fn search_fields(&self, query: &str, limit: usize) -> Vec<Json> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for platform in &self.platforms {
            for zone in &platform.zones {
                let context_hit = q.is_empty()
                    || platform.key.to_ascii_lowercase().contains(&q)
                    || platform.car.to_ascii_lowercase().contains(&q)
                    || zone.id.to_ascii_lowercase().contains(&q)
                    || zone.name.to_ascii_lowercase().contains(&q);
                for field in &zone.fields {
                    if context_hit
                        || field.en.to_ascii_lowercase().contains(&q)
                        || field.fi.to_ascii_lowercase().contains(&q)
                    {
                        let mut obj = vec![
                            ("platform".into(), Json::String(platform.key.clone())),
                            ("car".into(), Json::String(platform.car.clone())),
                            ("zone".into(), Json::String(zone.id.clone())),
                            ("zone_name".into(), Json::String(zone.name.clone())),
                            ("read".into(), Json::String(zone.read.clone())),
                            ("write".into(), Json::String(zone.write.clone())),
                        ];
                        if let Json::Object(fields) = field.to_json() {
                            obj.extend(fields);
                        }
                        out.push(Json::Object(obj));
                        if limit > 0 && out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }
}

/// Parse `stellantis-config-messer/bsi-open-zones.json`.
pub fn parse_bsi_open_zones_json(text: &str) -> Result<BsiOpenDataset> {
    let root = json::parse(text)?;
    let platforms = root
        .get("platforms")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol("bsi open: missing platforms object".into()))?;
    let mut out = Vec::new();
    for (key, platform) in platforms {
        if platform.as_object().is_none() {
            continue;
        }
        let mut zones = Vec::new();
        for zone in platform
            .get("zones")
            .and_then(Json::as_array)
            .unwrap_or(&[])
        {
            if zone.as_object().is_none() {
                continue;
            }
            let fields = zone
                .get("fields")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|f| f.as_object().is_some())
                        .map(|f| BsiOpenField {
                            en: json_text(f, "en"),
                            fi: json_text(f, "fi"),
                            byte_start: json_usize(f, "byteStart"),
                            mask: json_text(f, "mask"),
                            kind: json_text(f, "type"),
                            options: f
                                .get("options")
                                .and_then(Json::as_array)
                                .map(|a| a.len())
                                .unwrap_or(0),
                        })
                        .collect()
                })
                .unwrap_or_default();
            zones.push(BsiOpenZone {
                id: json_text(zone, "id"),
                name: json_text(zone, "name"),
                read: json_text(zone, "read"),
                write: json_text(zone, "write"),
                fields,
            });
        }
        out.push(BsiOpenPlatform {
            key: key.clone(),
            car: json_text(platform, "car"),
            bus: json_text(platform, "bus"),
            zones,
        });
    }
    Ok(BsiOpenDataset {
        note: json_text(&root, "note"),
        platforms: out,
    })
}

/// Parsed `stellantis-config-messer/dtc.json` (code → description).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserDtcDataset {
    pub entries: BTreeMap<String, String>,
}

impl MesserDtcDataset {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![(
            "codes".into(),
            Json::Number(self.entries.len() as f64),
        )])
    }

    pub fn lookup(&self, code: &str) -> Option<&str> {
        let key = code.trim().to_ascii_uppercase();
        self.entries.get(&key).map(String::as_str)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<(&str, &str)> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|(code, desc)| {
                q.is_empty()
                    || code.to_ascii_lowercase().contains(&q)
                    || desc.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .map(|(code, desc)| (code.as_str(), desc.as_str()))
            .collect()
    }
}

/// Parse `stellantis-config-messer/dtc.json`.
pub fn parse_messer_dtc_json(text: &str) -> Result<MesserDtcDataset> {
    let root = json::parse(text)?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::Protocol("messer dtc: expected JSON object".into()))?;
    let mut entries = BTreeMap::new();
    for (code, value) in object {
        if let Some(desc) = value.as_str() {
            entries.insert(code.trim().to_ascii_uppercase(), desc.to_string());
        }
    }
    Ok(MesserDtcDataset { entries })
}

/// Combined `stellantis-config-messer` datasets loaded from a directory tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MesserConfigBundle {
    pub zones: MesserZones,
    pub bsi_mapped: BsiMappedDataset,
    pub bsi_open: BsiOpenDataset,
    pub dtc: MesserDtcDataset,
}

impl MesserConfigBundle {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("zones".into(), self.zones.summary_json()),
            ("bsi_mapped".into(), self.bsi_mapped.summary_json()),
            ("bsi_open".into(), self.bsi_open.summary_json()),
            ("dtc".into(), self.dtc.summary_json()),
        ])
    }
}

fn load_named_json_under<T>(
    root: &str,
    filename: &str,
    parse: fn(&str) -> Result<T>,
) -> Result<T> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let path = find_named_json_file(base, filename)?;
    parse(&read_text_file(&path)?)
}

pub fn load_messer_zones(root: &str) -> Result<MesserZones> {
    load_named_json_under(root, "zones.json", parse_messer_zones_json)
}

pub fn load_bsi_mapped(root: &str) -> Result<BsiMappedDataset> {
    load_named_json_under(root, "bsi-mapped-params.json", parse_bsi_mapped_json)
}

pub fn load_bsi_open(root: &str) -> Result<BsiOpenDataset> {
    load_named_json_under(root, "bsi-open-zones.json", parse_bsi_open_zones_json)
}

pub fn load_messer_dtc(root: &str) -> Result<MesserDtcDataset> {
    load_named_json_under(root, "dtc.json", parse_messer_dtc_json)
}

pub fn load_messer_bundle(root: &str) -> Result<MesserConfigBundle> {
    Ok(MesserConfigBundle {
        zones: load_messer_zones(root)?,
        bsi_mapped: load_bsi_mapped(root)?,
        bsi_open: load_bsi_open(root)?,
        dtc: load_messer_dtc(root)?,
    })
}

/// One row from `arduino-psa-diag/actuators/*.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaActuator {
    pub file: String,
    pub section: String,
    pub command: String,
    pub description: String,
}

impl PsaActuator {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("section".into(), Json::String(self.section.clone())),
            ("command".into(), Json::String(self.command.clone())),
            ("description".into(), Json::String(self.description.clone())),
        ])
    }
}

/// One row from `arduino-psa-diag/dtc/*.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaDtc {
    pub ecu: String,
    pub code: String,
    pub detail: String,
}

impl PsaDtc {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("code".into(), Json::String(self.code.clone())),
            ("detail".into(), Json::String(self.detail.clone())),
        ])
    }
}

fn markdown_table_cells(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') || trimmed.len() < 2 {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let cells: Vec<String> = inner.split('|').map(|c| c.trim().to_string()).collect();
    if cells.len() >= 2
        && cells
            .iter()
            .all(|c| c.chars().all(|ch| ch == '-' || ch == ':' || ch.is_whitespace()))
    {
        return None;
    }
    Some(cells)
}

/// Parse one actuator markdown file (`##` headings become sections; table
/// rows whose first cell is a hex command of at least 2 chars).
pub fn parse_psa_actuator_md(file: &str, text: &str) -> Vec<PsaActuator> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let heading = rest.trim_start_matches('#').trim();
            if !heading.is_empty() {
                section = heading.to_string();
            }
            continue;
        }
        let Some(cells) = markdown_table_cells(trimmed) else {
            continue;
        };
        let command = cells[0].trim();
        let description = cells[1].trim();
        let lower = command.to_ascii_lowercase();
        if command.is_empty()
            || description.is_empty()
            || lower == "command"
            || description.eq_ignore_ascii_case("description")
        {
            continue;
        }
        if command.len() < 2
            || !command
                .chars()
                .all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c) || c == 'X')
            || !command.chars().any(|c| c.is_ascii_digit())
        {
            continue;
        }
        out.push(PsaActuator {
            file: file.to_string(),
            section: section.clone(),
            command: command.to_string(),
            description: description.to_string(),
        });
    }
    out
}

/// Parse one DTC markdown file (table rows with a 3–5 char uppercase code
/// starting with a letter and a non-empty detail column).
pub fn parse_psa_dtc_md(ecu: &str, text: &str) -> Vec<PsaDtc> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(cells) = markdown_table_cells(trimmed) else {
            continue;
        };
        let code = cells[0].trim();
        let detail = cells[1].trim();
        if code.is_empty() || detail.is_empty() {
            continue;
        }
        let lower = code.to_ascii_lowercase();
        if lower == "code" || lower == "dtc" {
            continue;
        }
        let bytes = code.as_bytes();
        if !(3..=5).contains(&bytes.len()) {
            continue;
        }
        if !bytes[0].is_ascii_uppercase()
            || !bytes
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            continue;
        }
        out.push(PsaDtc {
            ecu: ecu.to_string(),
            code: code.to_string(),
            detail: detail.to_string(),
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaArduinoDataset {
    pub files: usize,
    pub actuator_files: usize,
    pub dtc_files: usize,
    pub actuator_sections: usize,
    pub actuators: Vec<PsaActuator>,
    pub dtcs: Vec<PsaDtc>,
}

impl PsaArduinoDataset {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("files".into(), Json::Number(self.files as f64)),
            (
                "actuator_files".into(),
                Json::Number(self.actuator_files as f64),
            ),
            ("dtc_files".into(), Json::Number(self.dtc_files as f64)),
            (
                "actuator_sections".into(),
                Json::Number(self.actuator_sections as f64),
            ),
            ("actuators".into(), Json::Number(self.actuators.len() as f64)),
            ("dtcs".into(), Json::Number(self.dtcs.len() as f64)),
        ])
    }

    pub fn search_actuators(&self, query: &str, limit: usize) -> Vec<&PsaActuator> {
        let q = query.trim().to_ascii_lowercase();
        self.actuators
            .iter()
            .filter(|a| {
                q.is_empty()
                    || a.command.to_ascii_lowercase().contains(&q)
                    || a.description.to_ascii_lowercase().contains(&q)
                    || a.section.to_ascii_lowercase().contains(&q)
                    || a.file.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn search_dtcs(&self, query: &str, limit: usize) -> Vec<&PsaDtc> {
        let q = query.trim().to_ascii_lowercase();
        self.dtcs
            .iter()
            .filter(|d| {
                q.is_empty()
                    || d.code.to_ascii_lowercase().contains(&q)
                    || d.detail.to_ascii_lowercase().contains(&q)
                    || d.ecu.to_ascii_lowercase().contains(&q)
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn dtc_lookup(&self, code: &str) -> Vec<&PsaDtc> {
        let wanted = code.trim().to_ascii_uppercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.dtcs
            .iter()
            .filter(|d| d.code.eq_ignore_ascii_case(&wanted))
            .collect()
    }
}

fn find_dir_ci(root: &Path, name: &str) -> Option<PathBuf> {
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
            if let Some(found) = find_dir_ci(path, name) {
                return Some(found);
            }
        }
    }
    None
}

/// Load `arduino-psa-diag/{actuators,dtc}/*.md` under `root` (recursively
/// finds the `arduino-psa-diag` directory, or treats `root` itself as it).
pub fn load_arduino_psa_diag(root: &str) -> Result<PsaArduinoDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let dir = find_dir_ci(base, "arduino-psa-diag")
        .ok_or_else(|| Error::Io(format!("arduino-psa-diag directory not found under {root}")))?;
    let mut files = 0usize;
    let mut actuator_files = 0usize;
    let mut dtc_files = 0usize;
    let mut actuators = Vec::new();
    let mut dtcs = Vec::new();
    let mut sections: BTreeSet<String> = BTreeSet::new();
    for (sub, is_actuator) in [("actuators", true), ("dtc", false)] {
        let sub_dir = dir.join(sub);
        if !sub_dir.is_dir() {
            continue;
        }
        let mut md_files: Vec<PathBuf> = std::fs::read_dir(&sub_dir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", sub_dir.display())))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            })
            .collect();
        md_files.sort();
        for path in md_files {
            files += 1;
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let text = read_text_file(&path)?;
            if is_actuator {
                actuator_files += 1;
                for item in parse_psa_actuator_md(&file_name, &text) {
                    if !item.section.is_empty() {
                        sections.insert(item.section.clone());
                    }
                    actuators.push(item);
                }
            } else {
                dtc_files += 1;
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&file_name)
                    .to_string();
                dtcs.extend(parse_psa_dtc_md(&stem, &text));
            }
        }
    }
    Ok(PsaArduinoDataset {
        files,
        actuator_files,
        dtc_files,
        actuator_sections: sections.len(),
        actuators,
        dtcs,
    })
}

/// One ECU entry of a MultiECUScan supported vehicle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiecuscanEcu {
    pub name: String,
    pub flags: Vec<String>,
    pub adapters: Vec<String>,
}

impl MultiecuscanEcu {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            (
                "flags".into(),
                Json::Array(
                    self.flags
                        .iter()
                        .map(|f| Json::String(f.clone()))
                        .collect(),
                ),
            ),
            (
                "adapters".into(),
                Json::Array(
                    self.adapters
                        .iter()
                        .map(|a| Json::String(a.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiecuscanVehicle {
    pub vehicle: String,
    pub ecus: Vec<MultiecuscanEcu>,
}

impl MultiecuscanVehicle {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("vehicle".into(), Json::String(self.vehicle.clone())),
            (
                "ecus".into(),
                Json::Array(self.ecus.iter().map(MultiecuscanEcu::to_json).collect()),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiecuscanDataset {
    pub source: String,
    pub vehicles: Vec<MultiecuscanVehicle>,
}

impl MultiecuscanDataset {
    pub fn ecu_count(&self) -> usize {
        self.vehicles.iter().map(|v| v.ecus.len()).sum()
    }

    pub fn vehicles_with_ecus(&self) -> usize {
        self.vehicles
            .iter()
            .filter(|v| !v.ecus.is_empty())
            .count()
    }

    pub fn flag_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for vehicle in &self.vehicles {
            for ecu in &vehicle.ecus {
                for flag in &ecu.flags {
                    *counts.entry(flag.clone()).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    pub fn adapter_counts(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for vehicle in &self.vehicles {
            for ecu in &vehicle.ecus {
                for adapter in &ecu.adapters {
                    let key = adapter.to_ascii_uppercase();
                    *counts.entry(key).or_insert(0) += 1;
                }
            }
        }
        counts
    }

    pub fn summary_json(&self) -> Json {
        let flags = self
            .flag_counts()
            .into_iter()
            .map(|(k, v)| (k, Json::Number(v as f64)))
            .collect();
        let adapters = self
            .adapter_counts()
            .into_iter()
            .map(|(k, v)| (k, Json::Number(v as f64)))
            .collect();
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("vehicles".into(), Json::Number(self.vehicles.len() as f64)),
            (
                "vehicles_with_ecus".into(),
                Json::Number(self.vehicles_with_ecus() as f64),
            ),
            ("ecus".into(), Json::Number(self.ecu_count() as f64)),
            ("flags".into(), Json::Object(flags)),
            ("adapters".into(), Json::Object(adapters)),
        ])
    }

    pub fn find_vehicle(&self, name: &str) -> Option<&MultiecuscanVehicle> {
        self.vehicles
            .iter()
            .find(|v| v.vehicle.eq_ignore_ascii_case(name.trim()))
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&MultiecuscanVehicle> {
        let q = query.trim().to_ascii_lowercase();
        self.vehicles
            .iter()
            .filter(|v| {
                q.is_empty()
                    || v.vehicle.to_ascii_lowercase().contains(&q)
                    || v.ecus
                        .iter()
                        .any(|e| e.name.to_ascii_lowercase().contains(&q))
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }

    pub fn vehicles_with_adapter(&self, adapter: &str, limit: usize) -> Vec<&MultiecuscanVehicle> {
        let wanted = adapter.trim().to_ascii_uppercase();
        self.vehicles
            .iter()
            .filter(|v| {
                v.ecus.iter().any(|e| {
                    e.adapters
                        .iter()
                        .any(|a| a.to_ascii_uppercase() == wanted)
                })
            })
            .take(if limit == 0 { usize::MAX } else { limit })
            .collect()
    }
}

fn is_multiecuscan_adapter(token: &str) -> bool {
    let upper = token.trim().to_ascii_uppercase();
    if matches!(upper.as_str(), "KL" | "ELM" | "3-PIN" | "BLUETOOTH") {
        return true;
    }
    let bytes = upper.as_bytes();
    if bytes.len() >= 2 && (bytes[0] == b'A' || bytes[0] == b'P') {
        if let Ok(n) = upper[1..].parse::<u8>() {
            return (1..=19).contains(&n);
        }
    }
    false
}

fn split_adapters_prefix(tail: &str) -> (Vec<String>, String) {
    let mut rest = tail.trim_start();
    let mut adapters = Vec::new();
    loop {
        let Some(split) = rest.find(char::is_whitespace) else {
            if is_multiecuscan_adapter(rest) && !rest.is_empty() {
                adapters.push(rest.to_string());
                rest = "";
            }
            break;
        };
        let token = &rest[..split];
        if token.is_empty() {
            rest = rest.trim_start();
            continue;
        }
        if is_multiecuscan_adapter(token) {
            adapters.push(token.to_string());
            rest = rest[split..].trim_start();
        } else {
            break;
        }
    }
    (adapters, rest.trim().to_string())
}

/// Split one scraped MultiECUScan `ecus_raw` cell into ECU rows.
///
/// Each row is `name |INFO|FLAGS…| adapters`, concatenated across rows; a
/// few rows omit `|INFO|` (flags still delimit the row). Unknown/empty
/// segments are tolerated.
pub fn parse_multiecuscan_ecus_raw(raw: &str) -> Vec<MultiecuscanEcu> {
    const FLAGS: [&str; 5] = ["DTC EX", "DTC", "PRM", "ACT", "ADJ"];
    let parts: Vec<&str> = raw.split('|').collect();
    if parts.len() == 1 {
        return Vec::new();
    }
    let mut name = parts[0].trim().to_string();
    let mut out = Vec::new();
    let mut i = 1usize;
    while i < parts.len() {
        let mut flags = Vec::new();
        if parts[i].trim() == "INFO" {
            i += 1;
            while i < parts.len() {
                let token = parts[i].trim();
                if FLAGS.contains(&token) {
                    flags.push(token.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
        } else if FLAGS.contains(&parts[i].trim()) {
            while i < parts.len() {
                let token = parts[i].trim();
                if FLAGS.contains(&token) {
                    flags.push(token.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
        } else if parts[i].trim().is_empty() && parts[i..].iter().all(|p| p.trim().is_empty()) {
            break;
        } else {
            break;
        }
        if i >= parts.len() {
            if !name.is_empty() {
                out.push(MultiecuscanEcu {
                    name,
                    flags,
                    adapters: Vec::new(),
                });
            }
            break;
        }
        let (adapters, next_name) = split_adapters_prefix(parts[i]);
        i += 1;
        if !name.is_empty() {
            out.push(MultiecuscanEcu {
                name,
                flags,
                adapters,
            });
        }
        name = next_name;
    }
    out
}

/// Parse `stellantis/multiecuscan/supported_vehicles.json`.
pub fn parse_multiecuscan_json(text: &str) -> Result<MultiecuscanDataset> {
    let root = json::parse(text)?;
    let items = root
        .get("vehicles")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("multiecuscan: missing vehicles array".into()))?;
    let mut vehicles = Vec::new();
    for item in items {
        if item.as_object().is_none() {
            continue;
        }
        let vehicle = json_text(item, "vehicle");
        let raw = json_text(item, "ecus_raw");
        vehicles.push(MultiecuscanVehicle {
            vehicle,
            ecus: parse_multiecuscan_ecus_raw(&raw),
        });
    }
    Ok(MultiecuscanDataset {
        source: json_text(&root, "source"),
        vehicles,
    })
}

/// Locate and parse `supported_vehicles.json` under `root`.
pub fn load_multiecuscan(root: &str) -> Result<MultiecuscanDataset> {
    load_named_json_under(root, "supported_vehicles.json", parse_multiecuscan_json)
}

/// Aggregated counts for a local Stellantis source directory tree.
#[derive(Clone, Debug, PartialEq)]
pub struct StellantisSources {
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
    /// `.json` files located under a directory component named `psa-ecu`
    /// (PyPSADiag PSA ECU configs plus supporting JSON tables).
    pub psa_ecu_files: usize,
    /// PyPSADiag PSA ECU JSON files parsed successfully.
    pub psa_ecu_parsed: usize,
    /// Valid 4-hex application keys across parsed PSA ECU JSON files.
    pub psa_ecu_keys: usize,
    /// Zone definitions across parsed PSA ECU JSON files.
    pub psa_ecu_zones: usize,
    /// Field/parameter definitions across parsed PSA ECU JSON files.
    pub psa_ecu_fields: usize,
    /// All remaining files (licenses, READMEs, YAML, non-PSA other JSON, …).
    pub other_files: usize,
}

impl StellantisSources {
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
            ("psa_ecu_files".to_string(), Json::Number(self.psa_ecu_files as f64)),
            ("psa_ecu_parsed".to_string(), Json::Number(self.psa_ecu_parsed as f64)),
            ("psa_ecu_keys".to_string(), Json::Number(self.psa_ecu_keys as f64)),
            ("psa_ecu_zones".to_string(), Json::Number(self.psa_ecu_zones as f64)),
            ("psa_ecu_fields".to_string(), Json::Number(self.psa_ecu_fields as f64)),
            ("other_files".to_string(), Json::Number(self.other_files as f64)),
        ])
    }
}

/// Recursively scan `dir` and aggregate Stellantis source counts.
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
/// * `.json` files (case-insensitive) under a `psa-ecu` component →
///   `psa_ecu_files`; each is tried with [`parse_psa_ecu_json`] and valid
///   PyPSADiag ECU configs add to `psa_ecu_parsed`, `psa_ecu_keys`,
///   `psa_ecu_zones` and `psa_ecu_fields` (supporting tables such as
///   `data/DTCFailureType.json` count as files but do not parse as ECU configs).
/// * `.json` files (case-insensitive) under a `dtc` component → `dtc_files`.
/// * Every other file → `other_files`.
///
/// A missing, unreadable or non-directory `dir` returns [`Error::Io`].
/// Traversal order is sorted so results are deterministic.
pub fn scan_stellantis_dir(dir: &str) -> Result<StellantisSources> {
    let root = Path::new(dir);
    let mut out = StellantisSources {
        root: dir.to_string(),
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        obdb_repos: 0,
        obdb_commands: 0,
        obdb_signals: 0,
        dtc_files: 0,
        psa_ecu_files: 0,
        psa_ecu_parsed: 0,
        psa_ecu_keys: 0,
        psa_ecu_zones: 0,
        psa_ecu_fields: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut StellantisSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut StellantisSources) {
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

    if under_component(path, "psa-ecu") && extension.as_deref() == Some("json") {
        out.psa_ecu_files += 1;
        let Some(text) = read_text_lossy(path) else {
            return;
        };
        if let Ok(summary) = parse_psa_ecu_json(&text) {
            out.psa_ecu_parsed += 1;
            out.psa_ecu_keys += summary.keys.len();
            out.psa_ecu_zones += summary.zones;
            out.psa_ecu_fields += summary.fields;
        }
        return;
    }

    if under_component(path, "dtc") && extension.as_deref() == Some("json") {
        out.dtc_files += 1;
        return;
    }

    out.other_files += 1;
}

/// Deterministic JSON report for the Stellantis catalog (and optionally scan
/// counts).
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`, `brands`
/// (`[{brand, models, tier_a, tier_b}]`, first-appearance order), `models`
/// (`[{id, brand, model, years, platform, tier}]`, catalog order) and
/// `sources` when `sources` is `Some` (see [`StellantisSources::to_json`]).
pub fn stellantis_report_json(sources: Option<&StellantisSources>) -> Json {
    let total = STELLANTIS_MODELS.len();
    let tier_a = tier_a_models().len();
    let tier_b = total - tier_a;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in STELLANTIS_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }
    let brands: Vec<Json> = brand_names
        .iter()
        .map(|brand| {
            let models = STELLANTIS_MODELS
                .iter()
                .filter(|model| model.brand == *brand)
                .count();
            let tier_a = STELLANTIS_MODELS
                .iter()
                .filter(|model| model.brand == *brand && model.tier == StellantisTier::A)
                .count();
            Json::Object(vec![
                ("brand".to_string(), Json::String((*brand).to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number((models - tier_a) as f64)),
            ])
        })
        .collect();

    let models: Vec<Json> = STELLANTIS_MODELS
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

/// Look up a Fiat / Stellantis DTC across every Stellantis brand dictionary
/// mapped by `automotive9::brand_manufacturers`: `fiat` → `Fiat`, `AlfaRomeo`,
/// `Chrysler`; `alfa-romeo` → `AlfaRomeo`; `jeep`/`chrysler`/`dodge`/`ram` →
/// `Chrysler`; `opel`/`vauxhall` → `GM`. Brands without a mapping (Lancia,
/// Maserati, Peugeot, Citroën, DS) contribute nothing.
///
/// Returns unique `(manufacturer, description)` pairs in first-appearance
/// manufacturer order (deduped by pair), empty when the code is unknown or
/// only present for other manufacturers. Code normalization (trim, case) is
/// handled by [`Auto9Db::lookup_named`].
pub fn stellantis_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut seen_brands: Vec<&'static str> = Vec::new();
    for model in STELLANTIS_MODELS {
        if seen_brands.contains(&model.brand) {
            continue;
        }
        seen_brands.push(model.brand);
        for manufacturer in crate::automotive9::brand_manufacturers(model.brand) {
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
                "openlaunch-oem-stellantis-{tag}-{}-{nanos}",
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

    const PSA_ECU_FIXTURE: &str = r#"{
  "name": "Fixture UDS G5",
  "tx_id": "75D",
  "rx_id": "65D",
  "protocol": "uds",
  "dtc_lookup": "data/dtc/fixture.json",
  "key_type": "multi",
  "keys": {"key 1": "D1F5", "key 2": "****", "key 3": " b6f0 "},
  "coding": "true",
  "errors": false,
  "tabs": {"ident": "Identification", "tele": "Telecoding"},
  "zones": {
    "2102": {
      "id": "zone_a", "name": "Zone A", "tab": "tele", "type": "raw", "form_type": "multi",
      "CFG_FIELD_1": {"name": "Field 1", "byte": 0, "type": "bool", "mask": "00000001"},
      "CFG_FIELD_2": {"name": "Field 2", "byte": 0, "type": "bool", "mask": "00000010"}
    },
    "2103": {
      "id": "zone_b", "name": "Zone B", "tab": "ident", "type": "raw",
      "params": [{"name": "P1"}, {"name": "P2"}, {"name": "P3"}]
    }
  }
}"#;

    #[test]
    fn catalog_has_unique_ids_valid_brands_and_tiers() {
        assert!(STELLANTIS_MODELS.len() >= 28, "expected at least 28 model families");
        let a = tier_a_models();
        let b = tier_b_models();
        assert!(!a.is_empty());
        assert!(!b.is_empty());
        assert!(a.len() >= 20, "expected at least 20 Tier A model families");
        assert_eq!(a.len(), STELLANTIS_MODELS.iter().filter(|m| m.tier == StellantisTier::A).count());
        assert_eq!(b.len(), STELLANTIS_MODELS.iter().filter(|m| m.tier == StellantisTier::B).count());
        assert_eq!(a.len() + b.len(), STELLANTIS_MODELS.len());

        let allowed_brands = [
            "fiat",
            "alfa-romeo",
            "lancia",
            "jeep",
            "chrysler",
            "dodge",
            "ram",
            "maserati",
            "peugeot",
            "citroen",
            "ds",
            "opel",
            "vauxhall",
        ];
        let mut ids = std::collections::HashSet::new();
        let mut brands = std::collections::HashSet::new();
        for model in STELLANTIS_MODELS {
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
                model.id.starts_with(model.brand),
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
                (1998..=2025).contains(&start_year),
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
        assert_eq!(brands.len(), allowed_brands.len());
        for brand in allowed_brands {
            assert!(!models_by_brand(brand).is_empty(), "no models for {brand}");
        }
        assert!(models_by_brand("bmw").is_empty());
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("   ").is_empty());
        assert!(model_by_id("no-such-model").is_none());
        assert!(model_by_id("").is_none());

        for id in [
            "fiat-egea-tipo",
            "fiat-linea",
            "fiat-punto",
            "fiat-doblo",
            "fiat-fiorino",
            "fiat-500-panda",
            "alfa-romeo-giulietta",
            "alfa-romeo-giulia",
            "alfa-romeo-stelvio",
            "alfa-romeo-tonale",
            "jeep-renegade",
            "jeep-compass",
            "peugeot-206",
            "peugeot-207",
            "peugeot-208",
            "peugeot-301",
            "peugeot-308",
            "peugeot-2008",
            "peugeot-3008",
            "peugeot-5008",
            "peugeot-partner-rifter",
            "citroen-c3",
            "citroen-c4",
            "citroen-c5",
            "citroen-c-elysee",
            "citroen-berlingo",
            "opel-corsa",
            "opel-astra",
            "opel-insignia",
            "opel-mokka",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier A model {id}"));
            assert_eq!(model.tier, StellantisTier::A, "{id} should be Tier A");
        }
        for id in [
            "fiat-600e",
            "alfa-romeo-junior",
            "lancia-ypsilon",
            "jeep-avenger",
            "jeep-grand-cherokee",
            "chrysler-pacifica",
            "dodge-charger",
            "dodge-hornet",
            "ram-1500",
            "maserati-ghibli",
            "maserati-grecale",
            "peugeot-e-208",
            "peugeot-e-2008",
            "citroen-e-c3",
            "citroen-e-c4",
            "ds-3",
            "ds-7",
            "opel-corsa-e",
            "opel-mokka-e",
            "vauxhall-astra",
        ] {
            let model = model_by_id(id).unwrap_or_else(|| panic!("missing Tier B model {id}"));
            assert_eq!(model.tier, StellantisTier::B, "{id} should be Tier B");
        }
        assert_eq!(StellantisTier::A.as_str(), "A");
        assert_eq!(StellantisTier::B.as_str(), "B");
    }

    #[test]
    fn scan_stellantis_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC files: valid lowercase, valid uppercase extension, malformed.
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/ecus/fiat.csv", b"brand,model\n");
        tree.write("caruspex/pids/alfa.csv", b"pid,name\n");
        // OBDb repos: two valid signalsets and one malformed default.json.
        tree.write("obdb/Fiat-Punto/signalsets/v3/default.json", OBDB_FIXTURE.as_bytes());
        tree.write("obdb/Fiat-Punto/generations.yaml", b"generations: []\n");
        tree.write("obdb/Fiat-Punto/README.md", b"notes");
        tree.write("obdb/Peugeot-208/signalsets/v3/default.json", OBDB_SECOND_FIXTURE.as_bytes());
        tree.write("obdb/Peugeot-208/signalsets/v3/extra.json", b"{}");
        tree.write("obdb/Peugeot-208/LICENSE", b"CC-BY-SA-4.0");
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/fiat.json", b"{\"P1172\":\"Fiat trim\"}");
        tree.write("dtc/nested/bcm.json", b"{\"B1000\":{\"name\":\"Calibration\"}}");
        tree.write("dtc/LICENSE", b"MIT");
        // Remaining files.
        tree.write("README.md", b"notes");
        // PyPSADiag PSA ECU JSON: one valid config, one supporting/malformed.
        tree.write("psa-ecu/ecu.json", b"{}");
        tree.write("psa-ecu/good.json", PSA_ECU_FIXTURE.as_bytes());

        let root = tree.str_path();
        let sources = scan_stellantis_dir(&root).unwrap();
        assert_eq!(
            sources,
            StellantisSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 2,
                obdb_repos: 3,
                obdb_commands: 3,
                obdb_signals: 4,
                dtc_files: 2,
                psa_ecu_files: 2,
                psa_ecu_parsed: 1,
                psa_ecu_keys: 2,
                psa_ecu_zones: 2,
                psa_ecu_fields: 5,
                other_files: 7,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 15);
        assert_eq!(json_value.get("root").and_then(Json::as_str), Some(root.as_str()));
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("dbc_messages").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dbc_signals").and_then(Json::as_u32), Some(8));
        assert_eq!(json_value.get("caruspex_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("obdb_repos").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_commands").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_signals").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("psa_ecu_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("psa_ecu_parsed").and_then(Json::as_u32), Some(1));
        assert_eq!(json_value.get("psa_ecu_keys").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("psa_ecu_zones").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("psa_ecu_fields").and_then(Json::as_u32), Some(5));
        assert_eq!(json_value.get("other_files").and_then(Json::as_u32), Some(7));

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_stellantis_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(empty_sources.dbc_files, 0);
        assert_eq!(empty_sources.dbc_messages, 0);
        assert_eq!(empty_sources.dbc_signals, 0);
        assert_eq!(empty_sources.caruspex_files, 0);
        assert_eq!(empty_sources.obdb_repos, 0);
        assert_eq!(empty_sources.obdb_commands, 0);
        assert_eq!(empty_sources.obdb_signals, 0);
        assert_eq!(empty_sources.dtc_files, 0);
        assert_eq!(empty_sources.psa_ecu_files, 0);
        assert_eq!(empty_sources.psa_ecu_parsed, 0);
        assert_eq!(empty_sources.psa_ecu_keys, 0);
        assert_eq!(empty_sources.psa_ecu_zones, 0);
        assert_eq!(empty_sources.psa_ecu_fields, 0);
        assert_eq!(empty_sources.other_files, 0);

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_stellantis_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_stellantis_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn psa_ecu_json_parser_and_summaries() {
        let summary = parse_psa_ecu_json(PSA_ECU_FIXTURE).unwrap();
        assert_eq!(summary.name, "Fixture UDS G5");
        assert_eq!(summary.protocol, "uds");
        assert_eq!(summary.tx_id, "75D");
        assert_eq!(summary.rx_id, "65D");
        assert_eq!(summary.key_type, "multi");
        assert_eq!(summary.keys, vec!["D1F5".to_string(), "B6F0".to_string()]);
        assert_eq!(summary.tabs, 2);
        assert_eq!(summary.zones, 2);
        assert_eq!(summary.fields, 5);
        assert!(summary.coding);
        assert!(!summary.errors);
        assert!(summary.has_dtc_lookup);
        let json = summary.to_json();
        assert_eq!(json.get("zones").and_then(Json::as_u32), Some(2));
        assert_eq!(json.get("fields").and_then(Json::as_u32), Some(5));
        assert_eq!(json.get("coding"), Some(&Json::Bool(true)));
        assert_eq!(json.get("errors"), Some(&Json::Bool(false)));

        // Tolerant defaults: missing optional metadata, scalar tx/rx, bad keys.
        let minimal = parse_psa_ecu_json(
            r#"{"tx_id":7,"keys":["abcd","zzzz","123456"],"zones":{"1":{}}}"#,
        )
        .unwrap();
        assert_eq!(minimal.tx_id, "7");
        assert_eq!(minimal.rx_id, "");
        assert_eq!(minimal.keys, vec!["ABCD".to_string()]);
        assert_eq!(minimal.zones, 1);
        assert_eq!(minimal.fields, 0);
        assert!(!minimal.coding);
        assert!(!minimal.errors);
        assert!(!minimal.has_dtc_lookup);

        // Hard errors: invalid JSON, non-object root, missing zones object.
        assert!(parse_psa_ecu_json("{not json").is_err());
        assert!(parse_psa_ecu_json("[]").is_err());
        assert!(parse_psa_ecu_json("{}").is_err());
        assert!(parse_psa_ecu_json(r#"{"zones":[]}"#).is_err());

        // Directory summaries: valid config kept, supporting/malformed skipped.
        let tree = TempTree::new("psa-ecu");
        tree.write(
            "psa-ecu/pypsadiag/json/AAS/aas.json",
            PSA_ECU_FIXTURE.as_bytes(),
        );
        tree.write(
            "psa-ecu/pypsadiag/data/DTCFailureType.json",
            br#"{"0":"unknown"}"#,
        );
        tree.write("psa-ecu/bad.json", b"{not json");
        let root = tree.str_path();
        let summaries = psa_ecu_summaries(&root).unwrap();
        assert_eq!(summaries.len(), 1);
        assert_eq!(
            summaries[0].file,
            "psa-ecu/pypsadiag/json/AAS/aas.json"
        );
        assert_eq!(summaries[0].name, "Fixture UDS G5");

        let scanned = scan_stellantis_dir(&root).unwrap();
        assert_eq!(scanned.psa_ecu_files, 3);
        assert_eq!(scanned.psa_ecu_parsed, 1);
        assert_eq!(scanned.psa_ecu_keys, 2);
        assert_eq!(scanned.psa_ecu_zones, 2);
        assert_eq!(scanned.psa_ecu_fields, 5);
        assert_eq!(scanned.other_files, 0);

        match psa_ecu_summaries("/nonexistent-psa-ecu-dir") {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io, got {other:?}"),
        }
    }

    #[test]
    fn stellantis_report_json_is_deterministic_and_carries_sources() {
        let report = stellantis_report_json(None);
        assert!(report.get("sources").is_none());
        assert_eq!(
            report.get("models_total").and_then(Json::as_u32),
            Some(STELLANTIS_MODELS.len() as u32)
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
        assert_eq!(brands.len(), 13);
        let mut sum_models = 0usize;
        let mut sum_a = 0usize;
        let mut sum_b = 0usize;
        for entry in brands {
            let brand = entry.get("brand").and_then(Json::as_str).unwrap();
            let models = entry.get("models").and_then(Json::as_u32).unwrap() as usize;
            let a = entry.get("tier_a").and_then(Json::as_u32).unwrap() as usize;
            let b = entry.get("tier_b").and_then(Json::as_u32).unwrap() as usize;
            assert_eq!(models, models_by_brand(brand).len());
            assert_eq!(a, models_by_brand(brand).iter().filter(|m| m.tier == StellantisTier::A).count());
            assert_eq!(b, models_by_brand(brand).iter().filter(|m| m.tier == StellantisTier::B).count());
            assert_eq!(a + b, models);
            sum_models += models;
            sum_a += a;
            sum_b += b;
        }
        assert_eq!(sum_models, STELLANTIS_MODELS.len());
        assert_eq!(sum_a, tier_a_models().len());
        assert_eq!(sum_b, tier_b_models().len());
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|entry| entry.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(
            brand_names,
            vec![
                "fiat",
                "alfa-romeo",
                "lancia",
                "jeep",
                "chrysler",
                "dodge",
                "ram",
                "maserati",
                "peugeot",
                "citroen",
                "ds",
                "opel",
                "vauxhall",
            ]
        );

        let models = report.get("models").unwrap().as_array().unwrap();
        assert_eq!(models.len(), STELLANTIS_MODELS.len());
        for (entry, model) in models.iter().zip(STELLANTIS_MODELS) {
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
        assert_eq!(text, json::stringify(&stellantis_report_json(None)));
        assert!(text.contains(&format!("\"models_total\":{}", STELLANTIS_MODELS.len())));
        assert!(text.contains("\"brand\":\"fiat\""));
        assert!(text.contains("\"id\":\"peugeot-208\""));

        let sources = StellantisSources {
            root: "data/stellantis".to_string(),
            dbc_files: 2,
            dbc_messages: 7,
            dbc_signals: 21,
            caruspex_files: 3,
            obdb_repos: 4,
            obdb_commands: 11,
            obdb_signals: 29,
            dtc_files: 5,
            psa_ecu_files: 0,
            psa_ecu_parsed: 0,
            psa_ecu_keys: 0,
            psa_ecu_zones: 0,
            psa_ecu_fields: 0,
            other_files: 1,
        };
        let with_sources = stellantis_report_json(Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&stellantis_report_json(Some(&sources)))
        );
        assert_eq!(
            with_sources.get("models_total").and_then(Json::as_u32),
            Some(STELLANTIS_MODELS.len() as u32)
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/stellantis\",\"dbc_files\":2,\"dbc_messages\":7,\"dbc_signals\":21,\"caruspex_files\":3,\"obdb_repos\":4,\"obdb_commands\":11,\"obdb_signals\":29,\"dtc_files\":5,\"psa_ecu_files\":0,\"psa_ecu_parsed\":0,\"psa_ecu_keys\":0,\"psa_ecu_zones\":0,\"psa_ecu_fields\":0,\"other_files\":1}"
        ));
    }

    #[test]
    fn stellantis_dtc_lookup_collects_group_manufacturers_and_dedupes() {
        let mut db = Auto9Db::parse_json("Fiat", r#"{"P1172":"Fiat trim"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("AlfaRomeo", r#"{"P1172":"Alfa trim"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Chrysler", r#"{"P1173":"Chrysler body"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("GM", r#"{"P1700":"GM trans"}"#).unwrap());
        db.merge(
            &Auto9Db::parse_json("BMW", r#"{"P1172":"BMW trim","P9999":"BMW only"}"#).unwrap(),
        );

        // `fiat` → Fiat, AlfaRomeo, Chrysler and `alfa-romeo` → AlfaRomeo:
        // AlfaRomeo must appear exactly once; BMW is excluded.
        assert_eq!(
            stellantis_dtc_lookup(&db, "P1172"),
            vec![
                ("Fiat".to_string(), "Fiat trim".to_string()),
                ("AlfaRomeo".to_string(), "Alfa trim".to_string()),
            ]
        );
        assert_eq!(
            stellantis_dtc_lookup(&db, " p1172 "),
            vec![
                ("Fiat".to_string(), "Fiat trim".to_string()),
                ("AlfaRomeo".to_string(), "Alfa trim".to_string()),
            ]
        );
        // jeep/chrysler/dodge/ram → Chrysler.
        for alias in ["P1173", "p1173", " P1173 "] {
            assert_eq!(
                stellantis_dtc_lookup(&db, alias),
                vec![("Chrysler".to_string(), "Chrysler body".to_string())]
            );
        }
        // opel/vauxhall → GM.
        assert_eq!(
            stellantis_dtc_lookup(&db, "p1700"),
            vec![("GM".to_string(), "GM trans".to_string())]
        );
        // Unknown, BMW-only, and empty databases return no entries.
        assert!(stellantis_dtc_lookup(&db, "P9999").is_empty());
        assert!(stellantis_dtc_lookup(&db, "P0000").is_empty());
        let empty = Auto9Db::parse_json("Fiat", "{}").unwrap();
        assert!(stellantis_dtc_lookup(&empty, "P1172").is_empty());
    }

    #[test]
    fn real_data_stellantis_smoke() {
        // Cargo runs unit tests with the package directory as cwd, so probe
        // both workspace-root-relative and package-root-relative paths. CI
        // has no local data/ tree, hence the early return.
        let Some(stellantis_dir) = ["data/stellantis", "../../data/stellantis"]
            .into_iter()
            .find(|path| Path::new(path).is_dir())
        else {
            return;
        };
        let sources = scan_stellantis_dir(stellantis_dir).expect("scan data/stellantis");
        println!(
            "oem_stellantis smoke: root={} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} psa_ecu_files={} psa_ecu_parsed={} psa_ecu_keys={} psa_ecu_zones={} psa_ecu_fields={} other_files={}",
            sources.root,
            sources.dbc_files,
            sources.dbc_messages,
            sources.dbc_signals,
            sources.caruspex_files,
            sources.obdb_repos,
            sources.obdb_commands,
            sources.obdb_signals,
            sources.dtc_files,
            sources.psa_ecu_files,
            sources.psa_ecu_parsed,
            sources.psa_ecu_keys,
            sources.psa_ecu_zones,
            sources.psa_ecu_fields,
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
        assert!(sources.psa_ecu_files > 0);
        assert!(sources.psa_ecu_parsed > 0);
        assert!(sources.psa_ecu_zones > 0);
        assert!(sources.psa_ecu_fields > 0);
        assert!(sources.psa_ecu_keys > 0);
        let psa_summaries = psa_ecu_summaries(stellantis_dir).expect("psa ecu summaries");
        assert_eq!(psa_summaries.len(), sources.psa_ecu_parsed);
        assert!(psa_summaries.iter().any(|s| s.protocol == "uds"));
        println!(
            "oem_stellantis psa-ecu summaries: parsed={} protocols(uds={}, kwp_hab={}, kwp_is={})",
            psa_summaries.len(),
            psa_summaries.iter().filter(|s| s.protocol == "uds").count(),
            psa_summaries.iter().filter(|s| s.protocol == "kwp_hab").count(),
            psa_summaries.iter().filter(|s| s.protocol == "kwp_is").count(),
        );

        let mut entries: Vec<PathBuf> = std::fs::read_dir(stellantis_dir)
            .expect("read data/stellantis")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect();
        entries.sort();
        for entry in entries {
            let path = entry.to_string_lossy().to_string();
            if let Ok(counts) = scan_stellantis_dir(&path) {
                println!(
                    "oem_stellantis source: {} dbc_files={} dbc_messages={} dbc_signals={} caruspex_files={} obdb_repos={} obdb_commands={} obdb_signals={} dtc_files={} other_files={}",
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
        let fiat = auto9.manufacturer_codes("Fiat");
        let alfa = auto9.manufacturer_codes("AlfaRomeo");
        let chrysler = auto9.manufacturer_codes("Chrysler");
        let gm = auto9.manufacturer_codes("GM");
        println!(
            "oem_stellantis auto9: dir={} total={} manufacturers={} Fiat={:?} AlfaRomeo={:?} Chrysler={:?} GM={:?}",
            auto9_dir,
            auto9.len(),
            auto9.manufacturer_names().len(),
            fiat,
            alfa,
            chrysler,
            gm
        );
        assert_eq!(fiat, Some(246), "Automotive-9 Fiat dictionary count");
        assert_eq!(alfa, Some(29), "Automotive-9 AlfaRomeo dictionary count");
        assert_eq!(chrysler, Some(665), "Automotive-9 Chrysler dictionary count");
        // 5,325 raw keys in GM.json, 5,323 loaded after Auto9Db filtering.
        assert_eq!(gm, Some(5323), "Automotive-9 GM dictionary count");

        let p1172 = stellantis_dtc_lookup(&auto9, "P1172");
        println!("oem_stellantis sample: code=P1172 results={:?}", p1172);
        assert_eq!(
            p1172.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(),
            vec!["Fiat", "AlfaRomeo", "Chrysler", "GM"]
        );
        assert_eq!(
            p1172[1],
            (
                "AlfaRomeo".to_string(),
                "Long trem fuel trim - at idle".to_string()
            )
        );
        let p1000 = stellantis_dtc_lookup(&auto9, "P1000");
        assert_eq!(p1000.len(), 1);
        assert_eq!(p1000[0].0, "Chrysler");
        assert!(stellantis_dtc_lookup(&auto9, "P99999").is_empty());
    }

    #[test]
    fn pacifica_and_ecmp_parsers_and_simulator_smoke() {
        let pacifica_fixture = r#"{
          "schema":"pacifica-obd.dataset/1","platform":"RU",
          "modules":[
            {"name":"Security Gateway","ecu":"SGW_PN","years":"2018-2027","request":"0x47E","response":"0x47F"},
            {"name":"Body Controller","ecu":"BCM","years":"2021-2025","request":"0x7A0","response":"0x7A8"}
          ],
          "dids":{
            "SGW_PN":[
              {"kind":"pid","name":"Vehicle Speed","unit":"km/h"},
              {"kind":"routine","name":"Recirculation Pump","unit":null}
            ],
            "BCM":[{"kind":"pid","name":"Battery Voltage","unit":"V"}]
          },
          "adaptations":{"BODY":[{"request":"0x122","bit":26,"size":6,"name":"Model Year"},{"request":"0x122","bit":32,"size":8,"name":"Vehicle Line"}]},
          "dtc_text":{"0001":"Fuel Quantity Control Circuit/Open","B1000":"ECU fault"},
          "seed_key":{"per_ecu_identifiers":true,"algorithm_included":true,"note":"PowerNet algorithms"}
        }"#;
        let p = parse_pacifica_json(pacifica_fixture).unwrap();
        assert_eq!(p.platform, "RU");
        assert_eq!(p.modules.len(), 2);
        assert_eq!(p.modules[0].request, "0x47E");
        assert_eq!(p.did_groups.len(), 2);
        assert_eq!(p.entries.len(), 3);
        assert_eq!(p.pids, 2);
        assert_eq!(p.routines, 1);
        assert_eq!(p.adaptation_entries, 2);
        assert_eq!(p.dtc_text.len(), 2);
        assert_eq!(p.dtc_lookup("0001"), Some("Fuel Quantity Control Circuit/Open"));
        assert_eq!(p.dtc_lookup("b1000"), Some("ECU fault"));
        assert!(p.dtc_lookup("P9999").is_none());
        assert_eq!(p.search_entries("recirculation").len(), 1);
        assert_eq!(p.search_entries("").len(), 3);
        assert!(p.seed_key_note.as_deref().unwrap().contains("PowerNet"));
        assert!(parse_pacifica_json("[]").is_err());
        assert!(parse_pacifica_json("{}").is_err());
        assert!(parse_pacifica_json(r#"{"modules":[]}"#).is_err());

        let ecmp_fixture = r#"{
          "schema":2,"version":4,"license":"CC-BY-4.0","platform":"e-CMP",
          "live":{"soc":{"ecu":"bms","did":"0xD410","poll":"fast"}},
          "transport":{"protocol":"ISO 15765-4"},
          "ecus":[
            {"id":"bms","name":{"fi":"Akunhallinta","en":"Battery management (BMS)"},
             "request":"0x6B4","response":"0x694","dids":[
               {"did":"0xD410","name":{"en":"State of charge, calibrated"},"unit":"%","expression":"[B4:B5]/512"},
               {"did":"0xD815","name":{"en":"Battery voltage"},"unit":"V","expression":"[B3:B4]/64"}
             ],"scanned":[],"blocks":[]},
            {"id":"vcu","name":"Vehicle control unit","request":"0x6A2","response":"0x682","dids":[],"scanned":[]}
          ],
          "blocks":[{"id":"known","order":0,"runtime":"seconds"}]
        }"#;
        let e = parse_ecmp_json(ecmp_fixture).unwrap();
        assert_eq!(e.ecus.len(), 2);
        assert_eq!(e.ecus[0].id, "bms");
        assert_eq!(e.ecus[0].name, "Battery management (BMS)");
        assert_eq!(e.ecus[0].request, "0x6B4");
        assert_eq!(e.ecus[0].did_count, 2);
        assert_eq!(e.ecus[1].name, "Vehicle control unit");
        assert_eq!(e.dids.len(), 2);
        assert_eq!(e.dids[0].did, "0xD410");
        assert_eq!(e.dids[0].name, "State of charge, calibrated");
        assert_eq!(e.find_did("0xd410").unwrap().unit, "%");
        assert!(e.find_did("0xFFFF").is_none());
        assert_eq!(e.search_dids("voltage").len(), 1);
        assert_eq!(e.live.len(), 1);
        assert_eq!(e.live_did("soc").unwrap().did, "0xD410");
        assert_eq!(e.blocks, 1);
        assert_eq!(e.summary_json().get("dids").and_then(Json::as_u32), Some(2));
        assert!(parse_ecmp_json("[]").is_err());
        assert!(parse_ecmp_json("{}").is_err());

        // Real data smoke + ImportedTransport simulation (optional; early
        // return when local data is absent).
        for base in ["data", "../../data"] {
            let dir = Path::new(base).join("stellantis");
            if !dir.is_dir() {
                continue;
            }
            let d = dir.to_string_lossy().to_string();
            let pacifica = load_pacifica_dataset(&d).unwrap();
            assert_eq!(pacifica.modules.len(), 48);
            assert_eq!(pacifica.did_groups.len(), 35);
            assert_eq!(pacifica.entries.len(), 960);
            assert_eq!(pacifica.pids, 347);
            assert_eq!(pacifica.routines, 613);
            assert_eq!(pacifica.adaptation_entries, 901);
            assert_eq!(pacifica.dtc_text.len(), 4000);
            assert_eq!(
                pacifica.dtc_lookup("0001"),
                Some("Fuel Quantity Control Circuit/Open")
            );
            assert!(pacifica.seed_key_note.is_some());
            let parse_addr = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
            let m0 = &pacifica.modules[0];
            let sim = crate::ddt4all_ecu::simulate_read_did(
                parse_addr(&m0.request),
                parse_addr(&m0.response),
                0xF190,
            )
            .unwrap();
            assert!(!sim.is_empty());
            let ecmp = load_ecmp_dataset(&d).unwrap();
            assert_eq!(ecmp.ecus.len(), 11);
            assert_eq!(ecmp.dids.len(), 176);
            assert_eq!(ecmp.live.len(), 41);
            assert_eq!(ecmp.blocks, 6);
            let soc = ecmp.find_did("0xD410").unwrap();
            assert_eq!(soc.name, "State of charge, calibrated");
            assert_eq!(ecmp.live_did("soc").unwrap().did, "0xD410");
            let bms = ecmp.ecus.iter().find(|ecu| ecu.id == "bms").unwrap();
            let sim2 = crate::ddt4all_ecu::simulate_read_did(
                parse_addr(&bms.request),
                parse_addr(&bms.response),
                0xD410,
            )
            .unwrap();
            assert!(!sim2.is_empty());
            eprintln!(
                "stellantis local smoke: pacifica modules={} did_groups={} entries={} dtc={} sim={}B; ecmp ecus={} dids={} live={} sim={}B",
                pacifica.modules.len(),
                pacifica.did_groups.len(),
                pacifica.entries.len(),
                pacifica.dtc_text.len(),
                sim.len(),
                ecmp.ecus.len(),
                ecmp.dids.len(),
                ecmp.live.len(),
                sim2.len()
            );
            break;
        }
    }

    #[test]
    fn messer_config_parsers_and_search() {
        let zones = parse_messer_zones_json(
            r#"{"_info":"test","seedkey":{"sec1":[1,2,3]},
               "modules":[{"id":"BSI","name":"Body","tx":"752","rx":"652","key":"B4E0",
                 "traceability":"yes","byteOffset":0,
                 "zones":[{"id":"2200","name":"Fuel","fields":[
                   {"en":"Fuel mode","fi":"Poltto","byteStart":2,"mask":"FF","type":"enum",
                    "options":[{"en":"A","fi":"","val":"00"}]}]}]}]}"#,
        )
        .unwrap();
        assert_eq!(zones.modules.len(), 1);
        assert_eq!(zones.zone_count(), 1);
        assert_eq!(zones.field_count(), 1);
        assert_eq!(zones.option_count(), 1);
        assert_eq!(zones.seedkeys, vec![("sec1".to_string(), vec![1, 2, 3])]);
        assert_eq!(zones.find_module("bsi").unwrap().name, "Body");
        assert_eq!(zones.find_zone("BSI", "2200").unwrap().fields[0].en, "Fuel mode");
        assert_eq!(zones.search_fields("poltto", 0).len(), 1);
        assert_eq!(zones.search_fields("", 1).len(), 1);
        assert!(parse_messer_zones_json("{}").is_err());

        let mapped = parse_bsi_mapped_json(
            r#"{"note":"n","root_read":"35","zones":{"84":[
                {"index":0,"len":1,"type":"bool","label":"Flag","values":[]}],
                "B2":[{"index":1,"len":1,"type":"bool","label":"Factory mode",
                       "values":[{"val":"00","en":"Inactive"},{"val":"01","en":"Active"}]}]}}"#,
        )
        .unwrap();
        assert_eq!(mapped.zone_count(), 2);
        assert_eq!(mapped.params.len(), 2);
        assert_eq!(mapped.value_count(), 2);
        assert_eq!(mapped.params_for_zone("b2").len(), 1);
        assert_eq!(mapped.search("factory", 0).len(), 1);
        assert_eq!(mapped.search("active", 0).len(), 1);
        assert!(parse_bsi_mapped_json(r#"{"zones":[]}"#).is_err());

        let open = parse_bsi_open_zones_json(
            r#"{"note":"n","platforms":{"OPEN":{"car":"BSI","bus":"KWP","zones":[
                {"id":"80","name":"Telecoding","read":"2180","write":"3B80","fields":[
                  {"en":"Diagnostic version","fi":"Diag","byteStart":16,"mask":"FF",
                   "type":"enum","options":[{"en":"v1","val":"01"}]}]}]}}}"#,
        )
        .unwrap();
        assert_eq!(open.platforms.len(), 1);
        assert_eq!(open.zone_count(), 1);
        assert_eq!(open.field_count(), 1);
        assert_eq!(open.option_count(), 1);
        assert_eq!(open.search_fields("diagnostic", 0).len(), 1);
        assert!(parse_bsi_open_zones_json(r#"{"platforms":[]}"#).is_err());

        let dtc = parse_messer_dtc_json(r#"{"8D0E":"vasemman sulkupainikkeen virtapiiri\\*2."}"#).unwrap();
        assert_eq!(dtc.len(), 1);
        assert!(dtc.lookup("8d0e").unwrap().contains("sulkupainikkeen"));
        assert_eq!(dtc.search("sulku", 0).len(), 1);
        assert!(parse_messer_dtc_json("[]").is_err());

        for base in ["data/stellantis", "../../data/stellantis"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let root = base;
            let bundle = load_messer_bundle(root).unwrap();
            assert_eq!(bundle.zones.modules.len(), 14);
            assert_eq!(bundle.zones.zone_count(), 614);
            assert_eq!(bundle.zones.field_count(), 3692);
            assert_eq!(bundle.zones.option_count(), 8800);
            assert_eq!(bundle.zones.seedkeys.len(), 2);
            assert!(bundle.zones.seedkeys.iter().all(|(_, bytes)| bytes.len() == 3));
            assert_eq!(bundle.zones.find_module("BSI").unwrap().zones.len(), 514);
            assert_eq!(
                bundle.zones.find_zone("BSI", "2200").unwrap().fields[0].en,
                "Fuel level measurement algorithm"
            );
            assert!(!bundle.zones.search_fields("fuel level", 0).is_empty());
            assert_eq!(bundle.bsi_mapped.zone_count(), 26);
            assert_eq!(bundle.bsi_mapped.params.len(), 1658);
            assert_eq!(bundle.bsi_mapped.value_count(), 1593);
            assert!(!bundle.bsi_mapped.search("Factory mode", 0).is_empty());
            assert!(!bundle.bsi_mapped.params_for_zone("B2").is_empty());
            assert_eq!(bundle.bsi_open.platforms.len(), 1);
            assert_eq!(bundle.bsi_open.zone_count(), 6);
            assert_eq!(bundle.bsi_open.field_count(), 113);
            assert_eq!(bundle.bsi_open.option_count(), 192);
            assert!(!bundle.bsi_open.search_fields("Diagnostic version", 0).is_empty());
            assert_eq!(bundle.dtc.len(), 3872);
            assert!(bundle.dtc.lookup("8d0e").unwrap().contains("sulkupainikkeen"));
            assert!(bundle.dtc.lookup("01B").unwrap().contains("tiedonsiirtoyhteytt"));
            assert!(!bundle.dtc.search("kaksoisanturimoduuli", 0).is_empty());
            eprintln!(
                "messer smoke: modules={} zones={} fields={} options={}; bsi mapped zones={} params={} values={}; open platforms={} zones={} fields={}; dtc={}",
                bundle.zones.modules.len(),
                bundle.zones.zone_count(),
                bundle.zones.field_count(),
                bundle.zones.option_count(),
                bundle.bsi_mapped.zone_count(),
                bundle.bsi_mapped.params.len(),
                bundle.bsi_mapped.value_count(),
                bundle.bsi_open.platforms.len(),
                bundle.bsi_open.zone_count(),
                bundle.bsi_open.field_count(),
                bundle.dtc.len()
            );
            break;
        }
        assert!(load_messer_bundle("/no-such-stellantis-dir").is_err());
        let empty = std::env::temp_dir().join(format!(
            "openlaunch-messer-missing-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty).unwrap();
        assert!(load_messer_zones(&empty.to_string_lossy()).is_err());
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn psa_arduino_markdown_parsers() {
        let actuators = parse_psa_actuator_md(
            "TEST.md",
            "## Commands A\n| Command | Description |\n|--|--|\n| 22D4XX | Measures |\n| 3101DF07 | Tactile Test |\n\n## Commands B\n| Command | Description |\n| - | - |\n| 308300 | Black screen |\n",
        );
        assert_eq!(actuators.len(), 3);
        assert_eq!(actuators[0].section, "Commands A");
        assert_eq!(actuators[1].command, "3101DF07");
        assert_eq!(actuators[2].section, "Commands B");
        assert_eq!(actuators[2].description, "Black screen");

        let dtcs = parse_psa_dtc_md(
            "TEST_ECU",
            "# TEST DTC - Diagnostic Trouble Codes List\n\n| Code | Detail |\n| - | - |\n| B2526 | Exterior front right sensor fault |\n| F03Z | Hazard warnings |\n| invalid | lowercase header skipped |\n| P2181 |   |\n",
        );
        assert_eq!(dtcs.len(), 2);
        assert_eq!(dtcs[0].ecu, "TEST_ECU");
        assert_eq!(dtcs[0].code, "B2526");
        assert_eq!(dtcs[1].code, "F03Z");

        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-arduino-psa-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("arduino-psa-diag").join("actuators")).unwrap();
        std::fs::create_dir_all(tmp.join("arduino-psa-diag").join("dtc")).unwrap();
        std::fs::write(
            tmp.join("arduino-psa-diag").join("actuators").join("A.md"),
            "## S\n| Command | Description |\n|--|--|\n| 22D405 | Visible satellites |\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("arduino-psa-diag").join("dtc").join("ECU_1.md"),
            "| Code | Detail |\n| - | - |\n| B2526 | Sensor fault |\n",
        )
        .unwrap();
        let loaded = load_arduino_psa_diag(&tmp.to_string_lossy()).unwrap();
        assert_eq!(loaded.files, 2);
        assert_eq!(loaded.actuator_files, 1);
        assert_eq!(loaded.dtc_files, 1);
        assert_eq!(loaded.actuators.len(), 1);
        assert_eq!(loaded.dtcs.len(), 1);
        assert_eq!(loaded.dtc_lookup("b2526").len(), 1);
        assert_eq!(loaded.search_actuators("satellites", 0).len(), 1);
        assert_eq!(loaded.search_dtcs("sensor", 0).len(), 1);
        assert!(load_arduino_psa_diag("/no-such-arduino-dir").is_err());

        for base in ["data/stellantis", "../../data/stellantis"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_arduino_psa_diag(base).unwrap();
            assert_eq!(data.files, 380);
            assert_eq!(data.actuator_files, 1);
            assert_eq!(data.dtc_files, 379);
            assert_eq!(data.actuator_sections, 2);
            assert_eq!(data.actuators.len(), 38);
            assert_eq!(data.dtcs.len(), 43026);
            assert_eq!(
                data.dtc_lookup("B2526")[0].detail,
                "Exterior front right sensor fault"
            );
            assert_eq!(data.dtc_lookup("F03Z")[0].detail, "Hazard warnings");
            assert_eq!(data.dtc_lookup("F03Z")[0].ecu, "JDD_VAN");
            assert!(!data.search_actuators("Visible satellites", 0).is_empty());
            assert!(!data.search_dtcs("Built-in Systems Interface", 0).is_empty());
            eprintln!(
                "arduino psa smoke: files={} actuators={} sections={} dtcs={}",
                data.files,
                data.actuators.len(),
                data.actuator_sections,
                data.dtcs.len()
            );
            break;
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn multiecuscan_vehicle_matrix_parser() {
        let ecus = parse_multiecuscan_ecus_raw(
            "Bosch ABS 5.7 |INFO|DTC|DTC EX|PRM|ACT|ADJ| KL ELM A1 P1 Bosch ABS 5.7 ASR |INFO|DTC|PRM| KL 3-Pin CAN Monitor / Vehicle Settings |DTC|PRM|ADJ| CAN Setup / PROXI Alignment Procedure |INFO|ADJ| ELM",
        );
        assert_eq!(ecus.len(), 4);
        assert_eq!(ecus[0].name, "Bosch ABS 5.7");
        assert_eq!(ecus[0].flags, vec!["DTC", "DTC EX", "PRM", "ACT", "ADJ"]);
        assert_eq!(ecus[0].adapters, vec!["KL", "ELM", "A1", "P1"]);
        assert_eq!(ecus[2].name, "CAN Monitor / Vehicle Settings");
        assert_eq!(ecus[2].flags, vec!["DTC", "PRM", "ADJ"]);
        assert!(ecus[2].adapters.is_empty());
        assert_eq!(ecus[3].name, "CAN Setup / PROXI Alignment Procedure");
        assert_eq!(ecus[3].adapters, vec!["ELM"]);
        assert!(parse_multiecuscan_ecus_raw("Forum").is_empty());

        let parsed = parse_multiecuscan_json(
            r#"{"source":"https://multiecuscan.net","count":2,"vehicles":[
              {"vehicle":"Home","ecus_raw":"Forum"},
              {"vehicle":"Test Car","ecus_raw":"ECU A |INFO|DTC|PRM| KL 3-Pin ECU B |INFO|ACT| ELM A3"}]}"#,
        )
        .unwrap();
        assert_eq!(parsed.vehicles.len(), 2);
        assert_eq!(parsed.vehicles_with_ecus(), 1);
        assert_eq!(parsed.ecu_count(), 2);
        assert_eq!(parsed.find_vehicle("test car").unwrap().ecus[0].name, "ECU A");
        assert_eq!(parsed.vehicles_with_adapter("a3", 0).len(), 1);
        assert_eq!(parsed.search("ECU B", 0).len(), 1);
        assert_eq!(parsed.search("", 1).len(), 1);
        assert!(parse_multiecuscan_json("{}").is_err());

        for base in ["data/stellantis", "../../data/stellantis"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let data = load_multiecuscan(base).unwrap();
            assert_eq!(data.vehicles.len(), 520);
            assert_eq!(data.vehicles_with_ecus(), 519);
            assert_eq!(data.ecu_count(), 7203);
            let flags = data.flag_counts();
            assert_eq!(flags.get("DTC").copied(), Some(6316));
            assert_eq!(flags.get("PRM").copied(), Some(5770));
            assert_eq!(flags.get("ACT").copied(), Some(4333));
            assert_eq!(flags.get("DTC EX").copied(), Some(3283));
            assert_eq!(flags.get("ADJ").copied(), Some(4804));
            let adapters = data.adapter_counts();
            assert_eq!(adapters.get("ELM").copied(), Some(6323));
            assert_eq!(adapters.get("KL").copied(), Some(2141));
            assert_eq!(adapters.get("A3").copied(), Some(1323));
            assert_eq!(adapters.get("A1").copied(), Some(808));
            assert_eq!(adapters.get("P1").copied(), Some(493));
            assert_eq!(adapters.get("3-PIN").copied(), Some(392));
            let sx4 = data.find_vehicle("Suzuki SX4 2.0 DDiS").unwrap();
            assert_eq!(sx4.ecus.len(), 8);
            assert!(data.search("PROXI", 0).len() > 0);
            assert!(!data.vehicles_with_adapter("A3", 0).is_empty());
            assert_eq!(data.search("SX4", 0).len(), 2);
            eprintln!(
                "multiecuscan smoke: vehicles={} with_ecus={} ecus={} elm={} kl={}",
                data.vehicles.len(),
                data.vehicles_with_ecus(),
                data.ecu_count(),
                adapters.get("ELM").copied().unwrap_or(0),
                adapters.get("KL").copied().unwrap_or(0)
            );
            break;
        }
        assert!(load_multiecuscan("/no-such-multiecuscan-dir").is_err());
    }

    #[test]
    fn stellantis_obdb_new_models_and_simulator_smoke() {
        for base in ["data/stellantis", "../../data/stellantis"] {
            let dir = Path::new(base);
            if !dir.is_dir() {
                continue;
            }
            let repos = crate::obdb::load_obdb_repo_index(base).unwrap();
            assert_eq!(repos.len(), 112);
            let expected = [
                ("FIAT-500", 65usize, 70usize),
                ("FIAT-500e", 43, 280),
                ("FIAT-Panda", 53, 58),
                ("Opel-Corsa", 325, 557),
            ];
            for (name, commands, signals) in expected {
                let repo = repos
                    .iter()
                    .find(|r| r.repo == name)
                    .unwrap_or_else(|| panic!("missing OBDb repo {name}"));
                assert_eq!(repo.file, "signalsets/v3/default.json");
                assert_eq!(repo.commands, commands, "{name}");
                assert_eq!(repo.signals, signals, "{name}");
            }
            let corsa = repos.iter().find(|r| r.repo == "Opel-Corsa").unwrap();
            assert!(corsa.dids.contains(&"0xD402".to_string()));
            let sim = crate::ddt4all_ecu::simulate_read_did(0x6A2, 0x682, 0xD402).unwrap();
            assert!(!sim.is_empty());
            let p500e = repos.iter().find(|r| r.repo == "FIAT-500e").unwrap();
            assert!(p500e.dids.contains(&"0x1004".to_string()));
            eprintln!(
                "stellantis obdb smoke: repos={} corsa_cmds={} corsa_sigs={} sim={}B",
                repos.len(),
                corsa.commands,
                corsa.signals,
                sim.len()
            );
            break;
        }
    }
}
