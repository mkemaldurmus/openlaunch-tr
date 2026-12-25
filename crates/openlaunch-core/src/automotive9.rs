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
        for (manufacturer, relative_file) in LOCAL_DTC_FILES {
            let local_file = data_root.join(relative_file);
            if local_file.is_file() {
                db.merge_local_dtc_file(manufacturer, &local_file.to_string_lossy())?;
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

    /// Recursively merge every local DTC data file under `dir`: flexible
    /// JSON (`*.json`, see [`parse_flexible_json`]) plus tab-separated
    /// driveforgelabs tables (`*.tsv`: `code<TAB>make<TAB>description<TAB>source`)
    /// and dsoprea/driveforgelabs two-column text tables (`*.txt`:
    /// `code<TAB>description`). License/readme/notice files are ignored.
    ///
    /// All merged codes are stored under `manufacturer` (case-insensitive
    /// reuse of an existing entry, else a new manufacturer). Existing
    /// entries from official Automotive-9 files win over local ones; within
    /// local files the first sorted file wins. Malformed/unreadable files
    /// (including text tables with no valid code rows) are counted in
    /// [`LocalDtcStats::skipped_files`] and do not fail the merge. A
    /// missing/unreadable directory returns [`Error::Io`].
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
        collect_local_dtc_files(Path::new(dir), &mut files)?;
        files.sort();
        self.merge_local_dtc_paths(manufacturer, dir, files)
    }

    /// Merge one local DTC data file (`.json`, `.tsv` or `.txt` table) into
    /// `manufacturer`.
    ///
    /// Used by [`Auto9Db::load_with_local_dirs`] for shared multi-brand
    /// directories (`global/dtc`, `ev/dtc`, `rising/dtc`) where merging the
    /// whole directory under every brand would mis-attribute codes. Existing
    /// (official or earlier local) entries keep precedence.
    pub fn merge_local_dtc_file(
        &mut self,
        manufacturer: &str,
        path: &str,
    ) -> Result<LocalDtcStats> {
        let manufacturer = manufacturer.trim();
        if manufacturer.is_empty() {
            return Err(Error::Protocol(
                "automotive9: empty local manufacturer".into(),
            ));
        }
        let file = Path::new(path);
        if !file.is_file() {
            return Err(Error::Io(format!(
                "read local dtc file {}: not a file",
                file.display()
            )));
        }
        self.merge_local_dtc_paths(manufacturer, path, vec![file.to_path_buf()])
    }

    fn merge_local_dtc_paths(
        &mut self,
        manufacturer: &str,
        label: &str,
        files: Vec<PathBuf>,
    ) -> Result<LocalDtcStats> {
        let mut stats = LocalDtcStats {
            dir: label.to_string(),
            files: files.len(),
            ..LocalDtcStats::default()
        };
        let mut merged: BTreeMap<String, String> = BTreeMap::new();
        for path in files {
            let Ok(text) = read_local_dtc_text(&path) else {
                stats.skipped_files += 1;
                continue;
            };
            let parsed = match path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_ascii_lowercase())
                .as_deref()
            {
                Some("tsv") | Some("txt") => parse_local_dtc_table(&text),
                _ => parse_flexible_json(&text),
            };
            match parsed {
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
///
/// Pure brand directories are merged recursively (JSON + TSV/TXT tables).
/// Shared mixed-brand directories (`global/dtc`, `ev/dtc`, `rising/dtc`) are
/// merged per file via [`LOCAL_DTC_FILES`] instead so each dictionary keeps
/// its own brand key.
pub const LOCAL_DTC_DIRS: &[(&str, &str)] = &[
    ("Hyundai", "hyundai/dtc"),
    ("Toyota", "toyota/dtc"),
    ("Mercedes", "mercedes/dtc"),
    ("Peugeot", "stellantis/dtc/pypsadiag"),
    ("Citroen", "stellantis/dtc/pypsadiag"),
    ("DS", "stellantis/dtc/pypsadiag"),
    ("BMW", "bmw/dtc"),
    ("Honda", "honda/dtc"),
    ("Volkswagen", "vag/dtc"),
    ("GM", "gm/dtc"),
    ("Nissan", "nissan/dtc"),
    ("Mitsubishi", "mitsubishi/dtc"),
    ("Lada", "lada/dtc"),
];

/// Shared multi-brand local DTC files merged by
/// [`Auto9Db::load_with_local_dirs`] via [`Auto9Db::merge_local_dtc_file`].
///
/// Each tuple is `(manufacturer, path relative to the data root)`; missing
/// files are skipped. Official Automotive-9 entries keep precedence. JSON
/// files use the flexible schemas accepted by [`parse_flexible_json`] (flat
/// maps, `codes`/`dtcs` wrappers, `{dtc, l_dsc}` arrays, etc.); `.tsv` and
/// `.txt` files use the tab-separated code/description tables described on
/// [`Auto9Db::merge_local_dtc_dir`].
pub const LOCAL_DTC_FILES: &[(&str, &str)] = &[
    // global/dtc: jaguar, land rover, subaru, suzuki, volvo, tesla.
    ("Jaguar", "global/dtc/dalathegreat_jaguar_ipace_dtc.json"),
    ("Jaguar", "global/dtc/kierandrewett_jaguar.json"),
    ("Jaguar", "global/dtc/driveforgelabs_jaguar.tsv"),
    ("Jaguar", "global/dtc/dsoprea_jaguar.txt"),
    ("LandRover", "global/dtc/kierandrewett_landrover.json"),
    ("LandRover", "global/dtc/dsoprea_landrover.txt"),
    ("Subaru", "global/dtc/kierandrewett_subaru.json"),
    ("Subaru", "global/dtc/parhipov_subaru.json"),
    ("Subaru", "global/dtc/driveforgelabs_subaru.tsv"),
    ("Subaru", "global/dtc/dsoprea_subaru.txt"),
    ("Suzuki", "global/dtc/kierandrewett_suzuki.json"),
    ("Suzuki", "global/dtc/parhipov_suzuki.json"),
    ("Suzuki", "global/dtc/driveforgelabs_suzuki.tsv"),
    ("Volvo", "global/dtc/kierandrewett_volvo.json"),
    ("Volvo", "global/dtc/dalathegreat_volvo_SPA_dtc.json"),
    ("Tesla", "global/dtc/dalathegreat_tesla_model3y_dtc.json"),
    // ev/dtc: leaf/ariya nissan dictionaries + renault zoe / dacia spring.
    ("Nissan", "ev/dtc/kierandrewett/nissan.json"),
    ("Nissan", "ev/dtc/parhipov/nissan.json"),
    ("Nissan", "ev/dtc/libre-diagnostic/nissan.json"),
    ("Nissan", "ev/dtc/battery-emulator/nissan_ariya.json"),
    ("Nissan", "ev/dtc/battery-emulator/nissan_leaf_dtc.json"),
    ("Renault", "ev/dtc/battery-emulator/renault_zoe_gen1_dtc.json"),
    ("Renault", "ev/dtc/battery-emulator/renault_zoe_gen2_dtc.json"),
    ("Dacia", "ev/dtc/battery-emulator/cmfa_dacia_spring_renault_kze_dtc.json"),
    // rising/dtc: BYD Atto 3 + MG battery-emulator dictionaries.
    ("BYD", "rising/dtc/battery-emulator/byd_atto3_dtc.json"),
    ("MG", "rising/dtc/battery-emulator/mg_dtc.json"),
    // ford/dtc is a mixed Ford + Mazda directory; keep ownership separate.
    ("Ford", "ford/dtc/battery-emulator-ford-mache.json"),
    ("Ford", "ford/dtc/ford.json"),
    ("Ford", "ford/dtc/libre-ford.json"),
    ("Ford", "ford/dtc/parhipov-ford.json"),
    ("Mazda", "ford/dtc/libre-mazda.json"),
    ("Mazda", "ford/dtc/mazda.json"),
    ("Mazda", "ford/dtc/parhipov-mazda.json"),
    // stellantis/dtc/kierandrewett carries several Stellantis marques.
    ("AlfaRomeo", "stellantis/dtc/kierandrewett/alfa-romeo.json"),
    ("Chrysler", "stellantis/dtc/kierandrewett/chrysler.json"),
    ("Chrysler", "stellantis/dtc/kierandrewett/dodge.json"),
    ("Chrysler", "stellantis/dtc/kierandrewett/jeep.json"),
    ("Citroen", "stellantis/dtc/kierandrewett/citroen.json"),
    ("Fiat", "stellantis/dtc/kierandrewett/fiat.json"),
    ("GM", "stellantis/dtc/kierandrewett/opel.json"),
    ("Peugeot", "stellantis/dtc/kierandrewett/peugeot.json"),
    // PSA-RE YAML converted locally by tools/import_psa_re.py (Apache-2.0;
    // generated files live under gitignored data/, missing files are skipped).
    ("Peugeot", "stellantis/psa-re-parsed/dtc/peugeot.json"),
    ("Citroen", "stellantis/psa-re-parsed/dtc/citroen.json"),
    ("DS", "stellantis/psa-re-parsed/dtc/ds.json"),
    ("GM", "stellantis/psa-re-parsed/dtc/opel.json"),
    ("Fiat", "stellantis/psa-re-parsed/dtc/fiat.json"),
    ("Mitsubishi", "stellantis/psa-re-parsed/dtc/mitsubishi.json"),
    ("Toyota", "stellantis/psa-re-parsed/dtc/toyota.json"),
];

fn read_local_dtc_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(decode_local_dtc_text(&bytes))
}

/// Decode local DTC data-file bytes with a safe fallback chain:
/// UTF-16 BOM -> UTF-8 (BOM stripped) -> cp1252 (covers Windows legacy
/// corpora; undefined bytes map to their Latin-1 control code points).
fn decode_local_dtc_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16_units(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16_units(&bytes[2..], false);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
        Err(_) => decode_cp1252(bytes),
    }
}

fn decode_utf16_units(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
        .trim_start_matches('\u{feff}')
        .to_string()
}

fn decode_cp1252(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}',
        '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}',
        '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}',
        '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}',
        '\u{017E}', '\u{0178}',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if (0x80..=0x9F).contains(&byte) {
            out.push(HIGH[(byte - 0x80) as usize]);
        } else {
            out.push(byte as char);
        }
    }
    out
}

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
    if !flexible_code_is_valid(&code) || description.is_empty() {
        return;
    }
    out.entry(code).or_insert_with(|| description.to_string());
}

