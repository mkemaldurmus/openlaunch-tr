//! Automotive-9 manufacturer-specific DTC dictionaries (local data under
//! `data/automotive9/`; 10 brands, ~31k raw entries).
//!
//! Source: GitLab `GhostTypes/dtc-codes` JSON files (personal, non-commercial
//! use decision 2026-12-24). Each file is one manufacturer mapping
//! code → description.

use crate::json;
use crate::transport::{Error, Result};
use std::collections::BTreeMap;

/// Automotive-9 local DTC dictionaries:
/// manufacturer → normalized code → description.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Auto9Db {
    manufacturers: BTreeMap<String, BTreeMap<String, String>>,
    raw_entries: usize,
    skipped_entries: usize,
}

impl Auto9Db {
    /// Total number of loaded (manufacturer, code) entries.
    pub fn len(&self) -> usize {
        self.manufacturers.values().map(|m| m.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Raw JSON key/value entries seen before filtering/dedup.
    pub fn raw_entries(&self) -> usize {
        self.raw_entries
    }

    pub fn skipped_entries(&self) -> usize {
        self.skipped_entries
    }

    /// Manufacturer names in deterministic (alphabetical) order.
    pub fn manufacturer_names(&self) -> Vec<&str> {
        self.manufacturers.keys().map(String::as_str).collect()
    }

    /// Number of loaded codes for a manufacturer (case-insensitive).
    pub fn manufacturer_codes(&self, name: &str) -> Option<usize> {
        self.manufacturers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name.trim()))
            .map(|(_, codes)| codes.len())
    }

    /// Parse one manufacturer JSON file (`{"P1172": "description", ...}`).
    /// Keys are trimmed, quotes stripped, uppercased; entries without a
    /// digit or duplicates after normalization are skipped and counted.
    pub fn parse_json(manufacturer: &str, input: &str) -> Result<Self> {
        let manufacturer = manufacturer.trim();
        if manufacturer.is_empty() {
            return Err(Error::Protocol("automotive9: empty manufacturer name".into()));
        }
        let root = json::parse(input)
            .map_err(|e| Error::Protocol(format!("automotive9/{manufacturer}: {e}")))?;
        let Some(obj) = root.as_object() else {
            return Err(Error::Protocol(format!(
                "automotive9/{manufacturer}: expected a JSON object"
            )));
        };
        let mut chosen: BTreeMap<String, (u8, String)> = BTreeMap::new();
        let mut raw_entries = 0usize;
        let mut skipped = 0usize;
        for (raw_key, value) in obj {
            raw_entries += 1;
            let Some(desc) = value.as_str() else {
                return Err(Error::Protocol(format!(
                    "automotive9/{manufacturer}: value for key '{raw_key}' must be a string"
                )));
            };
            let raw_trim = raw_key.trim();
            let code = normalize_code(raw_key);
            if !code_is_valid(&code) {
                skipped += 1;
                continue;
            }
            // Prefer the canonical (non-quoted, already-uppercase) key when
            // both a quoted artifact and the real key exist.
            let rank = if raw_trim == code { 0u8 } else { 1u8 };
            match chosen.get(&code) {
                Some((old_rank, _)) if *old_rank <= rank => {
                    skipped += 1;
                }
                Some(_) => {
                    skipped += 1;
                    chosen.insert(code, (rank, desc.to_string()));
                }
                None => {
                    chosen.insert(code, (rank, desc.to_string()));
                }
            }
        }
        let codes = chosen
            .into_iter()
            .map(|(code, (_, desc))| (code, desc))
            .collect();
        let mut manufacturers = BTreeMap::new();
        manufacturers.insert(manufacturer.to_string(), codes);
        Ok(Auto9Db {
            manufacturers,
            raw_entries,
            skipped_entries: skipped,
        })
    }

    /// Merge another database into this one (same-manufacturer maps unite;
    /// existing entries win).
    pub fn merge(&mut self, other: &Auto9Db) {
        for (mfr, codes) in &other.manufacturers {
            let target_key = self
                .manufacturers
                .keys()
                .find(|k| k.eq_ignore_ascii_case(mfr))
                .cloned()
                .unwrap_or_else(|| mfr.clone());
            let target = self.manufacturers.entry(target_key).or_default();
            for (code, desc) in codes {
                target.entry(code.clone()).or_insert_with(|| desc.clone());
            }
        }
        self.raw_entries += other.raw_entries;
        self.skipped_entries += other.skipped_entries;
    }

