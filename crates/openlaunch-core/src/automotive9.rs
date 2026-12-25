//! Automotive-9 manufacturer-specific DTC dictionaries (local data under
//! `data/automotive9/`; 10 brands, ~31k raw entries).
//!
//! Source: GitLab `GhostTypes/dtc-codes` JSON files (personal, non-commercial
//! use decision 2026-12-24). Each file is one manufacturer mapping
//! code → description.

use crate::json;
use crate::transport::{Error, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

    /// Load Automotive-9 dictionaries, then merge sibling local brand DTC
    /// directories when `auto9_path` is a directory.
    ///
    /// For `<data>/automotive9`, the data root is `<data>` and every
    /// existing directory in [`LOCAL_DTC_DIRS`] is merged under its mapped
    /// manufacturer key via [`Auto9Db::merge_local_dtc_dir`]. Missing local
    /// directories are ignored; official entries keep precedence over local
    /// entries. A single JSON file path is loaded unchanged without merging
    /// sibling directories.
    pub fn load_with_local_dirs(auto9_path: &str) -> Result<Self> {
        let mut db = Self::load(auto9_path)?;
        let path = Path::new(auto9_path);
        if !path.is_dir() {
            return Ok(db);
        }
        let Some(data_root) = path.parent() else {
            return Ok(db);
        };
        for (manufacturer, relative_dir) in LOCAL_DTC_DIRS {
            let local_dir = data_root.join(relative_dir);
            if local_dir.is_dir() {
                db.merge_local_dtc_dir(manufacturer, &local_dir.to_string_lossy())?;
            }
        }
        Ok(db)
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

    /// Recursively merge every `*.json` file under `dir` (any flexible
    /// format accepted by [`parse_flexible_json`]) into `manufacturer`.
    ///
    /// All merged codes are stored under `manufacturer` (case-insensitive
    /// reuse of an existing entry, else a new manufacturer). Existing
    /// entries from official Automotive-9 files win over local ones; within
    /// local files the first sorted file wins. Malformed/unreadable files are
    /// counted in [`LocalDtcStats::skipped_files`] and do not fail the merge.
    /// A missing/unreadable directory returns [`Error::Io`].
    pub fn merge_local_dtc_dir(
        &mut self,
        manufacturer: &str,
        dir: &str,
    ) -> Result<LocalDtcStats> {
        let manufacturer = manufacturer.trim();
        if manufacturer.is_empty() {
            return Err(Error::Protocol(
                "automotive9: empty local manufacturer".into(),
            ));
        }
        let mut files = Vec::new();
        collect_json_files(Path::new(dir), &mut files)?;
        files.sort();
        let mut stats = LocalDtcStats {
            dir: dir.to_string(),
            files: files.len(),
            ..LocalDtcStats::default()
        };
        let mut merged: BTreeMap<String, String> = BTreeMap::new();
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else {
                stats.skipped_files += 1;
                continue;
            };
            match parse_flexible_json(&text) {
                Ok(map) => {
                    stats.parsed_files += 1;
                    stats.raw_codes += map.len();
                    for (code, description) in map {
                        merged.entry(code).or_insert(description);
                    }
                }
                Err(_) => stats.skipped_files += 1,
            }
        }
        let target_key = self
            .manufacturers
            .keys()
            .find(|key| key.eq_ignore_ascii_case(manufacturer))
            .cloned()
            .unwrap_or_else(|| manufacturer.to_string());
        let target = self.manufacturers.entry(target_key).or_default();
        for (code, description) in merged {
            if let std::collections::btree_map::Entry::Vacant(slot) = target.entry(code) {
                slot.insert(description);
                stats.codes_added += 1;
            }
        }
        Ok(stats)
    }
}