/// Flexible local dictionaries also include proprietary identifiers with
/// underscores (for example Battery-Emulator `BMS_a001` Tesla codes); keep
/// the same guard rails as [`code_is_valid`] otherwise.
fn flexible_code_is_valid(code: &str) -> bool {
    code_is_valid(code)
        || (!code.is_empty()
            && code.len() <= 16
            && code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && code.chars().any(|c| c.is_ascii_digit()))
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
                    Some(json::Json::String(text)) if !text.trim().is_empty() => {
                        text.trim().to_string()
                    }
                    _ => match item.get("code") {
                        Some(json::Json::String(text)) if !text.trim().is_empty() => {
                            text.trim().to_string()
                        }
                        Some(json::Json::Number(n))
                            if n.is_finite() && *n >= 0.0 && *n <= 0xFFFF_FFFFu32 as f64 =>
                        {
                            // Battery-Emulator numeric codes are the raw
                            // 24-bit fault value; BMW prints them as 6 hex
                            // digits (e.g. 132864 -> 020700).
                            format!("{:06X}", *n as u64)
                        }
                        _ => String::new(),
                    },
                };
                if code.is_empty() {
                    continue;
                }
                let description = ["l_dsc", "s_dsc", "text", "description", "name"]
                    .iter()
                    .find_map(|key| item.get(key).and_then(json::Json::as_str))
                    .unwrap_or("");
                insert_flexible_code(&mut out, &code, description);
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