    /// Load every `*.json` file in a directory; file stem = manufacturer.
    pub fn from_dir(dir: &str) -> Result<Self> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?;
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?;
            let path = entry.path();
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            if path.is_file() && is_json {
                files.push(path);
            }
        }
        files.sort();
        if files.is_empty() {
            return Err(Error::Protocol(format!(
                "automotive9: no .json files in directory {dir}"
            )));
        }
        let mut db = Auto9Db::default();
        for path in files {
            let input = std::fs::read_to_string(&path)
                .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
            let manufacturer = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let parsed = Auto9Db::parse_json(manufacturer, &input)
                .map_err(|e| Error::Protocol(format!("{}: {e}", path.display())))?;
            db.merge(&parsed);
        }
        Ok(db)
    }

    /// Load a single JSON file (manufacturer = file stem).
    pub fn parse_file(path: &str) -> Result<Self> {
        let input = std::fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
        let manufacturer = std::path::Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        Self::parse_json(manufacturer, &input)
    }

    /// Load a directory of manufacturer JSON files or a single JSON file.
    pub fn load(path: &str) -> Result<Self> {
        let meta = std::fs::metadata(path)
            .map_err(|e| Error::Io(format!("stat {path}: {e}")))?;
        if meta.is_dir() {
            Self::from_dir(path)
        } else {
            Self::parse_file(path)
        }
    }

    /// Case-insensitive manufacturer + normalized code lookup.
    pub fn lookup(&self, manufacturer: &str, code: &str) -> Option<&str> {
        let key = code.trim().trim_matches('"').trim().to_ascii_uppercase();
        self.manufacturers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(manufacturer.trim()))
            .and_then(|(_, codes)| codes.get(&key))
            .map(String::as_str)
    }

    /// Lookup returning the canonical manufacturer name and description.
    pub fn lookup_named(&self, manufacturer: &str, code: &str) -> Option<(&str, &str)> {
        let code_norm = code.trim().trim_matches('"').trim().to_ascii_uppercase();
        self.manufacturers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(manufacturer.trim()))
            .and_then(|(k, codes)| codes.get(&code_norm).map(|d| (k.as_str(), d.as_str())))
    }

    /// All manufacturers describing a code (alphabetical order).
    pub fn find_code(&self, code: &str) -> Vec<(&str, &str)> {
        let code_norm = code.trim().trim_matches('"').trim().to_ascii_uppercase();
        self.manufacturers
            .iter()
            .filter_map(|(mfr, codes)| {
                codes
                    .get(&code_norm)
                    .map(|desc| (mfr.as_str(), desc.as_str()))
            })
            .collect()
    }

    /// Lookup for a brand-pack id using the corporate brand mapping.
    pub fn lookup_for_brand(&self, brand: &str, code: &str) -> Option<(&str, &str)> {
        for manufacturer in brand_manufacturers(brand) {
            if let Some(found) = self.lookup_named(manufacturer, code) {
                return Some(found);
            }
        }
        None
    }
}

/// Normalize an Automotive-9 DTC key: trim, strip surrounding quotes,
/// uppercase.
pub fn normalize_code(raw: &str) -> String {
    raw.trim().trim_matches('"').trim().to_ascii_uppercase()
}

fn code_is_valid(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 16
        && code.chars().all(|c| c.is_ascii_alphanumeric())
        && code.chars().any(|c| c.is_ascii_digit())
}