/// Local brand DTC directories merged by [`Auto9Db::load_with_local_dirs`]
/// when the Automotive-9 path is a directory.
///
/// Each tuple maps an Automotive-9 manufacturer key to a directory relative
/// to the data root (`<data>/automotive9` -> `<data>`). Missing directories
/// are skipped. Local merges run after the official Automotive-9 load and
/// [`Auto9Db::merge_local_dtc_dir`] keeps existing codes, so official entries
/// always win over local entries. Peugeot/Citroen/DS share the PSA Diagbox
/// corpus under `stellantis/dtc/pypsadiag`.
pub const LOCAL_DTC_DIRS: &[(&str, &str)] = &[
    ("Hyundai", "hyundai/dtc"),
    ("Toyota", "toyota/dtc"),
    ("Mercedes", "mercedes/dtc"),
    ("Fiat", "stellantis/dtc"),
    ("Peugeot", "stellantis/dtc/pypsadiag"),
    ("Citroen", "stellantis/dtc/pypsadiag"),
    ("DS", "stellantis/dtc/pypsadiag"),
];

/// Result of merging one local flexible-format DTC directory into an
/// [`Auto9Db`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalDtcStats {
    /// Directory argument passed to [`Auto9Db::merge_local_dtc_dir`].
    pub dir: String,
    /// `.json` files discovered recursively (sorted).
    pub files: usize,
    /// Files whose flexible schema produced at least a valid JSON shape.
    pub parsed_files: usize,
    /// Files skipped (malformed JSON, wrong root type, unreadable).
    pub skipped_files: usize,
    /// Valid normalized codes seen across parsed files (before dedupe).
    pub raw_codes: usize,
    /// New codes actually inserted (existing manufacturer entries win).
    pub codes_added: usize,
}

impl LocalDtcStats {
    pub fn to_json(&self) -> json::Json {
        use json::Json;
        Json::Object(vec![
            ("dir".to_string(), Json::String(self.dir.clone())),
            ("files".to_string(), Json::Number(self.files as f64)),
            (
                "parsed_files".to_string(),
                Json::Number(self.parsed_files as f64),
            ),
            (
                "skipped_files".to_string(),
                Json::Number(self.skipped_files as f64),
            ),
            ("raw_codes".to_string(), Json::Number(self.raw_codes as f64)),
            (
                "codes_added".to_string(),
                Json::Number(self.codes_added as f64),
            ),
        ])
    }
}