/// Parse a tab-separated local DTC table (driveforgelabs TSV:
/// `code<TAB>make<TAB>description<TAB>source`; dsoprea/driveforgelabs TXT:
/// `code<TAB>description`). Blank lines, `#`/`;` comments and header lines
/// without a valid code are ignored. Returns an error when the file has no
/// valid code row (so notes/license-like text files count as skipped).
fn parse_local_dtc_table(text: &str) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut saw_valid = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let mut fields = line.split('\t');
        let raw_code = fields.next().unwrap_or("");
        let second = fields.next();
        let third = fields.next();
        let raw_description = match (second, third) {
            (Some(_make), Some(description)) => description,
            (Some(description), None) => description,
            _ => continue,
        };
        let code = normalize_code(raw_code);
        let description = raw_description.trim();
        if !flexible_code_is_valid(&code) || description.is_empty() {
            continue;
        }
        out.entry(code).or_insert_with(|| description.to_string());
        saw_valid = true;
    }
    if !saw_valid {
        return Err(Error::Protocol(
            "local dtc table: no valid code rows".into(),
        ));
    }
    Ok(out)
}

fn is_local_dtc_doc(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "license", "licence", "copying", "notice", "readme", "changelog",
        "attribution", "authors", "contributing", "security",
    ];
    if PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) {
        return true;
    }
    ["license", "licence", "copyright", "readme", "changelog", "notice"]
        .iter()
        .any(|token| lower.contains(token))
}