/// Brand-pack id → Automotive-9 manufacturer names in priority order.
pub fn brand_manufacturers(brand: &str) -> Vec<&'static str> {
    match brand.trim().to_ascii_lowercase().as_str() {
        "vag" | "vw" | "volkswagen" | "audi" | "seat" | "skoda" | "cupra" | "porsche" => {
            vec!["Volkswagen"]
        }
        "fiat" => vec!["Fiat", "AlfaRomeo", "Chrysler"],
        "alfa" | "alfaromeo" | "alfa-romeo" => vec!["AlfaRomeo"],
        "chrysler" | "jeep" | "dodge" | "ram" | "stellantis" => vec!["Chrysler"],
        "ford" => vec!["Ford"],
        "opel" | "gm" | "chevrolet" | "cadillac" | "gmc" | "buick" | "vauxhall" => vec!["GM"],
        "bmw" | "mini" | "rolls-royce" => vec!["BMW"],
        "honda" | "acura" => vec!["Honda"],
        "nissan" | "infiniti" | "datsun" => vec!["Nissan"],
        "mitsubishi" => vec!["Mitsubishi"],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manufacturer_json_with_normalization_and_skips() {
        let input = r#"{
            "P1172": "Long trem fuel trim - at idle",
            "\"P2453": "quoted duplicate artifact",
            "P2453": "Canonical P2453 description",
            "1234": "Numeric code",
            "Press": "no digit artifact",
            "p0301": "lowercase existing"
        }"#;
        let db = Auto9Db::parse_json("Fiat", input).unwrap();
        assert_eq!(db.len(), 4);
        assert_eq!(db.raw_entries(), 6);
        assert_eq!(db.skipped_entries(), 2);
        assert_eq!(
            db.lookup("fiat", "p1172"),
            Some("Long trem fuel trim - at idle")
        );
        assert_eq!(
            db.lookup("FIAT", "P2453"),
            Some("Canonical P2453 description")
        );
        assert_eq!(db.lookup("Fiat", "1234"), Some("Numeric code"));
        assert_eq!(db.lookup("Fiat", "P0301"), Some("lowercase existing"));
        assert!(db.lookup("Fiat", "Press").is_none());
        assert_eq!(db.manufacturer_names(), vec!["Fiat"]);
        assert_eq!(db.manufacturer_codes("fiat"), Some(4));
        assert!(db.lookup("BMW", "P1172").is_none());
        assert!(Auto9Db::parse_json("", "{}").is_err());
        assert!(Auto9Db::parse_json("Fiat", "[]").is_err());
        assert!(Auto9Db::parse_json("Fiat", r#"{"P0301": 5}"#).is_err());
        assert!(Auto9Db::parse_json("Fiat", "not json").is_err());
    }

    #[test]
    fn loads_dir_and_file_and_maps_brands() {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-auto9-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Fiat.json"),
            r#"{"P1172":"Fiat long trim","P0301":"Fiat misfire"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("AlfaRomeo.json"),
            r#"{"P1172":"Alfa long trim"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("Volkswagen.json"),
            r#"{"00003":"Brake control unit","P0301":"VW misfire"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();

        let d = dir.to_string_lossy().to_string();
        let db = Auto9Db::from_dir(&d).unwrap();
        assert_eq!(db.len(), 5);
        assert_eq!(db.raw_entries(), 5);
        assert_eq!(db.skipped_entries(), 0);
        assert_eq!(
            db.manufacturer_names(),
            vec!["AlfaRomeo", "Fiat", "Volkswagen"]
        );
        assert_eq!(
            db.find_code("p1172"),
            vec![
                ("AlfaRomeo", "Alfa long trim"),
                ("Fiat", "Fiat long trim")
            ]
        );
        assert_eq!(
            db.find_code("P0301"),
            vec![("Fiat", "Fiat misfire"), ("Volkswagen", "VW misfire")]
        );
        assert!(db.find_code("P9999").is_empty());
        assert_eq!(
            db.lookup_for_brand("fiat", "P1172"),
            Some(("Fiat", "Fiat long trim"))
        );
        assert_eq!(
            db.lookup_for_brand("vag", "00003"),
            Some(("Volkswagen", "Brake control unit"))
        );
        assert_eq!(
            db.lookup_named("volkswagen", "P0301"),
            Some(("Volkswagen", "VW misfire"))
        );
        assert!(db.lookup_named("BMW", "P0301").is_none());
        assert!(db.lookup_for_brand("opel", "P0301").is_none());

        assert_eq!(brand_manufacturers("vag"), vec!["Volkswagen"]);
        assert_eq!(
            brand_manufacturers("fiat"),
            vec!["Fiat", "AlfaRomeo", "Chrysler"]
        );
        assert_eq!(brand_manufacturers("opel"), vec!["GM"]);
        assert_eq!(brand_manufacturers("bmw"), vec!["BMW"]);
        assert_eq!(brand_manufacturers("nissan"), vec!["Nissan"]);
        assert_eq!(brand_manufacturers("honda"), vec!["Honda"]);
        assert_eq!(brand_manufacturers("mitsubishi"), vec!["Mitsubishi"]);
        assert!(brand_manufacturers("renault").is_empty());

        // Single-file load uses the file stem as the manufacturer.
        let file = dir.join("AlfaRomeo.json");
        let f = file.to_string_lossy().to_string();
        let single = Auto9Db::load(&f).unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(single.manufacturer_names(), vec!["AlfaRomeo"]);
        assert_eq!(
            single.lookup("alfaromeo", "P1172"),
            Some("Alfa long trim")
        );

        // Merge two in-memory databases.
        let mut merged = Auto9Db::parse_json("Fiat", r#"{"P1172":"Fiat"}"#).unwrap();
        merged.merge(&Auto9Db::parse_json("Fiat", r#"{"P0301":"Fiat 2"}"#).unwrap());
        assert_eq!(merged.len(), 2);

        // Empty dir / missing path / malformed file errors.
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(Auto9Db::from_dir(&empty.to_string_lossy()).is_err());
        assert!(Auto9Db::load("/tmp/openlaunch-no-such-auto9-path").is_err());
        std::fs::write(dir.join("Broken.json"), "{not json").unwrap();
        assert!(Auto9Db::from_dir(&d).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