fn flexible_description(value: &json::Json) -> Option<&str> {
    match value {
        json::Json::String(text) => Some(text.as_str()),
        json::Json::Object(_) => {
            for key in ["en", "name", "l_dsc", "s_dsc", "text", "description"] {
                if let Some(text) = value.get(key).and_then(json::Json::as_str) {
                    if !text.trim().is_empty() {
                        return Some(text);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn insert_flexible_code(out: &mut BTreeMap<String, String>, raw_code: &str, description: &str) {
    let code = normalize_code(raw_code);
    let description = description.trim();
    if !code_is_valid(&code) || description.is_empty() {
        return;
    }
    out.entry(code).or_insert_with(|| description.to_string());
}

fn ingest_code_map(value: &json::Json, out: &mut BTreeMap<String, String>) {
    let Some(entries) = value.as_object() else {
        return;
    };
    for (raw_code, entry) in entries {
        if raw_code.starts_with('_') {
            continue;
        }
        if let Some(description) = flexible_description(entry) {
            insert_flexible_code(out, raw_code, description);
        }
    }
}

/// Parse a local DTC JSON file in any of the community formats used under
/// `data/*/dtc/`:
///
/// * flat map `{"P0301": "…"}` (`kierandrewett/obd`, `ford`, `carlab`-style)
/// * wrapper `{"dtcs": {"P1100": "…"}}` (`libre`)
/// * wrapper `{"codes": {"P1100": {"en": "…", …}}}` (`parhipov`, `hyundai`)
/// * object map `{"B1000": {"name": "…"}}` (`pypsadiag`)
/// * nested `{"dictionaries": {"name": {"P0300": "…"}}}` (`carlab/vaz-dtc`)
/// * arrays `[{"dtc": "...", "l_dsc": "..."}]` (Battery-Emulator),
///   `[{"code": "...", "text": "..."}]` (opendiag)
///
/// Codes are normalized with [`normalize_code`] and validated with the same
/// rule as Automotive-9 files; entries without a description or without a
/// digit in the code are ignored. Meta keys starting with `_` or known wrapper
/// keys are never treated as DTC codes. Returns a deterministic map.
pub fn parse_flexible_json(input: &str) -> Result<BTreeMap<String, String>> {
    let root = json::parse(input)?;
    let mut out = BTreeMap::new();
    match &root {
        json::Json::Array(items) => {
            for item in items {
                let Some(_) = item.as_object() else {
                    continue;
                };
                let code = match item.get("dtc") {
                    Some(json::Json::String(text)) => text.as_str(),
                    Some(_) => "",
                    None => item
                        .get("code")
                        .and_then(json::Json::as_str)
                        .unwrap_or(""),
                };
                if code.trim().is_empty() {
                    continue;
                }
                let description = ["l_dsc", "s_dsc", "text", "description", "name"]
                    .iter()
                    .find_map(|key| item.get(key).and_then(json::Json::as_str))
                    .unwrap_or("");
                insert_flexible_code(&mut out, code, description);
            }
        }
        json::Json::Object(_) => {
            if let Some(codes) = root.get("codes") {
                ingest_code_map(codes, &mut out);
            } else if let Some(dtcs) = root.get("dtcs") {
                ingest_code_map(dtcs, &mut out);
            } else if let Some(dictionaries) = root.get("dictionaries").and_then(json::Json::as_object)
            {
                for (_, table) in dictionaries {
                    ingest_code_map(table, &mut out);
                }
            } else {
                ingest_code_map(&root, &mut out);
            }
        }
        _ => {
            return Err(Error::Protocol(
                "flexible dtc json: root must be an object or array".into(),
            ));
        }
    }
    Ok(out)
}

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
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
        if meta.is_dir() {
            collect_json_files(&path, out)?;
        } else if meta.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            out.push(path);
        }
    }
    Ok(())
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
        "renault" | "alpine" | "rsm" | "mobilize" => vec!["Renault"],
        "dacia" => vec!["Dacia"],
        "toyota" | "lexus" | "daihatsu" => vec!["Toyota"],
        "hyundai" | "kia" | "genesis" => vec!["Hyundai"],
        "mercedes" | "mercedes-benz" | "daimler" | "smart" | "maybach" => vec!["Mercedes"],
        "lada" | "vaz" => vec!["Lada"],
        "subaru" => vec!["Subaru"],
        "suzuki" => vec!["Suzuki"],
        "volvo" => vec!["Volvo"],
        "polestar" => vec!["Polestar"],
        "land-rover" | "land rover" | "jlr" => vec!["LandRover"],
        "jaguar" => vec!["Jaguar"],
        "tesla" => vec!["Tesla"],
        "byd" => vec!["BYD"],
        "mg" => vec!["MG"],
        "chery" | "omoda" | "jaecoo" => vec!["Chery"],
        "geely" => vec!["Geely"],
        "gwm" | "haval" | "tank" | "ora" => vec!["GWM"],
        "hongqi" => vec!["Hongqi"],
        "rivian" => vec!["Rivian"],
        "tata" => vec!["Tata"],
        "peugeot" => vec!["Peugeot"],
        "citroen" | "citroën" => vec!["Citroen"],
        "ds" => vec!["DS"],
        "lancia" => vec!["Lancia"],
        "maserati" => vec!["Maserati"],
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
        assert_eq!(brand_manufacturers("renault"), vec!["Renault"]);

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

    #[test]
    fn flexible_json_parser_handles_all_local_schemas() {
        // Flat map (kierandrewett).
        let flat = parse_flexible_json(
            r#"{"P1100":"BARO Sensor Circuit","\"B0101":"Quoted artifact","junk":"no digit"}"#,
        )
        .unwrap();
        assert_eq!(flat.get("P1100").map(String::as_str), Some("BARO Sensor Circuit"));
        assert_eq!(flat.get("B0101").map(String::as_str), Some("Quoted artifact"));
        assert_eq!(flat.len(), 2, "{flat:?}");

        // dtcs wrapper (libre).
        let libre = parse_flexible_json(r#"{"dtcs":{"P1120":"Accelerator Pedal Position"}}"#).unwrap();
        assert_eq!(libre.get("P1120").map(String::as_str), Some("Accelerator Pedal Position"));

        // codes wrapper with en/name objects (parhipov / hyundai).
        let codes = parse_flexible_json(
            r#"{"set":"x","codes":{"P1102":{"en":"HO2S11 Heater High","ru":"..."},"P0301":{"name":"Misfire"}}}"#,
        )
        .unwrap();
        assert_eq!(codes.get("P1102").map(String::as_str), Some("HO2S11 Heater High"));
        assert_eq!(codes.get("P0301").map(String::as_str), Some("Misfire"));
        assert_eq!(codes.len(), 2);

        // Object map with name + _comment (pypsadiag).
        let psa = parse_flexible_json(
            r#"{"_comment":{"name":"ignore"},"B1000":{"name":"Parking ECU fault"},"B1003":{"name":""}}"#,
        )
        .unwrap();
        assert_eq!(psa.get("B1000").map(String::as_str), Some("Parking ECU fault"));
        assert_eq!(psa.len(), 1);

        // Nested dictionaries (carlab VAZ).
        let carlab = parse_flexible_json(
            r#"{"source":"x","dictionaries":{"A":{"P0301":"Цилиндр 1"},"B":{"P0302":"Цилиндр 2"},"unique_codes":["P0301"]}}"#,
        )
        .unwrap();
        assert_eq!(carlab.get("P0301").map(String::as_str), Some("Цилиндр 1"));
        assert_eq!(carlab.get("P0302").map(String::as_str), Some("Цилиндр 2"));
        assert_eq!(carlab.len(), 2);

        // Array dtc/l_dsc (Battery-Emulator).
        let be = parse_flexible_json(
            r#"[{"dtc":"P0A0D","l_dsc":"Interlock fault"},{"dtc":"B110811","s_dsc":"Short"},{"dtc":"","l_dsc":"skip"}]"#,
        )
        .unwrap();
        assert_eq!(be.get("P0A0D").map(String::as_str), Some("Interlock fault"));
        assert_eq!(be.get("B110811").map(String::as_str), Some("Short"));
        assert_eq!(be.len(), 2);

        // Array code/text (opendiag) and numeric code without dtc skipped.
        let od = parse_flexible_json(
            r#"[{"code":"B1000","text":"Centre airbag sensor"},{"code":132864,"dtc":"","l_dsc":"skip"}]"#,
        )
        .unwrap();
        assert_eq!(od.get("B1000").map(String::as_str), Some("Centre airbag sensor"));
        assert_eq!(od.len(), 1);

        // Wrong roots / malformed JSON error.
        assert!(parse_flexible_json("123").is_err());
        assert!(parse_flexible_json("{not json").is_err());
    }

    #[test]
    fn merge_local_dtc_dir_merges_sorted_and_tolerates_bad_files() {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-auto9-local-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::write(
            dir.join("a.json"),
            r#"{"P1100":"Local A","P1101":"Local A1"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("nested").join("b.json"),
            r#"[{"dtc":"P1100","l_dsc":"Local B duplicate"},{"dtc":"P1102","l_dsc":"Local B2"}]"#,
        )
        .unwrap();
        std::fs::write(dir.join("broken.json"), "{not json").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();

        let mut db = Auto9Db::parse_json("Toyota", r#"{"P1100":"Official Toyota"}"#).unwrap();
        let stats = db.merge_local_dtc_dir("toyota", &dir.to_string_lossy()).unwrap();
        assert_eq!(stats.files, 3);
        assert_eq!(stats.parsed_files, 2);
        assert_eq!(stats.skipped_files, 1);
        assert_eq!(stats.raw_codes, 4);
        assert_eq!(stats.codes_added, 2);
        assert_eq!(db.lookup("toyota", "P1100"), Some("Official Toyota"));
        assert_eq!(db.lookup("toyota", "P1101"), Some("Local A1"));
        assert_eq!(db.lookup("toyota", "P1102"), Some("Local B2"));
        // Previous brand mapping for Automotive-9-only manufacturers still intact.
        assert_eq!(brand_manufacturers("toyota"), vec!["Toyota"]);
        assert_eq!(brand_manufacturers("mercedes-benz"), vec!["Mercedes"]);
        assert_eq!(brand_manufacturers("land-rover"), vec!["LandRover"]);
        assert_eq!(brand_manufacturers("byd"), vec!["BYD"]);
        assert_eq!(brand_manufacturers("peugeot"), vec!["Peugeot"]);

        // New manufacturer created when missing.
        let mut fresh = Auto9Db::default();
        let s2 = fresh.merge_local_dtc_dir("Lada", &dir.to_string_lossy()).unwrap();
        assert_eq!(s2.codes_added, 3);
        assert_eq!(fresh.lookup("lada", "P1100"), Some("Local A"));

        // Missing dir is Io; empty manufacturer is Protocol.
        assert!(fresh.merge_local_dtc_dir("Lada", "/no-such-local-dtc-dir").is_err());
        assert!(fresh.merge_local_dtc_dir("  ", &dir.to_string_lossy()).is_err());

        // Real data smoke (optional; early-returns when data is absent).
        for base in ["data", "../../data"] {
            let toyota = Path::new(base).join("toyota").join("dtc");
            if toyota.is_dir() {
                let mut real = Auto9Db::load(&Path::new(base).join("automotive9").to_string_lossy())
                    .unwrap_or_default();
                let t = real
                    .merge_local_dtc_dir("Toyota", &toyota.to_string_lossy())
                    .unwrap();
                assert!(t.files >= 4 && t.parsed_files >= 4, "{t:?}");
                assert!(t.codes_added > 100, "{t:?}");
                let total: usize = real.len();
                assert!(total > 5000, "expected official + local Toyota codes, got {total}");
                eprintln!("local dtc smoke: toyota {t:?} combined={total}");
                let psa = Path::new(base).join("stellantis").join("dtc");
                let st = parse_flexible_json(
                    &std::fs::read_to_string(psa.join("pypsadiag").join("INJ.json")).unwrap(),
                )
                .unwrap();
                assert!(st.len() > 100, "pypsadiag INJ parsed {}", st.len());
                break;
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_with_local_dirs_merges_sibling_brand_dirs_and_keeps_official_priority() {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-auto9-load-local-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let official = data.join("automotive9");
        let hyundai = data.join("hyundai").join("dtc");
        let toyota = data.join("toyota").join("dtc");
        let mercedes = data.join("mercedes").join("dtc");
        let stellantis_fiat = data.join("stellantis").join("dtc").join("kierandrewett");
        let stellantis_psa = data.join("stellantis").join("dtc").join("pypsadiag");
        for dir in [
            &official,
            &hyundai,
            &toyota,
            &mercedes,
            &stellantis_fiat,
            &stellantis_psa,
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(
            official.join("Fiat.json"),
            r#"{"P1105":"Official Fiat altitude","P9100":"Official Fiat precedence"}"#,
        )
        .unwrap();
        std::fs::write(
            official.join("Ford.json"),
            r#"{"P0301":"Official Ford misfire"}"#,
        )
        .unwrap();
        std::fs::write(
            hyundai.join("hyundai.json"),
            r#"{"codes":{"P1102":{"en":"Local Hyundai HO2S high"}}}"#,
        )
        .unwrap();
        std::fs::write(
            toyota.join("toyota.json"),
            r#"{"dtcs":{"P1100":"Local Toyota BARO"}}"#,
        )
        .unwrap();
        std::fs::write(
            toyota.join("airbag.json"),
            r#"[{"dtc":"B0101","l_dsc":"Local Toyota airbag"}]"#,
        )
        .unwrap();
        std::fs::write(
            mercedes.join("mercedes.json"),
            r#"{"P1105":"Local Mercedes pressure"}"#,
        )
        .unwrap();
        std::fs::write(
            stellantis_fiat.join("fiat.json"),
            r#"{"P1105":"Local Fiat shadowed","P9100":"Local Fiat shadowed","B2253":"Local Fiat lock"}"#,
        )
        .unwrap();
        std::fs::write(
            stellantis_psa.join("BSI.json"),
            r#"{"_comment":{"name":"ignore"},"B1000":{"name":"Local PSA parking ECU"}}"#,
        )
        .unwrap();

        let auto9 = official.to_string_lossy().to_string();
        let db = Auto9Db::load_with_local_dirs(&auto9).unwrap();
        // Official entries are loaded and win over local duplicates.
        assert_eq!(db.lookup("Ford", "P0301"), Some("Official Ford misfire"));
        assert_eq!(db.lookup("Fiat", "P1105"), Some("Official Fiat altitude"));
        assert_eq!(db.lookup("Fiat", "P9100"), Some("Official Fiat precedence"));
        // Local dialects fill each mapped manufacturer.
        assert_eq!(
            db.lookup("Hyundai", "P1102"),
            Some("Local Hyundai HO2S high")
        );
        assert_eq!(
            db.lookup_for_brand("hyundai", "P1102"),
            Some(("Hyundai", "Local Hyundai HO2S high"))
        );
        assert_eq!(db.lookup("Toyota", "P1100"), Some("Local Toyota BARO"));
        assert_eq!(db.lookup("Toyota", "B0101"), Some("Local Toyota airbag"));
        assert_eq!(
            db.lookup_for_brand("toyota", "P1100"),
            Some(("Toyota", "Local Toyota BARO"))
        );
        assert_eq!(
            db.lookup("Mercedes", "P1105"),
            Some("Local Mercedes pressure")
        );
        assert_eq!(
            db.lookup_for_brand("mercedes-benz", "P1105"),
            Some(("Mercedes", "Local Mercedes pressure"))
        );
        assert_eq!(db.lookup("Fiat", "B2253"), Some("Local Fiat lock"));
        // Fiat merges all of stellantis/dtc; PSA aliases merge pypsadiag.
        assert_eq!(db.lookup("Fiat", "B1000"), Some("Local PSA parking ECU"));
        assert_eq!(
            db.lookup_for_brand("peugeot", "B1000"),
            Some(("Peugeot", "Local PSA parking ECU"))
        );
        assert_eq!(
            db.lookup_for_brand("citroen", "B1000"),
            Some(("Citroen", "Local PSA parking ECU"))
        );
        assert_eq!(
            db.lookup_for_brand("ds", "B1000"),
            Some(("DS", "Local PSA parking ECU"))
        );
        // Cross-manufacturer lookup (used by `dtc-code`) includes local brands.
        assert_eq!(
            db.find_code("p1102"),
            vec![("Hyundai", "Local Hyundai HO2S high")]
        );
        assert_eq!(
            db.find_code("B1000"),
            vec![
                ("Citroen", "Local PSA parking ECU"),
                ("DS", "Local PSA parking ECU"),
                ("Fiat", "Local PSA parking ECU"),
                ("Peugeot", "Local PSA parking ECU"),
            ]
        );

        // Missing sibling dirs are ignored cleanly.
        let minimal = root.join("minimal");
        std::fs::create_dir_all(minimal.join("automotive9")).unwrap();
        std::fs::write(
            minimal.join("automotive9").join("Fiat.json"),
            r#"{"P1105":"Minimal Fiat"}"#,
        )
        .unwrap();
        let minimal_path = minimal.join("automotive9");
        let small = Auto9Db::load_with_local_dirs(&minimal_path.to_string_lossy()).unwrap();
        assert_eq!(small.len(), 1);
        assert_eq!(small.manufacturer_names(), vec!["Fiat"]);
        assert_eq!(small.lookup("Fiat", "P1105"), Some("Minimal Fiat"));

        // Single-file path keeps load() behavior and does not merge siblings.
        let single_path = official.join("Fiat.json");
        let single = Auto9Db::load_with_local_dirs(&single_path.to_string_lossy()).unwrap();
        assert_eq!(single.len(), 2);
        assert_eq!(single.manufacturer_names(), vec!["Fiat"]);
        assert_eq!(
            single.lookup("Fiat", "P1105"),
            Some("Official Fiat altitude")
        );
        assert!(single.lookup("Fiat", "B2253").is_none());
        assert!(single.lookup("Fiat", "B1000").is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn load_with_local_dirs_real_data_smoke() {
        for base in ["data", "../../data"] {
            let auto9 = Path::new(base).join("automotive9");
            if !auto9.is_dir() {
                continue;
            }
            let db = Auto9Db::load_with_local_dirs(&auto9.to_string_lossy()).unwrap();
            assert!(
                db.manufacturer_codes("Hyundai").is_some_and(|n| n >= 261),
                "Hyundai codes missing"
            );
            assert!(
                db.manufacturer_codes("Toyota").is_some_and(|n| n >= 929),
                "Toyota codes missing"
            );
            assert!(
                db.manufacturer_codes("Mercedes").is_some_and(|n| n >= 334),
                "Mercedes codes missing"
            );
            assert_eq!(
                db.lookup_for_brand("hyundai", "P1102"),
                Some(("Hyundai", "HO2S11 Heater Circuit High Voltage"))
            );
            assert_eq!(
                db.lookup_for_brand("toyota", "B0101"),
                Some((
                    "Toyota",
                    "Open in Driver-Side Air Bag Module Squib Circuit/14"
                ))
            );
            assert_eq!(
                db.lookup_for_brand("mercedes", "P1105"),
                Some(("Mercedes", "Atmospheric pressure sensor in control module"))
            );
            assert_eq!(
                db.lookup_for_brand("mercedes-benz", "B1000"),
                Some((
                    "Mercedes",
                    "HRA Headlamp range adjustment: Supply voltage of the control unit is too low (undervoltage)"
                ))
            );
            // Official Fiat entry wins over the local Stellantis copy.
            assert_eq!(db.lookup("Fiat", "P1105"), Some("Altitude sensor"));
            assert_eq!(
                db.lookup("Fiat", "B2253"),
                Some("Circuito bloccaggio cortocircuito verso positivo")
            );
            assert_eq!(
                db.lookup_for_brand("fiat", "B1000"),
                Some((
                    "Fiat",
                    "Parking assistance ECU calibration downloading fault"
                ))
            );
            for brand in ["peugeot", "citroen", "ds"] {
                assert_eq!(
                    db.lookup_for_brand(brand, "B1000").map(|(_, desc)| desc),
                    Some("Parking assistance ECU calibration downloading fault")
                );
            }
            assert!(db
                .find_code("P1102")
                .iter()
                .any(|(manufacturer, _)| *manufacturer == "Hyundai"));
            let names = db.manufacturer_names();
            for expected in [
                "Hyundai", "Toyota", "Mercedes", "Fiat", "Peugeot", "Citroen", "DS",
            ] {
                assert!(names.contains(&expected), "missing {expected} in {names:?}");
            }
            eprintln!(
                "load_with_local_dirs smoke: total={} names={names:?}",
                db.len()
            );
            return;
        }
    }
}