fn collect_local_dtc_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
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
            collect_local_dtc_files(&path, out)?;
        } else if meta.is_file() {
            let supported = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("json")
                        || ext.eq_ignore_ascii_case("tsv")
                        || ext.eq_ignore_ascii_case("txt")
                });
            if supported && !is_local_dtc_doc(&path) {
                out.push(path);
            }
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
        "mazda" => vec!["Mazda"],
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

        // Array code/text (opendiag) and numeric code without dtc (BMW iX
        // Battery-Emulator: decimal 132864 -> 6-digit hex 020700).
        let od = parse_flexible_json(
            r#"[{"code":"B1000","text":"Centre airbag sensor"},{"code":132864,"dtc":"","l_dsc":"SME transport mode"}]"#,
        )
        .unwrap();
        assert_eq!(od.get("B1000").map(String::as_str), Some("Centre airbag sensor"));
        assert_eq!(
            od.get("020700").map(String::as_str),
            Some("SME transport mode")
        );
        assert_eq!(od.len(), 2);

        // Proprietary underscore identifiers (Battery-Emulator Tesla BMS)
        // are accepted by the flexible local parser.
        let tesla = parse_flexible_json(
            r#"[{"dtc":"BMS_a001","l_dsc":"Pack config mismatch"}]"#,
        )
        .unwrap();
        assert_eq!(
            tesla.get("BMS_A001").map(String::as_str),
            Some("Pack config mismatch")
        );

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
        assert_eq!(stats.files, 4);
        assert_eq!(stats.parsed_files, 2);
        assert_eq!(stats.skipped_files, 2);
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
            stellantis_fiat.join("chrysler.json"),
            r#"{"C1000":"Local Chrysler body"}"#,
        )
        .unwrap();
        std::fs::write(
            stellantis_fiat.join("opel.json"),
            r#"{"P2000":"Local Opel engine"}"#,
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
        assert_eq!(
            db.lookup_for_brand("chrysler", "C1000"),
            Some(("Chrysler", "Local Chrysler body"))
        );
        assert_eq!(
            db.lookup_for_brand("opel", "P2000"),
            Some(("GM", "Local Opel engine"))
        );
        // Fiat gets only stellantis/dtc/kierandrewett/fiat.json; shared
        // pypsadiag PSA dictionaries stay under PSA brands (not Fiat).
        assert!(db.lookup("Fiat", "B1000").is_none());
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
            // Fiat's B1000 comes from PSA-RE FIAT.full ("ECU fault"), not the
            // shared PyPSADiag parking-assistance catalog.
            assert_eq!(
                db.lookup_for_brand("fiat", "B1000"),
                Some(("Fiat", "ECU fault"))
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

    #[test]
    fn load_with_local_dirs_wires_new_brand_dirs_and_shared_files() {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-auto9-ext-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        let official = data.join("automotive9");
        for dir in [
            official.clone(),
            data.join("bmw").join("dtc"),
            data.join("honda").join("dtc"),
            data.join("ford").join("dtc"),
            data.join("vag").join("dtc"),
            data.join("gm").join("dtc"),
            data.join("nissan").join("dtc"),
            data.join("mitsubishi").join("dtc"),
            data.join("lada").join("dtc"),
            data.join("global").join("dtc"),
            data.join("ev").join("dtc").join("battery-emulator"),
            data.join("rising").join("dtc").join("battery-emulator"),
            data.join("stellantis").join("psa-re-parsed").join("dtc"),
        ] {
            std::fs::create_dir_all(&dir).unwrap();
        }
        std::fs::write(
            official.join("BMW.json"),
            r#"{"P0301":"Official BMW misfire","P0171":"Official BMW lean"}"#,
        )
        .unwrap();
        std::fs::write(
            official.join("Ford.json"),
            r#"{"P0301":"Official Ford misfire"}"#,
        )
        .unwrap();

        // Per-brand directories (BMW/MINI, Honda/Acura, Ford/Mazda, VAG, GM,
        // Nissan, Mitsubishi, Lada).
        std::fs::write(
            data.join("bmw/dtc/local.json"),
            r#"{"P0301":"Local BMW duplicate","P0A0D":"Local BMW interlock"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("bmw/dtc/cp1252.json"),
            b"{\"P0A0E\":\"Local BMW \x92cp1252\x92 interlock\"}",
        )
        .unwrap();
        std::fs::write(
            data.join("honda/dtc/local.json"),
            r#"{"P1300":"Local Honda cylinder"}"#,
        )
        .unwrap();
        std::fs::write(data.join("honda/dtc/notes.txt"), "ignored non-json").unwrap();
        std::fs::write(
            data.join("ford/dtc/ford.json"),
            r#"{"P0301":"Local Ford duplicate","P1000":"Local Ford OBD ready"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("ford/dtc/mazda.json"),
            r#"{"P1309":"Local Mazda misfire"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("vag/dtc/vw.json"),
            r#"{"dtcs":{"P0312":"Local VW cylinder 12"}}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("gm/dtc/chevrolet.json"),
            r#"[{"dtc":"B0402","l_dsc":"Local Chevy climate"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("nissan/dtc/leaf.json"),
            r#"{"P0A0D":"Local Leaf interlock"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("mitsubishi/dtc/m.json"),
            r#"{"P1300":"Local Mitsubishi timing"}"#,
        )
        .unwrap();
        let utf16_text = r#"{"P1301":"Local Mitsubishi UTF16"}"#;
        let mut utf16 = vec![0xFFu8, 0xFEu8];
        for unit in utf16_text.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(data.join("mitsubishi/dtc/utf16.json"), utf16).unwrap();
        std::fs::write(
            data.join("lada/dtc/vaz.json"),
            r#"{"dictionaries":{"A":{"P0030":"Local Lada heater"},"unique_codes":["P0030"]}}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("lada/dtc/bom.json"),
            b"\xEF\xBB\xBF{\"P0031\":\"Local Lada BOM\"}",
        )
        .unwrap();

        // Shared multi-brand directories wired per file (no cross-brand leak).
        std::fs::write(
            data.join("global/dtc/kierandrewett_jaguar.json"),
            r#"{"P0A0A":"Local Jaguar interlock"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/parhipov_subaru.json"),
            r#"{"codes":{"B1100":{"en":"Local Subaru body"}}}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/dalathegreat_tesla_model3y_dtc.json"),
            r#"[{"dtc":"BMS_a001","l_dsc":"Local Tesla pack config"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("ev/dtc/battery-emulator/nissan_leaf_dtc.json"),
            r#"[{"dtc":"P0A0D","l_dsc":"Local EV Leaf duplicate"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("ev/dtc/battery-emulator/renault_zoe_gen1_dtc.json"),
            r#"[{"dtc":"P33E2","l_dsc":"Local Zoe battery temp"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("ev/dtc/battery-emulator/cmfa_dacia_spring_renault_kze_dtc.json"),
            r#"[{"dtc":"P1B0301","l_dsc":"Local Dacia spring"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("rising/dtc/battery-emulator/byd_atto3_dtc.json"),
            r#"[{"dtc":"B110811","l_dsc":"Local BYD PM2.5"}]"#,
        )
        .unwrap();
        std::fs::write(
            data.join("rising/dtc/battery-emulator/mg_dtc.json"),
            r#"[{"dtc":"P0A0C00","l_dsc":"Local MG HVIL"}]"#,
        )
        .unwrap();

        // Tab-separated local DTC tables (driveforgelabs TSV + dsoprea TXT)
        // in both per-brand and shared directories.
        std::fs::write(
            data.join("bmw/dtc/driveforgelabs_bmw.tsv"),
            "# code\tmake\tdescription\tsource\nP1083\tBMW\tLocal BMW TSV fuel trim\tupstream\n",
        )
        .unwrap();
        std::fs::write(
            data.join("bmw/dtc/dsoprea_bmw.txt"),
            "P1084\tLocal BMW TXT fuel trim\n",
        )
        .unwrap();
        std::fs::write(data.join("bmw/dtc/dsoprea_LICENSE.txt"), "GPL text").unwrap();
        std::fs::write(
            data.join("honda/dtc/driveforgelabs_honda.tsv"),
            "# code\tmake\tdescription\tsource\nP1106\tHONDA\tLocal Honda TSV BARO\tupstream\n",
        )
        .unwrap();
        std::fs::write(
            data.join("honda/dtc/dsoprea_acura.txt"),
            ";P1107\t( open )\nP1108\tLocal Acura TXT BARO\n",
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/driveforgelabs_jaguar.tsv"),
            "# code\tmake\tdescription\tsource\nP1102\tJAGUAR\tLocal Jaguar TSV MAF\tupstream\n",
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/dsoprea_jaguar.txt"),
            ";P1178\t( open )\nP1103\tLocal Jaguar TXT MAF\n",
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/dsoprea_landrover.txt"),
            "P0101\tLocal LandRover TXT MAF\n",
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/driveforgelabs_subaru.tsv"),
            "# code\tmake\tdescription\tsource\nP1100\tSUBARU\tLocal Subaru TSV BARO\tupstream\n",
        )
        .unwrap();
        std::fs::write(
            data.join("global/dtc/driveforgelabs_suzuki.tsv"),
            "# code\tmake\tdescription\tsource\nP1101\tSUZUKI\tLocal Suzuki TSV BARO\tupstream\n",
        )
        .unwrap();
        // PSA-RE converter output (generated under data/ by tools/import_psa_re.py).
        std::fs::write(
            data.join("stellantis/psa-re-parsed/dtc/peugeot.json"),
            r#"{"P0100":"PSA-RE air flow circuit","U1700-87":"PSA-RE bus communication"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("stellantis/psa-re-parsed/dtc/fiat.json"),
            r#"{"B1000":"Local Fiat ECU fault"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("stellantis/psa-re-parsed/dtc/mitsubishi.json"),
            r#"{"B2526":"Local Mitsubishi parking sensor"}"#,
        )
        .unwrap();

        let auto9 = official.to_string_lossy().to_string();
        let db = Auto9Db::load_with_local_dirs(&auto9).unwrap();

        // Official entries keep precedence; local files fill missing codes.
        assert_eq!(db.lookup("BMW", "P0301"), Some("Official BMW misfire"));
        assert_eq!(db.lookup("BMW", "P0171"), Some("Official BMW lean"));
        assert_eq!(db.lookup("BMW", "P0A0D"), Some("Local BMW interlock"));
        assert_eq!(
            db.lookup_for_brand("mini", "P0A0E"),
            Some(("BMW", "Local BMW \u{2019}cp1252\u{2019} interlock"))
        );
        assert_eq!(db.lookup("Honda", "P1300"), Some("Local Honda cylinder"));
        assert_eq!(db.lookup("BMW", "P1083"), Some("Local BMW TSV fuel trim"));
        assert_eq!(db.lookup("BMW", "P1084"), Some("Local BMW TXT fuel trim"));
        assert_eq!(db.lookup("Honda", "P1106"), Some("Local Honda TSV BARO"));
        assert_eq!(
            db.lookup_for_brand("acura", "P1108"),
            Some(("Honda", "Local Acura TXT BARO"))
        );
        assert!(db.lookup("Honda", "P1107").is_none());
        assert_eq!(
            db.lookup_for_brand("acura", "P1300"),
            Some(("Honda", "Local Honda cylinder"))
        );
        assert_eq!(db.lookup("Ford", "P0301"), Some("Official Ford misfire"));
        assert_eq!(db.lookup("Ford", "P1000"), Some("Local Ford OBD ready"));
        assert_eq!(
            db.lookup_for_brand("mazda", "P1309"),
            Some(("Mazda", "Local Mazda misfire"))
        );
        assert_eq!(
            db.lookup_for_brand("vag", "P0312"),
            Some(("Volkswagen", "Local VW cylinder 12"))
        );
        assert_eq!(
            db.lookup_for_brand("chevrolet", "B0402"),
            Some(("GM", "Local Chevy climate"))
        );
        assert_eq!(db.lookup("Nissan", "P0A0D"), Some("Local Leaf interlock"));
        assert_eq!(db.lookup("Mitsubishi", "P1300"), Some("Local Mitsubishi timing"));
        assert_eq!(db.lookup("Mitsubishi", "P1301"), Some("Local Mitsubishi UTF16"));
        assert_eq!(db.lookup("Lada", "P0030"), Some("Local Lada heater"));
        assert_eq!(db.lookup("Lada", "P0031"), Some("Local Lada BOM"));

        // Shared directories: each brand sees only its own files.
        assert_eq!(
            db.lookup_for_brand("jaguar", "P0A0A"),
            Some(("Jaguar", "Local Jaguar interlock"))
        );
        assert!(db.lookup("Subaru", "P0A0A").is_none());
        assert!(db.lookup("LandRover", "P0A0A").is_none());
        assert_eq!(
            db.lookup_for_brand("jaguar", "P1102"),
            Some(("Jaguar", "Local Jaguar TSV MAF"))
        );
        assert_eq!(
            db.lookup_for_brand("jaguar", "P1103"),
            Some(("Jaguar", "Local Jaguar TXT MAF"))
        );
        assert!(db.lookup("Jaguar", "P1178").is_none());
        assert_eq!(
            db.lookup("LandRover", "P0101"),
            Some("Local LandRover TXT MAF")
        );
        assert_eq!(
            db.lookup_for_brand("subaru", "P1100"),
            Some(("Subaru", "Local Subaru TSV BARO"))
        );
        assert_eq!(
            db.lookup_for_brand("suzuki", "P1101"),
            Some(("Suzuki", "Local Suzuki TSV BARO"))
        );
        assert!(db.lookup("LandRover", "P1102").is_none());
        assert_eq!(
            db.lookup_for_brand("subaru", "B1100"),
            Some(("Subaru", "Local Subaru body"))
        );
        assert!(db.lookup("Jaguar", "B1100").is_none());
        assert_eq!(
            db.lookup_for_brand("tesla", "BMS_A001"),
            Some(("Tesla", "Local Tesla pack config"))
        );
        assert_eq!(
            db.lookup_for_brand("renault", "P33E2"),
            Some(("Renault", "Local Zoe battery temp"))
        );
        assert!(db.lookup("Nissan", "P33E2").is_none());
        assert_eq!(
            db.lookup_for_brand("dacia", "P1B0301"),
            Some(("Dacia", "Local Dacia spring"))
        );
        assert!(db.lookup("Nissan", "P1B0301").is_none());
        assert!(db.lookup("Renault", "P1B0301").is_none());
        assert_eq!(
            db.find_code("P33E2"),
            vec![("Renault", "Local Zoe battery temp")]
        );
        assert_eq!(
            db.lookup_for_brand("byd", "B110811"),
            Some(("BYD", "Local BYD PM2.5"))
        );
        assert!(db.lookup("MG", "B110811").is_none());
        assert_eq!(
            db.lookup_for_brand("mg", "P0A0C00"),
            Some(("MG", "Local MG HVIL"))
        );
        assert!(db.lookup("BYD", "P0A0C00").is_none());
        // PSA-RE converted JSON feeds PSA/Fiat/Mitsubishi/Toyota brands;
        // hyphenated failure-type suffixes are accepted.
        assert_eq!(
            db.lookup_for_brand("peugeot", "U1700-87"),
            Some(("Peugeot", "PSA-RE bus communication"))
        );
        assert_eq!(
            db.lookup_for_brand("fiat", "B1000"),
            Some(("Fiat", "Local Fiat ECU fault"))
        );
        assert_eq!(
            db.lookup_for_brand("mitsubishi", "B2526"),
            Some(("Mitsubishi", "Local Mitsubishi parking sensor"))
        );
        assert!(db.lookup("Peugeot", "B2526").is_none());

        // Directory stats: JSON + TSV + TXT parse, notes.txt is the only skip,
        // and license text files are never collected.
        let mut stats_db = Auto9Db::default();
        let stats = stats_db
            .merge_local_dtc_dir("Honda", &data.join("honda/dtc").to_string_lossy())
            .unwrap();
        assert_eq!(stats.files, 4, "{stats:?}");
        assert_eq!(stats.parsed_files, 3, "{stats:?}");
        assert_eq!(stats.skipped_files, 1, "{stats:?}");
        let bmw_stats = stats_db
            .merge_local_dtc_dir("BMW", &data.join("bmw/dtc").to_string_lossy())
            .unwrap();
        assert_eq!(bmw_stats.parsed_files, 4, "{bmw_stats:?}");
        assert_eq!(bmw_stats.skipped_files, 0, "{bmw_stats:?}");

        // Single-file helper validation errors.
        let mut fresh = Auto9Db::default();
        assert!(fresh.merge_local_dtc_file("  ", &auto9).is_err());
        assert!(fresh
            .merge_local_dtc_file("Lada", "/no-such-local-dtc-file.json")
            .is_err());
        let skipped_stats = fresh
            .merge_local_dtc_file("Lada", &data.join("honda/dtc/notes.txt").to_string_lossy())
            .unwrap();
        assert_eq!(skipped_stats.parsed_files, 0);
        assert_eq!(skipped_stats.skipped_files, 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn load_with_local_dirs_real_data_extended_wiring_smoke() {
        for base in ["data", "../../data"] {
            let auto9 = Path::new(base).join("automotive9");
            if !auto9.is_dir() {
                continue;
            }
            let db = Auto9Db::load_with_local_dirs(&auto9.to_string_lossy()).unwrap();
            // Official counts grow with local brand directories; official
            // entries still win for overlapping codes.
            assert!(
                db.manufacturer_codes("BMW").is_some_and(|n| n > 4781),
                "BMW local merge missing: {:?}",
                db.manufacturer_codes("BMW")
            );
            assert!(
                db.manufacturer_codes("Honda").is_some_and(|n| n > 365),
                "Honda local merge missing: {:?}",
                db.manufacturer_codes("Honda")
            );
            assert!(
                db.manufacturer_codes("Ford").is_some_and(|n| n >= 3315),
                "Ford local merge missing: {:?}",
                db.manufacturer_codes("Ford")
            );
            assert!(
                db.manufacturer_codes("Mazda").is_some_and(|n| n > 200),
                "Mazda local merge missing: {:?}",
                db.manufacturer_codes("Mazda")
            );
            assert!(
                db.manufacturer_codes("Volkswagen").is_some_and(|n| n > 9137),
                "VAG local merge missing: {:?}",
                db.manufacturer_codes("Volkswagen")
            );
            assert!(
                db.manufacturer_codes("GM").is_some_and(|n| n > 5323),
                "GM local merge missing: {:?}",
                db.manufacturer_codes("GM")
            );
            assert!(
                db.manufacturer_codes("Nissan").is_some_and(|n| n > 3409),
                "Nissan local merge missing: {:?}",
                db.manufacturer_codes("Nissan")
            );
            assert_eq!(
                db.lookup_for_brand("bmw", "P0301"),
                Some(("BMW", "Cylinder 1 Misfire Detected"))
            );
            assert_eq!(
                db.lookup_for_brand("honda", "P1253"),
                Some(("Honda", "VTEC System Circuit Fault"))
            );
            assert!(db.lookup_for_brand("lada", "P0030").is_some());
            assert!(db.lookup_for_brand("renault", "P33E2").is_some());
            assert_eq!(
                db.lookup_for_brand("dacia", "U214387"),
                Some(("Dacia", "CAN communication fault"))
            );
            // Dacia's file is not merged into Renault/Nissan and Zoe files
            // are not merged into Dacia (distinct codes prove no leak).
            assert!(db.lookup("Renault", "U214387").is_none());
            assert!(db.lookup("Dacia", "P0A0A").is_none());
            assert!(db.lookup("Dacia", "P0A0D").is_none());
            assert_eq!(db.lookup("Renault", "P33E2"), Some("Battery High Temperature Diagnosis"));
            assert!(db.lookup_for_brand("byd", "B110811").is_some());
            assert!(db.lookup_for_brand("mg", "P0A0C00").is_some());
            assert!(db.lookup_for_brand("byd", "P0A0C00").is_none());
            assert_eq!(
                db.lookup_for_brand("jaguar", "P0A0A"),
                Some(("Jaguar", "High Voltage System Interlock Circuit"))
            );
            // TSV/TXT tables fill codes absent from the JSON dictionaries.
            assert_eq!(
                db.lookup_for_brand("jaguar", "P1102"),
                Some(("Jaguar", "MAF Sensor In Range But Lower Than Expected"))
            );
            assert_eq!(
                db.lookup_for_brand("jaguar", "P1178"),
                Some((
                    "Jaguar",
                    "Long Term Fuel Trim Too Lean Banks 1 And 2 (AMFR)"
                ))
            );
            assert_eq!(
                db.lookup("LandRover", "P0101"),
                Some("Mass Air Flow Sensor Signal Error Fault")
            );
            let bmw_stats = db.lookup("BMW", "P1083");
            assert!(bmw_stats.is_some());
            let honda_stats = db.lookup("Honda", "P1106");
            assert!(honda_stats.is_some());
            assert_eq!(
                db.lookup_for_brand("tesla", "BMS_A001"),
                Some(("Tesla", "Pack Config Mismatch"))
            );
            let names = db.manufacturer_names();
            for expected in [
                "BMW", "Honda", "Ford", "Mazda", "Volkswagen", "GM", "Nissan",
                "Mitsubishi", "Lada", "Jaguar", "LandRover", "Subaru", "Suzuki",
                "Volvo", "Tesla", "Renault", "Dacia", "BYD", "MG",
            ] {
                assert!(names.contains(&expected), "missing {expected} in {names:?}");
            }
            eprintln!(
                "load_with_local_dirs extended smoke: total={} names={names:?}",
                db.len()
            );
            return;
        }
    }
}
