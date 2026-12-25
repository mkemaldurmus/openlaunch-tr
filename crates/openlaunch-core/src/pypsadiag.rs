//! PyPSADiag PSA/Stellantis data importers (WP9 lane `wp9-psa`).
//!
//! Offline, std-only parsers for the local `data/stellantis/` corpus:
//!
//! * Diagbox FDB DTC JSON files (`stellantis/pypsadiag/data/dtc/*.json`):
//!   per-file `_comment` metadata and code -> description entries.
//! * PyPSADiag ECU coding JSON files (`stellantis/pypsadiag/json/**`):
//!   TX/RX CAN ids, protocol, key material, tabs, coding zones, params and
//!   combobox options. Both `params: [...]` arrays and the inline-object
//!   zone dialect (`zones.<id>.<PARAM_KEY>: {...}`) are supported. The
//!   extensionless `AIRBAG/RBG_UDS` file is a real ECU JSON document too.
//! * Qt `.ts` Turkish translation XML (`stellantis/pypsadiag/i18n/`):
//!   PSA/Diagbox term and DTC description dictionary, parsed through
//!   [`crate::xml::parse`].
//! * Esco EV OBD Scanner e-CMP PID dataset
//!   (`stellantis/esco-ev-obd-scanner/.../stellantis-ecmp.json`):
//!   ECU TX/RX ids, PIDs/DIDs, expressions, live-data map, provenance and
//!   the `CC-BY-4.0` attribution/license fields.
//! * Alfa Romeo Giulia/Stelvio CarScanner PIDs
//!   (`stellantis/alfa-giulia-stelvio-pids/`): `custompids.csv`,
//!   `custompids.csp` (UTF-8-BOM JSON) and `dashboardv2.json`.
//! * PyPSADiag metadata JSON (`stellantis/pypsadiag/data/`):
//!   `DTCFailureType.json` (102 UDS failure-type byte names),
//!   `ECU_FAMILIES.json` (55 ECU family code → mnemonic) and
//!   `ECU_SUPPLIERS.json` (195 supplier code → name). The `_comment`
//!   provenance fields are preserved separately and never counted as entries.
//!   [`PypsadiagMetadata::dtc_failure_overlap`] compares the 102 names with
//!   the static [`crate::dtc::failure_type_name`] table (which covers 10
//!   common SAE J2012 bytes); the metadata supplements the remaining 92 bytes
//!   without changing the existing helper, and
//!   [`failure_type_display_name`] prefers the metadata name when present.
//!
//! No data is embedded in the crate and no `.sqlite`/`.db` binary is read.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use crate::xml;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Small std-only helpers
// ---------------------------------------------------------------------------

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn read_text(path: &Path) -> Result<String> {
    let bytes =
        fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn wrap_context(err: Error, context: &str) -> Error {
    match err {
        Error::Protocol(msg) => Error::Protocol(format!("{context}: {msg}")),
        other => other,
    }
}

fn parse_hex_u32(raw: &str) -> Option<u32> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

fn is_hex_text(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty()
        && s.len().is_multiple_of(2)
        && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn require_hex_u16(value: Option<&Json>, context: &str) -> Result<u16> {
    let raw = value
        .and_then(Json::as_str)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing hex string")))?;
    parse_hex_u32(raw)
        .filter(|v| *v <= 0xFFFF)
        .map(|v| v as u16)
        .ok_or_else(|| Error::Protocol(format!("{context}: invalid 16-bit hex '{raw}'")))
}

fn require_hex_u32(value: Option<&Json>, context: &str) -> Result<u32> {
    let raw = value
        .and_then(Json::as_str)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing hex string")))?;
    parse_hex_u32(raw)
        .ok_or_else(|| Error::Protocol(format!("{context}: invalid hex '{raw}'")))
}

fn jstr_at<'a>(value: Option<&'a Json>, key: &str) -> Option<&'a str> {
    value.and_then(|v| v.get(key)).and_then(Json::as_str)
}

fn jnum_at(value: Option<&Json>, key: &str) -> Option<f64> {
    value.and_then(|v| v.get(key)).and_then(Json::as_f64)
}

fn ju32_at(value: Option<&Json>, key: &str) -> Option<u32> {
    value.and_then(|v| v.get(key)).and_then(Json::as_u32)
}

fn nonempty_at(value: Option<&Json>, key: &str) -> Option<String> {
    jstr_at(value, key)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn json_bool_loose(value: Option<&Json>) -> bool {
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

fn localized_pair(value: Option<&Json>) -> (String, String) {
    match value {
        Some(Json::String(s)) => (s.clone(), s.clone()),
        Some(obj @ Json::Object(_)) => (
            jstr_at(Some(obj), "en").unwrap_or("").to_string(),
            jstr_at(Some(obj), "fi").unwrap_or("").to_string(),
        ),
        _ => (String::new(), String::new()),
    }
}

fn json_str_list(value: Option<&Json>) -> Vec<String> {
    value
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            collect_files_recursive(&path, out)?;
        } else if meta.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn find_named_file(root: &Path, filename: &str) -> Result<Option<PathBuf>> {
    let eq = |path: &Path| {
        path.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(filename))
    };
    if root.is_file() {
        return Ok(if eq(root) {
            Some(root.to_path_buf())
        } else {
            None
        });
    }
    if !root.is_dir() {
        return Ok(None);
    }
    let mut files = Vec::new();
    collect_files_recursive(root, &mut files)?;
    Ok(files.into_iter().find(|path| eq(path)))
}

fn jstr(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

fn jnum(value: usize) -> Json {
    Json::Number(value as f64)
}

fn jopt(value: &Option<String>) -> Json {
    value.as_ref().map(|s| Json::String(s.clone())).unwrap_or(Json::Null)
}

// ---------------------------------------------------------------------------
// Diagbox FDB DTC JSON
// ---------------------------------------------------------------------------

/// One DTC code -> description entry from a PyPSADiag/Diagbox FDB JSON file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcEntry {
    /// DTC code as stored in the file (e.g. `B1000`).
    pub code: String,
    /// English description (`name` field).
    pub description: String,
    /// Module/file stem the code came from (e.g. `AAS`).
    pub module: String,
}

impl DtcEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), jstr(self.code.clone())),
            ("description".into(), jstr(self.description.clone())),
            ("module".into(), jstr(self.module.clone())),
        ])
    }
}

/// One parsed `data/dtc/<MODULE>.json` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcFile {
    /// File stem (`AAS`, `BCM`, ...).
    pub module: String,
    /// Source file name or path relative to the scanned directory.
    pub source_file: String,
    /// `_comment.name` metadata preserved verbatim when present.
    pub comment: Option<String>,
    pub entries: Vec<DtcEntry>,
}

impl DtcFile {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("module".into(), jstr(self.module.clone())),
            ("source_file".into(), jstr(self.source_file.clone())),
            ("comment".into(), jopt(&self.comment)),
            ("entries".into(), jnum(self.entries.len())),
        ])
    }
}

/// Flattened DTC catalog over all parsed DTC JSON files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcCatalog {
    pub files: Vec<DtcFile>,
    pub entries: Vec<DtcEntry>,
}

fn dtc_comment(value: &Json) -> Option<String> {
    match value {
        Json::Null => None,
        Json::String(s) => Some(s.clone()),
        Json::Object(entries) => entries
            .iter()
            .find(|(k, _)| k == "name")
            .and_then(|(_, v)| v.as_str())
            .map(str::to_string)
            .or_else(|| Some(json::stringify(value))),
        other => Some(json::stringify(other)),
    }
}

/// Parse one DTC JSON document (usually via [`parse_pypsadiag_dtc_dir`]).
/// Every non-`_` top-level key must map to an object with a string `name`.
pub fn parse_pypsadiag_dtc_json(input: &str) -> Result<DtcFile> {
    let root = json::parse(strip_bom(input))?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::Protocol("pypsadiag DTC JSON root must be an object".into()))?;
    let mut comment = None;
    let mut entries = Vec::new();
    for (key, value) in object {
        if key.starts_with('_') {
            if key == "_comment" {
                comment = dtc_comment(value);
            }
            continue;
        }
        let entry_obj = value.as_object().ok_or_else(|| {
            Error::Protocol(format!("pypsadiag DTC '{key}': entry must be an object"))
        })?;
        let name = entry_obj
            .iter()
            .find(|(k, _)| k == "name")
            .and_then(|(_, v)| v.as_str())
            .ok_or_else(|| {
                Error::Protocol(format!("pypsadiag DTC '{key}': missing string 'name'"))
            })?;
        if name.is_empty() {
            return Err(Error::Protocol(format!(
                "pypsadiag DTC '{key}': empty description"
            )));
        }
        entries.push(DtcEntry {
            code: key.clone(),
            description: name.to_string(),
            module: String::new(),
        });
    }
    Ok(DtcFile {
        module: String::new(),
        source_file: String::new(),
        comment,
        entries,
    })
}

/// Parse one `data/dtc/<MODULE>.json` file.
pub fn parse_pypsadiag_dtc_file(path: impl AsRef<Path>) -> Result<DtcFile> {
    let path = path.as_ref();
    let text = read_text(path)?;
    let mut file = parse_pypsadiag_dtc_json(&text)
        .map_err(|e| wrap_context(e, &path.to_string_lossy()))?;
    let stem = path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    file.module = stem.clone();
    file.source_file = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    for entry in &mut file.entries {
        entry.module = stem.clone();
    }
    Ok(file)
}

/// Parse every `*.json` file directly inside `dir` (sorted by file name).
/// Missing/non-directory paths return [`Error::Io`].
pub fn parse_pypsadiag_dtc_dir(dir: impl AsRef<Path>) -> Result<DtcCatalog> {
    let dir = dir.as_ref();
    let entries = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if is_json && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(Error::Protocol(format!(
            "pypsadiag DTC directory has no *.json files: {}",
            dir.display()
        )));
    }
    let mut catalog = DtcCatalog::default();
    for path in paths {
        let text = read_text(&path)?;
        let mut file = parse_pypsadiag_dtc_json(&text)
            .map_err(|e| wrap_context(e, &relative_display(dir, &path)))?;
        let stem = path
            .file_stem()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        file.module = stem.clone();
        file.source_file = relative_display(dir, &path);
        for entry in &mut file.entries {
            entry.module = stem.clone();
        }
        catalog.entries.extend(file.entries.iter().cloned());
        catalog.files.push(file);
    }
    Ok(catalog)
}

impl DtcCatalog {
    /// Case-insensitive DTC lookup; first match in sorted module/file order.
    pub fn lookup(&self, code: &str) -> Option<&DtcEntry> {
        let code = code.trim();
        self.entries
            .iter()
            .find(|entry| entry.code.eq_ignore_ascii_case(code))
    }

    /// Case-insensitive DTC lookup restricted to one module/file stem.
    pub fn lookup_in(&self, module: &str, code: &str) -> Option<&DtcEntry> {
        let module = module.trim();
        let code = code.trim();
        self.entries.iter().find(|entry| {
            entry.module.eq_ignore_ascii_case(module)
                && entry.code.eq_ignore_ascii_case(code)
        })
    }

    /// Case-insensitive substring search over code, description and module.
    /// An empty query returns all entries.
    pub fn search(&self, query: &str) -> Vec<&DtcEntry> {
        let q = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|entry| {
                q.is_empty()
                    || entry.code.to_lowercase().contains(&q)
                    || entry.description.to_lowercase().contains(&q)
                    || entry.module.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn summary_json(&self) -> Json {
        let modules: Vec<Json> = self.files.iter().map(DtcFile::to_json).collect();
        Json::Object(vec![
            ("files".into(), jnum(self.files.len())),
            ("entries".into(), jnum(self.entries.len())),
            (
                "with_comment".into(),
                jnum(self.files.iter().filter(|f| f.comment.is_some()).count()),
            ),
            ("modules".into(), Json::Array(modules)),
        ])
    }
}

/// Case-insensitive DTC code lookup in a [`DtcCatalog`].
pub fn lookup_dtc<'a>(catalog: &'a DtcCatalog, code: &str) -> Option<&'a DtcEntry> {
    catalog.lookup(code)
}

/// Substring search over a [`DtcCatalog`] (code/description/module).
pub fn search_dtc<'a>(catalog: &'a DtcCatalog, query: &str) -> Vec<&'a DtcEntry> {
    catalog.search(query)
}

// ---------------------------------------------------------------------------
// PyPSADiag metadata JSON (`data/{DTCFailureType,ECU_FAMILIES,ECU_SUPPLIERS}.json`)
// ---------------------------------------------------------------------------

/// One UDS failure-type byte name from `DTCFailureType.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcFailureType {
    /// Two-digit uppercase hex code (`00`, `11`, `9A`).
    pub code: String,
    /// Parsed failure-type byte value.
    pub byte: u8,
    /// English failure-type name as stored upstream.
    pub name: String,
}

impl DtcFailureType {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), jstr(self.code.clone())),
            ("byte".into(), jnum(self.byte as usize)),
            ("name".into(), jstr(self.name.clone())),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// One `code -> name` metadata entry (ECU family or supplier).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PypsadiagCodeEntry {
    /// Two-digit uppercase hex code.
    pub code: String,
    /// Primary name/mnemonic. When the source JSON repeats a code key (the
    /// real `ECU_FAMILIES.json` reuses 8 codes for two mnemonics), this
    /// follows standard JSON object semantics: the last value wins, matching
    /// Python's `json.load`.
    pub name: String,
    /// Earlier values for repeated source keys, preserved in source order
    /// (distinct, excluding the primary `name`). Empty for suppliers and
    /// non-repeated codes.
    pub aliases: Vec<String>,
}

impl PypsadiagCodeEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), jstr(self.code.clone())),
            ("name".into(), jstr(self.name.clone())),
            (
                "aliases".into(),
                Json::Array(self.aliases.iter().map(|a| jstr(a.clone())).collect()),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// Overlap of the metadata failure types with the existing static
/// [`crate::dtc::failure_type_name`] table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcFailureOverlap {
    /// Bytes the existing static helper gives a specific name.
    pub dtc_known: Vec<u8>,
    /// Of those, bytes also present in the metadata table.
    pub covered: Vec<u8>,
    /// Of those, bytes the metadata table does not cover.
    pub missing: Vec<u8>,
    /// Metadata names not covered by the small static helper.
    pub metadata_only: Vec<u8>,
}

impl DtcFailureOverlap {
    pub fn to_json(&self) -> Json {
        let hex = |bytes: &[u8]| {
            Json::Array(
                bytes
                    .iter()
                    .map(|b| Json::String(format!("0x{b:02X}")))
                    .collect(),
            )
        };
        Json::Object(vec![
            ("dtc_known_count".into(), jnum(self.dtc_known.len())),
            ("covered_count".into(), jnum(self.covered.len())),
            ("missing_count".into(), jnum(self.missing.len())),
            ("metadata_only_count".into(), jnum(self.metadata_only.len())),
            ("dtc_known".into(), hex(&self.dtc_known)),
            ("covered".into(), hex(&self.covered)),
            ("missing".into(), hex(&self.missing)),
        ])
    }
}

/// Parsed PyPSADiag metadata JSON trio.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PypsadiagMetadata {
    /// 102 failure types, sorted by code.
    pub failure_types: Vec<DtcFailureType>,
    /// 55 ECU family codes, sorted by code.
    pub ecu_families: Vec<PypsadiagCodeEntry>,
    /// 195 ECU supplier codes, sorted by code.
    pub ecu_suppliers: Vec<PypsadiagCodeEntry>,
    /// `_comment` provenance from `DTCFailureType.json`, if present.
    pub failure_types_comment: Option<String>,
    /// `_comment` provenance from `ECU_FAMILIES.json` (preserved verbatim).
    pub ecu_families_comment: Option<String>,
    /// `_comment` provenance from `ECU_SUPPLIERS.json` (preserved verbatim).
    pub ecu_suppliers_comment: Option<String>,
}

fn normalize_metadata_code(raw: &str) -> Option<String> {
    let text = raw.trim();
    let text = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if text.len() != 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(text.to_ascii_uppercase())
}

fn metadata_comment_text(value: &Json) -> String {
    match value {
        Json::String(s) => s.clone(),
        other => json::stringify(other),
    }
}

fn parse_named_code_metadata(
    input: &str,
    label: &str,
) -> Result<(Option<String>, Vec<PypsadiagCodeEntry>)> {
    let root = json::parse(strip_bom(input))
        .map_err(|e| wrap_context(e, label))?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("{label}: root must be an object")))?;
    let mut comment = None;
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, value) in object {
        if key == "_comment" {
            comment = Some(metadata_comment_text(value));
            continue;
        }
        if key.starts_with('_') {
            continue;
        }
        let code = normalize_metadata_code(key).ok_or_else(|| {
            Error::Protocol(format!("{label}: invalid metadata code key '{key}'"))
        })?;
        let name = value.as_str().ok_or_else(|| {
            Error::Protocol(format!("{label}: '{key}' must map to a string name"))
        })?;
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Protocol(format!(
                "{label}: '{key}' has an empty name"
            )));
        }
        map.entry(code)
            .or_default()
            .push(name.to_string());
    }
    let entries = map
        .into_iter()
        .map(|(code, values)| {
            // JSON object semantics: the last repeated key wins, earlier
            // distinct values are kept as aliases instead of being dropped.
            let name = values.last().cloned().unwrap_or_default();
            let mut aliases = Vec::new();
            for value in &values[..values.len().saturating_sub(1)] {
                if value != &name && !aliases.contains(value) {
                    aliases.push(value.clone());
                }
            }
            PypsadiagCodeEntry {
                code,
                name,
                aliases,
            }
        })
        .collect();
    Ok((comment, entries))
}

/// Parse `ECU_FAMILIES.json` (`code -> mnemonic` plus optional `_comment`).
pub fn parse_pypsadiag_ecu_families_json(input: &str) -> Result<Vec<PypsadiagCodeEntry>> {
    Ok(parse_named_code_metadata(input, "pypsadiag ECU_FAMILIES.json")?.1)
}

/// Parse `ECU_SUPPLIERS.json` (`code -> supplier name` plus `_comment`).
pub fn parse_pypsadiag_ecu_suppliers_json(input: &str) -> Result<Vec<PypsadiagCodeEntry>> {
    Ok(parse_named_code_metadata(input, "pypsadiag ECU_SUPPLIERS.json")?.1)
}

fn parse_failure_types_with_comment(
    input: &str,
) -> Result<(Option<String>, Vec<DtcFailureType>)> {
    let label = "pypsadiag DTCFailureType.json";
    let root = json::parse(strip_bom(input)).map_err(|e| wrap_context(e, label))?;
    let object = root
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("{label}: root must be an object")))?;
    let mut comment = None;
    let mut map: BTreeMap<String, DtcFailureType> = BTreeMap::new();
    for (key, value) in object {
        if key == "_comment" {
            comment = Some(metadata_comment_text(value));
            continue;
        }
        if key.starts_with('_') {
            continue;
        }
        let code = normalize_metadata_code(key).ok_or_else(|| {
            Error::Protocol(format!("{label}: invalid failure type code key '{key}'"))
        })?;
        let entry = value.as_object().ok_or_else(|| {
            Error::Protocol(format!("{label}: '{key}' must map to an object"))
        })?;
        let name = entry
            .iter()
            .find(|(k, _)| k == "name")
            .and_then(|(_, v)| v.as_str())
            .ok_or_else(|| {
                Error::Protocol(format!("{label}: '{key}' is missing string 'name'"))
            })?;
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Protocol(format!(
                "{label}: '{key}' has an empty name"
            )));
        }
        let byte = u8::from_str_radix(&code, 16).map_err(|_| {
            Error::Protocol(format!("{label}: invalid byte code '{key}'"))
        })?;
        let item = DtcFailureType {
            code: code.clone(),
            byte,
            name: name.to_string(),
        };
        if map.insert(code.clone(), item).is_some() {
            return Err(Error::Protocol(format!(
                "{label}: duplicate failure type code '{code}'"
            )));
        }
    }
    Ok((comment, map.into_values().collect()))
}

/// Parse `DTCFailureType.json` into sorted failure-type entries.
pub fn parse_pypsadiag_failure_types_json(input: &str) -> Result<Vec<DtcFailureType>> {
    Ok(parse_failure_types_with_comment(input)?.1)
}

/// Load the three PyPSADiag metadata JSON files from `dir` (a `data`
/// directory or a `pypsadiag` directory containing `data/`). Missing files
/// return [`Error::Io`].
pub fn load_pypsadiag_metadata(dir: impl AsRef<Path>) -> Result<PypsadiagMetadata> {
    let root = dir.as_ref();
    let data_dir = if root.join("DTCFailureType.json").is_file() {
        root.to_path_buf()
    } else if root.join("data").join("DTCFailureType.json").is_file() {
        root.join("data")
    } else {
        return Err(Error::Io(format!(
            "pypsadiag metadata JSON files not found under {}",
            root.display()
        )));
    };
    let failure_text = read_text(&data_dir.join("DTCFailureType.json"))?;
    let (failure_types_comment, failure_types) =
        parse_failure_types_with_comment(&failure_text).map_err(|e| {
            wrap_context(e, "DTCFailureType.json")
        })?;
    let families_text = read_text(&data_dir.join("ECU_FAMILIES.json"))?;
    let (ecu_families_comment, ecu_families) =
        parse_named_code_metadata(&families_text, "pypsadiag ECU_FAMILIES.json")
            .map_err(|e| wrap_context(e, "ECU_FAMILIES.json"))?;
    let suppliers_text = read_text(&data_dir.join("ECU_SUPPLIERS.json"))?;
    let (ecu_suppliers_comment, ecu_suppliers) =
        parse_named_code_metadata(&suppliers_text, "pypsadiag ECU_SUPPLIERS.json")
            .map_err(|e| wrap_context(e, "ECU_SUPPLIERS.json"))?;
    Ok(PypsadiagMetadata {
        failure_types,
        ecu_families,
        ecu_suppliers,
        failure_types_comment,
        ecu_families_comment,
        ecu_suppliers_comment,
    })
}

impl PypsadiagMetadata {
    /// Lookup a failure-type byte (`0x00..=0xFF`).
    pub fn lookup_failure_type(&self, byte: u8) -> Option<&DtcFailureType> {
        let code = format!("{byte:02X}");
        self.failure_types.iter().find(|entry| entry.code == code)
    }

    /// Lookup a failure-type code (`"11"`, `"0x11"`, case-insensitive).
    pub fn lookup_failure_type_code(&self, code: &str) -> Option<&DtcFailureType> {
        let code = normalize_metadata_code(code)?;
        self.failure_types.iter().find(|entry| entry.code == code)
    }

    /// Lookup an ECU family code (`"1D"`, `"0x1D"`) -> primary mnemonic
    /// (last repeated source key wins, matching `json.load`).
    pub fn lookup_ecu_family(&self, code: &str) -> Option<&str> {
        let code = normalize_metadata_code(code)?;
        self.ecu_families
            .iter()
            .find(|entry| entry.code == code)
            .map(|entry| entry.name.as_str())
    }

    /// All names recorded for an ECU family code: primary first, then
    /// preserved aliases from repeated JSON keys (e.g. `0F` -> `AVP`, `AVE`).
    pub fn lookup_ecu_family_all(&self, code: &str) -> Vec<&str> {
        let Some(code) = normalize_metadata_code(code) else {
            return Vec::new();
        };
        let Some(entry) = self.ecu_families.iter().find(|entry| entry.code == code) else {
            return Vec::new();
        };
        let mut out = vec![entry.name.as_str()];
        out.extend(entry.aliases.iter().map(String::as_str));
        out
    }

    /// Lookup an ECU supplier code (`"03"`, `"0x03"`) -> name.
    pub fn lookup_ecu_supplier(&self, code: &str) -> Option<&str> {
        let code = normalize_metadata_code(code)?;
        self.ecu_suppliers
            .iter()
            .find(|entry| entry.code == code)
            .map(|entry| entry.name.as_str())
    }

    /// Free-text search over failure-type codes and names.
    pub fn search_failure_types(&self, query: &str, limit: usize) -> Vec<&DtcFailureType> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        self.failure_types
            .iter()
            .filter(|entry| {
                let haystack = format!("{} {}", entry.code, entry.name).to_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .take(limit)
            .collect()
    }

    fn search_named_codes<'a>(
        entries: &'a [PypsadiagCodeEntry],
        query: &str,
        limit: usize,
    ) -> Vec<&'a PypsadiagCodeEntry> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        entries
            .iter()
            .filter(|entry| {
                let haystack = format!(
                    "{} {} {}",
                    entry.code,
                    entry.name,
                    entry.aliases.join(" ")
                )
                .to_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .take(limit)
            .collect()
    }

    /// Free-text search over ECU family codes and names.
    pub fn search_ecu_families(&self, query: &str, limit: usize) -> Vec<&PypsadiagCodeEntry> {
        Self::search_named_codes(&self.ecu_families, query, limit)
    }

    /// Free-text search over ECU supplier codes and names.
    pub fn search_ecu_suppliers(&self, query: &str, limit: usize) -> Vec<&PypsadiagCodeEntry> {
        Self::search_named_codes(&self.ecu_suppliers, query, limit)
    }

    /// Compare coverage against the static [`crate::dtc::failure_type_name`]
    /// helper. The helper handles ten common SAE J2012 bytes; every one of
    /// them is present in the metadata, which additionally names the other
    /// 92 metadata bytes.
    pub fn dtc_failure_overlap(&self) -> DtcFailureOverlap {
        let mut dtc_known = Vec::new();
        for byte in 0u8..=u8::MAX {
            if crate::dtc::failure_type_name(byte) != "Failure type" {
                dtc_known.push(byte);
            }
        }
        let mut covered = Vec::new();
        let mut missing = Vec::new();
        for &byte in &dtc_known {
            if self.lookup_failure_type(byte).is_some() {
                covered.push(byte);
            } else {
                missing.push(byte);
            }
        }
        let metadata_only: Vec<u8> = self
            .failure_types
            .iter()
            .map(|entry| entry.byte)
            .filter(|byte| !dtc_known.contains(byte))
            .collect();
        DtcFailureOverlap {
            dtc_known,
            covered,
            missing,
            metadata_only,
        }
    }

    /// Deterministic metadata summary JSON including provenance comments and
    /// the overlap report with the existing static failure-type names.
    pub fn summary_json(&self) -> Json {
        let overlap = self.dtc_failure_overlap();
        let family_aliases: usize = self.ecu_families.iter().map(|e| e.aliases.len()).sum();
        let supplier_aliases: usize = self.ecu_suppliers.iter().map(|e| e.aliases.len()).sum();
        Json::Object(vec![
            ("failure_types".into(), jnum(self.failure_types.len())),
            ("ecu_families".into(), jnum(self.ecu_families.len())),
            ("ecu_suppliers".into(), jnum(self.ecu_suppliers.len())),
            (
                "ecu_family_aliases".into(),
                jnum(family_aliases),
            ),
            (
                "ecu_supplier_aliases".into(),
                jnum(supplier_aliases),
            ),
            (
                "failure_types_comment".into(),
                jopt(&self.failure_types_comment),
            ),
            (
                "ecu_families_comment".into(),
                jopt(&self.ecu_families_comment),
            ),
            (
                "ecu_suppliers_comment".into(),
                jopt(&self.ecu_suppliers_comment),
            ),
            (
                "source_files".into(),
                Json::Array(vec![
                    jstr("DTCFailureType.json"),
                    jstr("ECU_FAMILIES.json"),
                    jstr("ECU_SUPPLIERS.json"),
                ]),
            ),
            (
                "dtc_failure_type_overlap".into(),
                overlap.to_json(),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// Display name for a failure-type byte: prefers the full PyPSADiag metadata
/// name when present, otherwise falls back to the existing static
/// [`crate::dtc::failure_type_name`] helper (so callers can opt into the
/// supplement without changing existing behaviour).
pub fn failure_type_display_name(meta: Option<&PypsadiagMetadata>, byte: u8) -> String {
    if let Some(entry) = meta.and_then(|m| m.lookup_failure_type(byte)) {
        return entry.name.clone();
    }
    crate::dtc::failure_type_name(byte).to_string()
}

// ---------------------------------------------------------------------------
// PyPSADiag ECU coding JSON
// ---------------------------------------------------------------------------

/// One key entry from an ECU JSON file. Single-key files use label `"key"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcuKey {
    pub label: String,
    /// Raw hex text as stored (may be `""` or `"****"` for unavailable keys).
    pub value: String,
    /// Parsed hex value when the raw text is a valid hex number.
    pub hex: Option<u32>,
}

impl EcuKey {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("label".into(), jstr(self.label.clone())),
            ("value".into(), jstr(self.value.clone())),
            (
                "hex".into(),
                self.hex
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

/// One combobox/list choice of a coding parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodingOption {
    pub name: String,
    pub mask: Option<String>,
    pub value: Option<String>,
}

impl CodingOption {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), jstr(self.name.clone())),
            ("mask".into(), jopt(&self.mask)),
            ("value".into(), jopt(&self.value)),
        ])
    }
}

/// One coding parameter (from `zone.params[]` or an inline zone object).
#[derive(Clone, Debug, PartialEq)]
pub struct CodingParam {
    /// Raw object key for inline zones, otherwise the parameter id.
    pub key: String,
    /// Parameter identifier (`id`, `extra_name`, `name_original` or key).
    pub id: String,
    pub name: String,
    pub name_original: Option<String>,
    pub extra_name: Option<String>,
    pub tab: Option<String>,
    pub byte: Option<u32>,
    pub byte_range: Option<u32>,
    pub zone_length: Option<u32>,
    pub param_type: String,
    pub form_type: String,
    pub mask: Option<String>,
    pub available_logic: Option<String>,
    pub read_only: bool,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub unit: Option<String>,
    pub default_value: Option<String>,
    pub params_ref: Option<String>,
    pub tooltip: Option<String>,
    pub comment: Option<String>,
    pub options: Vec<CodingOption>,
}

impl CodingParam {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("key".into(), jstr(self.key.clone())),
            ("id".into(), jstr(self.id.clone())),
            ("name".into(), jstr(self.name.clone())),
            ("name_original".into(), jopt(&self.name_original)),
            ("extra_name".into(), jopt(&self.extra_name)),
            ("tab".into(), jopt(&self.tab)),
            (
                "byte".into(),
                self.byte.map(|v| Json::Number(v as f64)).unwrap_or(Json::Null),
            ),
            (
                "byte_range".into(),
                self.byte_range
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            (
                "zone_length".into(),
                self.zone_length
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            ("type".into(), jstr(self.param_type.clone())),
            ("form_type".into(), jstr(self.form_type.clone())),
            ("mask".into(), jopt(&self.mask)),
            ("available_logic".into(), jopt(&self.available_logic)),
            ("read_only".into(), Json::Bool(self.read_only)),
            (
                "scale".into(),
                self.scale.map(Json::Number).unwrap_or(Json::Null),
            ),
            (
                "offset".into(),
                self.offset.map(Json::Number).unwrap_or(Json::Null),
            ),
            ("min".into(), self.min.map(Json::Number).unwrap_or(Json::Null)),
            ("max".into(), self.max.map(Json::Number).unwrap_or(Json::Null)),
            ("unit".into(), jopt(&self.unit)),
            ("value".into(), jopt(&self.default_value)),
            ("params_ref".into(), jopt(&self.params_ref)),
            ("tooltip".into(), jopt(&self.tooltip)),
            ("comment".into(), jopt(&self.comment)),
            (
                "options".into(),
                Json::Array(self.options.iter().map(CodingOption::to_json).collect()),
            ),
        ])
    }
}

/// One coding/telecoding zone of an ECU.
#[derive(Clone, Debug, PartialEq)]
pub struct CodingZone {
    /// JSON key in `zones` (e.g. `2101`, `F190`).
    pub zone_id: String,
    /// Optional `id` label inside the zone (e.g. `Gauging_Group_Data_Values`).
    pub id: Option<String>,
    pub name: String,
    pub tab: String,
    /// Zone-level `byte` attribute when present.
    pub byte: Option<u32>,
    pub zone_type: String,
    pub form_type: String,
    pub read_only: bool,
    pub zone_length: Option<u32>,
    pub comment: Option<String>,
    pub params: Vec<CodingParam>,
}

impl CodingZone {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("zone".into(), jstr(self.zone_id.clone())),
            ("id".into(), jopt(&self.id)),
            ("name".into(), jstr(self.name.clone())),
            ("tab".into(), jstr(self.tab.clone())),
            (
                "byte".into(),
                self.byte.map(|v| Json::Number(v as f64)).unwrap_or(Json::Null),
            ),
            ("type".into(), jstr(self.zone_type.clone())),
            ("form_type".into(), jstr(self.form_type.clone())),
            ("read_only".into(), Json::Bool(self.read_only)),
            (
                "zone_length".into(),
                self.zone_length
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            ("comment".into(), jopt(&self.comment)),
            (
                "params".into(),
                Json::Array(self.params.iter().map(CodingParam::to_json).collect()),
            ),
        ])
    }
}

/// One parsed PyPSADiag ECU JSON document.
#[derive(Clone, Debug, PartialEq)]
pub struct PyPsadiagEcu {
    /// File path relative to the scanned `json/` directory (or path supplied
    /// to the single-file loader).
    pub source: String,
    pub name: String,
    pub tx_id: u32,
    pub rx_id: u32,
    pub lin_id: Option<u32>,
    pub protocol: String,
    pub key_type: String,
    pub keys: Vec<EcuKey>,
    pub coding: bool,
    pub errors: bool,
    pub dtc_lookup: Option<String>,
    pub include_zone_object: Option<String>,
    pub comment: Option<String>,
    pub tabs: Vec<(String, String)>,
    pub zones: Vec<CodingZone>,
}

const ZONE_META_KEYS: &[&str] = &[
    "id",
    "tab",
    "name",
    "byte",
    "type",
    "form_type",
    "mask",
    "params",
    "read_only",
    "_comment",
    "byte_range",
    "available_logic",
    "zoneLength",
];

fn parse_coding_param(key_hint: Option<&str>, value: &Json) -> Result<CodingParam> {
    if value.as_object().is_none() {
        return Err(Error::Protocol(
            "pypsadiag ECU param must be a JSON object".into(),
        ));
    }
    let extra_name = nonempty_at(Some(value), "extra_name");
    let name_original = nonempty_at(Some(value), "name_original");
    let explicit_id = nonempty_at(Some(value), "id");
    let id = explicit_id
        .clone()
        .or_else(|| extra_name.clone())
        .or_else(|| name_original.clone())
        .or_else(|| key_hint.map(str::to_string))
        .unwrap_or_default();
    let key = key_hint
        .map(str::to_string)
        .unwrap_or_else(|| id.clone());
    let name = jstr_at(Some(value), "name")
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| id.clone());
    let options = match value.get("params") {
        Some(Json::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                if item.as_object().is_none() {
                    return Err(Error::Protocol(
                        "pypsadiag ECU option must be a JSON object".into(),
                    ));
                }
                out.push(CodingOption {
                    name: jstr_at(Some(item), "name").unwrap_or("").to_string(),
                    mask: nonempty_at(Some(item), "mask"),
                    value: nonempty_at(Some(item), "value"),
                });
            }
            out
        }
        _ => Vec::new(),
    };
    let tooltip = nonempty_at(Some(value), "tooltip")
        .or_else(|| nonempty_at(Some(value), "cfg_tooltip"))
        .or_else(|| nonempty_at(Some(value), "alt_name"));
    Ok(CodingParam {
        key,
        id,
        name,
        name_original,
        extra_name,
        tab: nonempty_at(Some(value), "tab"),
        byte: ju32_at(Some(value), "byte"),
        byte_range: ju32_at(Some(value), "byte_range"),
        zone_length: ju32_at(Some(value), "zoneLength"),
        param_type: jstr_at(Some(value), "type").unwrap_or("").to_string(),
        form_type: jstr_at(Some(value), "form_type").unwrap_or("").to_string(),
        mask: nonempty_at(Some(value), "mask"),
        available_logic: nonempty_at(Some(value), "available_logic"),
        read_only: json_bool_loose(value.get("read_only")),
        scale: jnum_at(Some(value), "scale"),
        offset: jnum_at(Some(value), "offset"),
        min: jnum_at(Some(value), "min"),
        max: jnum_at(Some(value), "max"),
        unit: nonempty_at(Some(value), "unit"),
        default_value: nonempty_at(Some(value), "value"),
        params_ref: nonempty_at(Some(value), "params_ref"),
        tooltip,
        comment: nonempty_at(Some(value), "comment"),
        options,
    })
}

fn parse_coding_zone(zone_id: &str, value: &Json) -> Result<CodingZone> {
    if value.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "pypsadiag ECU zone '{zone_id}' must be a JSON object"
        )));
    }
    let id = nonempty_at(Some(value), "id");
    let name = jstr_at(Some(value), "name")
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| zone_id.to_string());
    let mut params = Vec::new();
    if let Some(Json::Array(items)) = value.get("params") {
        for item in items {
            params.push(parse_coding_param(None, item)?);
        }
    } else if let Some(Json::Object(entries)) = value.get("params") {
        for (key, item) in entries {
            params.push(parse_coding_param(Some(key), item)?);
        }
    }
    for (key, item) in value.as_object().unwrap_or(&[]) {
        if ZONE_META_KEYS.contains(&key.as_str()) {
            continue;
        }
        if item.as_object().is_some() {
            params.push(parse_coding_param(Some(key), item)?);
        }
    }
    Ok(CodingZone {
        zone_id: zone_id.to_string(),
        id,
        name,
        tab: jstr_at(Some(value), "tab").unwrap_or("").to_string(),
        byte: ju32_at(Some(value), "byte"),
        zone_type: jstr_at(Some(value), "type").unwrap_or("").to_string(),
        form_type: jstr_at(Some(value), "form_type").unwrap_or("").to_string(),
        read_only: json_bool_loose(value.get("read_only")),
        zone_length: ju32_at(Some(value), "zoneLength"),
        comment: nonempty_at(Some(value), "_comment"),
        params,
    })
}

/// Parse one PyPSADiag ECU coding JSON document from text.
pub fn parse_pypsadiag_ecu_json(input: &str) -> Result<PyPsadiagEcu> {
    let root = json::parse(strip_bom(input))?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "pypsadiag ECU JSON root must be an object".into(),
        ));
    }
    let obj = Some(&root);
    let name = jstr_at(obj, "name")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::Protocol("pypsadiag ECU JSON: missing name".into()))?
        .to_string();
    let tx_id = require_hex_u32(root.get("tx_id"), &format!("pypsadiag ECU '{name}' tx_id"))?;
    let rx_id = require_hex_u32(root.get("rx_id"), &format!("pypsadiag ECU '{name}' rx_id"))?;
    let lin_id = match root.get("lin_id") {
        None | Some(Json::Null) => None,
        value => Some(require_hex_u32(
            value,
            &format!("pypsadiag ECU '{name}' lin_id"),
        )?),
    };
    let protocol = jstr_at(obj, "protocol")
        .ok_or_else(|| Error::Protocol(format!("pypsadiag ECU '{name}': missing protocol")))?
        .to_string();
    let key_type = jstr_at(obj, "key_type")
        .ok_or_else(|| Error::Protocol(format!("pypsadiag ECU '{name}': missing key_type")))?
        .to_string();
    let mut keys = Vec::new();
    match root.get("keys") {
        Some(Json::String(raw)) => keys.push(EcuKey {
            label: "key".into(),
            value: raw.clone(),
            hex: parse_hex_u32(raw),
        }),
        Some(Json::Object(entries)) => {
            for (label, value) in entries {
                let raw = value.as_str().ok_or_else(|| {
                    Error::Protocol(format!(
                        "pypsadiag ECU '{name}' key '{label}' must be a string"
                    ))
                })?;
                keys.push(EcuKey {
                    label: label.clone(),
                    value: raw.to_string(),
                    hex: parse_hex_u32(raw),
                });
            }
        }
        _ => {
            return Err(Error::Protocol(format!(
                "pypsadiag ECU '{name}': missing keys"
            )))
        }
    }
    let mut tabs = Vec::new();
    if let Some(Json::Object(entries)) = root.get("tabs") {
        for (key, value) in entries {
            tabs.push((
                key.clone(),
                value.as_str().unwrap_or("").to_string(),
            ));
        }
    }
    let zone_obj = root
        .get("zones")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol(format!("pypsadiag ECU '{name}': missing zones")))?;
    let mut zones = Vec::new();
    for (zone_id, zone_value) in zone_obj {
        zones.push(parse_coding_zone(zone_id, zone_value)?);
    }
    Ok(PyPsadiagEcu {
        source: String::new(),
        name,
        tx_id,
        rx_id,
        lin_id,
        protocol,
        key_type,
        keys,
        coding: json_bool_loose(root.get("coding")),
        errors: json_bool_loose(root.get("errors")),
        dtc_lookup: nonempty_at(obj, "dtc_lookup"),
        include_zone_object: nonempty_at(obj, "include_zone_object"),
        comment: nonempty_at(obj, "_comment"),
        tabs,
        zones,
    })
}

/// Load and parse one ECU JSON file.
pub fn load_pypsadiag_ecu_json(path: impl AsRef<Path>) -> Result<PyPsadiagEcu> {
    let path = path.as_ref();
    let text = read_text(path)?;
    let mut ecu = parse_pypsadiag_ecu_json(&text)
        .map_err(|e| wrap_context(e, &path.to_string_lossy()))?;
    ecu.source = path.to_string_lossy().into_owned();
    Ok(ecu)
}

/// Recursively load all PyPSADiag ECU JSON files under `dir` (sorted by
/// relative path). Hidden files/directories are skipped. Both `*.json` and
/// extensionless JSON files (the real corpus has `AIRBAG/RBG_UDS`) are read.
pub fn load_pypsadiag_ecus_dir(dir: impl AsRef<Path>) -> Result<Vec<PyPsadiagEcu>> {
    let root = dir.as_ref();
    if !root.is_dir() {
        return Err(Error::Io(format!(
            "stat {}: not a directory",
            root.display()
        )));
    }
    let mut files = Vec::new();
    collect_files_recursive(root, &mut files)?;
    files.retain(|path| match path.extension().and_then(|e| e.to_str()) {
        None => true,
        Some(ext) => ext.eq_ignore_ascii_case("json"),
    });
    files.sort();
    if files.is_empty() {
        return Err(Error::Protocol(format!(
            "no PyPSADiag ECU JSON files found under {}",
            root.display()
        )));
    }
    let mut ecus = Vec::with_capacity(files.len());
    for path in files {
        let rel = relative_display(root, &path);
        let text = read_text(&path)?;
        let mut ecu = parse_pypsadiag_ecu_json(&text)
            .map_err(|e| wrap_context(e, &rel))?;
        ecu.source = rel;
        ecus.push(ecu);
    }
    Ok(ecus)
}

impl PyPsadiagEcu {
    pub fn zone(&self, zone_id: &str) -> Option<&CodingZone> {
        self.zones.iter().find(|z| z.zone_id == zone_id)
    }

    pub fn param_count(&self) -> usize {
        self.zones.iter().map(|z| z.params.len()).sum()
    }

    pub fn option_count(&self) -> usize {
        self.zones
            .iter()
            .flat_map(|z| z.params.iter())
            .map(|p| p.options.len())
            .sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), jstr(self.source.clone())),
            ("name".into(), jstr(self.name.clone())),
            ("tx_id".into(), jstr(format!("{:X}", self.tx_id))),
            ("rx_id".into(), jstr(format!("{:X}", self.rx_id))),
            (
                "lin_id".into(),
                self.lin_id
                    .map(|v| jstr(format!("{v:X}")))
                    .unwrap_or(Json::Null),
            ),
            ("protocol".into(), jstr(self.protocol.clone())),
            ("key_type".into(), jstr(self.key_type.clone())),
            ("keys".into(), jnum(self.keys.len())),
            ("coding".into(), Json::Bool(self.coding)),
            ("errors".into(), Json::Bool(self.errors)),
            ("dtc_lookup".into(), jopt(&self.dtc_lookup)),
            ("tabs".into(), jnum(self.tabs.len())),
            ("zones".into(), jnum(self.zones.len())),
            ("params".into(), jnum(self.param_count())),
            ("options".into(), jnum(self.option_count())),
        ])
    }
}

/// Summary JSON over a parsed ECU list.
pub fn ecus_summary_json(ecus: &[PyPsadiagEcu]) -> Json {
    let mut protocols: BTreeMap<String, usize> = BTreeMap::new();
    let mut key_types: BTreeMap<String, usize> = BTreeMap::new();
    let mut zones = 0usize;
    let mut params = 0usize;
    let mut options = 0usize;
    let mut keys = 0usize;
    let mut hex_keys = 0usize;
    let mut coding_enabled = 0usize;
    let mut errors_enabled = 0usize;
    for ecu in ecus {
        *protocols.entry(ecu.protocol.clone()).or_insert(0) += 1;
        *key_types.entry(ecu.key_type.clone()).or_insert(0) += 1;
        zones += ecu.zones.len();
        params += ecu.param_count();
        options += ecu.option_count();
        keys += ecu.keys.len();
        hex_keys += ecu.keys.iter().filter(|k| k.hex.is_some()).count();
        coding_enabled += usize::from(ecu.coding);
        errors_enabled += usize::from(ecu.errors);
    }
    let map_json = |map: BTreeMap<String, usize>| {
        Json::Object(
            map.into_iter()
                .map(|(k, v)| (k, Json::Number(v as f64)))
                .collect(),
        )
    };
    Json::Object(vec![
        ("ecus".into(), jnum(ecus.len())),
        ("zones".into(), jnum(zones)),
        ("params".into(), jnum(params)),
        ("options".into(), jnum(options)),
        ("keys".into(), jnum(keys)),
        ("hex_keys".into(), jnum(hex_keys)),
        ("coding_enabled".into(), jnum(coding_enabled)),
        ("errors_enabled".into(), jnum(errors_enabled)),
        ("protocols".into(), map_json(protocols)),
        ("key_types".into(), map_json(key_types)),
    ])
}

/// One coding-zone search hit with the matching params (or all params when
/// only the zone metadata matched).
#[derive(Clone, Debug)]
pub struct CodingZoneMatch<'a> {
    pub ecu: &'a PyPsadiagEcu,
    pub zone: &'a CodingZone,
    pub params: Vec<&'a CodingParam>,
}

impl CodingZoneMatch<'_> {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("ecu".into(), jstr(self.ecu.name.clone())),
            ("source".into(), jstr(self.ecu.source.clone())),
            ("zone".into(), jstr(self.zone.zone_id.clone())),
            ("zone_name".into(), jstr(self.zone.name.clone())),
            ("tab".into(), jstr(self.zone.tab.clone())),
            ("type".into(), jstr(self.zone.zone_type.clone())),
            (
                "params".into(),
                Json::Array(self.params.iter().map(|p| p.to_json()).collect()),
            ),
        ])
    }
}

fn lower_contains(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

fn param_matches(param: &CodingParam, q: &str) -> bool {
    q.is_empty()
        || lower_contains(&param.key, q)
        || lower_contains(&param.id, q)
        || lower_contains(&param.name, q)
        || param
            .name_original
            .as_deref()
            .is_some_and(|s| lower_contains(s, q))
        || param
            .extra_name
            .as_deref()
            .is_some_and(|s| lower_contains(s, q))
        || param.options.iter().any(|opt| {
            lower_contains(&opt.name, q)
                || opt
                    .value
                    .as_deref()
                    .is_some_and(|s| lower_contains(s, q))
        })
}

/// Case-insensitive search over all ECU coding zones/params.
///
/// A hit is emitted for each zone whose metadata (zone id/name/tab/type)
/// matches, or that contains at least one matching param. For a metadata-only
/// match all zone params are attached; for a param match only matching params
/// are attached.
pub fn search_coding_zones<'a>(
    ecus: &'a [PyPsadiagEcu],
    query: &str,
) -> Vec<CodingZoneMatch<'a>> {
    let q = query.trim().to_lowercase();
    let mut hits = Vec::new();
    for ecu in ecus {
        for zone in &ecu.zones {
            let zone_hit = q.is_empty()
                || lower_contains(&zone.zone_id, &q)
                || zone.id.as_deref().is_some_and(|s| lower_contains(s, &q))
                || lower_contains(&zone.name, &q)
                || lower_contains(&zone.tab, &q)
                || lower_contains(&zone.zone_type, &q);
            let matched_params: Vec<&CodingParam> = zone
                .params
                .iter()
                .filter(|param| param_matches(param, &q))
                .collect();
            if zone_hit || !matched_params.is_empty() {
                let params = if zone_hit && matched_params.is_empty() {
                    zone.params.iter().collect()
                } else {
                    matched_params
                };
                hits.push(CodingZoneMatch {
                    ecu,
                    zone,
                    params,
                });
            }
        }
    }
    hits
}

/// JSON-array convenience wrapper around [`search_coding_zones`].
pub fn search_coding_zones_json(ecus: &[PyPsadiagEcu], query: &str) -> Vec<Json> {
    search_coding_zones(ecus, query)
        .into_iter()
        .map(|hit| hit.to_json())
        .collect()
}

// ---------------------------------------------------------------------------
// Qt .ts translation XML (Turkish PSA term/DTC dictionary)
// ---------------------------------------------------------------------------

/// One `<message>` entry of a Qt `.ts` translation file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QtTranslation {
    pub context: String,
    pub source: String,
    pub translation: String,
}

impl QtTranslation {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("context".into(), jstr(self.context.clone())),
            ("source".into(), jstr(self.source.clone())),
            ("translation".into(), jstr(self.translation.clone())),
        ])
    }
}

/// Parsed Qt `.ts` translation catalog with exact-source lookup index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationCatalog {
    pub language: String,
    pub source_language: String,
    pub entries: Vec<QtTranslation>,
    index: HashMap<String, usize>,
}

impl TranslationCatalog {
    /// Exact source lookup; preserves leading/trailing whitespace as stored.
    pub fn lookup(&self, source: &str) -> Option<&str> {
        self.index
            .get(source)
            .map(|&idx| self.entries[idx].translation.as_str())
    }

    pub fn lookup_entry(&self, source: &str) -> Option<&QtTranslation> {
        self.index.get(source).map(|&idx| &self.entries[idx])
    }

    /// Case-insensitive substring search over source and translation.
    /// `limit == 0` means unlimited.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&QtTranslation> {
        let q = query.trim().to_lowercase();
        let max = if limit == 0 { usize::MAX } else { limit };
        let mut out = Vec::new();
        for entry in &self.entries {
            if q.is_empty()
                || lower_contains(&entry.source, &q)
                || lower_contains(&entry.translation, &q)
            {
                out.push(entry);
                if out.len() >= max {
                    break;
                }
            }
        }
        out
    }

    /// Number of entries whose translation is identical to the source
    /// (mostly untranslatable PSA keys/codes kept as-is in the `.ts`).
    pub fn identical_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.source == e.translation)
            .count()
    }

    pub fn summary_json(&self) -> Json {
        let identical = self.identical_count();
        Json::Object(vec![
            ("language".into(), jstr(self.language.clone())),
            ("source_language".into(), jstr(self.source_language.clone())),
            ("entries".into(), jnum(self.entries.len())),
            ("identical".into(), jnum(identical)),
            ("translated".into(), jnum(self.entries.len() - identical)),
        ])
    }
}

/// Parse Qt `.ts` XML text through [`crate::xml::parse`].
///
/// Every `<message>` must have a `<source>` child; `<translation>` text is
/// kept verbatim (including meaningful trailing spaces). The root element
/// must be `<TS>`.
pub fn parse_qt_ts_translations(input: &str) -> Result<TranslationCatalog> {
    let root = xml::parse(strip_bom(input))?;
    if root.name != "TS" {
        return Err(Error::Protocol(format!(
            "qt ts: expected root <TS>, got <{}>",
            root.name
        )));
    }
    let language = root.attr("language").unwrap_or("").to_string();
    let source_language = root.attr("sourcelanguage").unwrap_or("").to_string();
    let mut entries = Vec::new();
    for context in root.children_named("context") {
        let context_name = context
            .child("name")
            .map(|name| name.text_trimmed().to_string())
            .unwrap_or_default();
        for message in context.children_named("message") {
            let source = message.child("source").ok_or_else(|| {
                Error::Protocol("qt ts: <message> missing <source> child".into())
            })?;
            let translation = message
                .child("translation")
                .map(|node| node.text.clone())
                .unwrap_or_default();
            entries.push(QtTranslation {
                context: context_name.clone(),
                source: source.text.clone(),
                translation,
            });
        }
    }
    let mut index = HashMap::with_capacity(entries.len());
    for (idx, entry) in entries.iter().enumerate() {
        index.entry(entry.source.clone()).or_insert(idx);
    }
    Ok(TranslationCatalog {
        language,
        source_language,
        entries,
        index,
    })
}

/// Load a `.qt.ts` file (or locate the first `*.qt.ts` file under a dir).
pub fn load_qt_ts_translations(path: impl AsRef<Path>) -> Result<TranslationCatalog> {
    let path = path.as_ref();
    let file = if path.is_file() {
        path.to_path_buf()
    } else if path.is_dir() {
        let mut files = Vec::new();
        collect_files_recursive(path, &mut files)?;
        let mut qts: Vec<PathBuf> = files
            .into_iter()
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".qt.ts"))
            })
            .collect();
        qts.sort();
        qts.into_iter()
            .next()
            .ok_or_else(|| Error::Protocol(format!("no *.qt.ts file under {}", path.display())))?
    } else {
        return Err(Error::Io(format!(
            "stat {}: no such path",
            path.display()
        )));
    };
    let text = read_text(&file)?;
    parse_qt_ts_translations(&text)
        .map_err(|e| wrap_context(e, &file.to_string_lossy()))
}

// ---------------------------------------------------------------------------
// Esco EV OBD Scanner e-CMP PIDs
// ---------------------------------------------------------------------------

/// One e-CMP PID/DID definition from `stellantis-ecmp.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct EcmpPid {
    pub did: u16,
    /// Raw DID string from JSON (e.g. `0xD410`).
    pub did_raw: String,
    pub name_en: String,
    pub name_fi: String,
    pub unit: Option<String>,
    pub bytes: Option<u32>,
    pub expression: Option<String>,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub columns: Option<u32>,
    pub encoding: Option<String>,
    pub confidence: String,
    pub source: Vec<String>,
    pub notes: Option<String>,
    pub changes: Option<String>,
}

/// One ECU block in the e-CMP dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct EcmpEcu {
    pub id: String,
    pub name_en: String,
    pub name_fi: String,
    pub request_id: u32,
    pub response_id: u32,
    pub notes: String,
    pub dids: Vec<EcmpPid>,
}

/// One live-data entry from the e-CMP `live` object.
#[derive(Clone, Debug, PartialEq)]
pub struct EcmpLive {
    pub key: String,
    pub ecu: String,
    pub did: u16,
    pub poll: String,
    pub expression: Option<String>,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub bytes: Option<u32>,
    pub columns: Option<u32>,
}

/// Parsed e-CMP dataset with preserved license/attribution provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct EcmpPidDataset {
    pub schema: u32,
    pub version: u32,
    pub license: String,
    pub attribution: String,
    pub platform_name: String,
    pub cars: String,
    pub elm_protocol: String,
    pub ecus: Vec<EcmpEcu>,
    pub live: Vec<EcmpLive>,
    pub blocks: usize,
}

impl EcmpPidDataset {
    pub fn total_dids(&self) -> usize {
        self.ecus.iter().map(|e| e.dids.len()).sum()
    }

    pub fn ecu(&self, id: &str) -> Option<&EcmpEcu> {
        self.ecus.iter().find(|e| e.id.eq_ignore_ascii_case(id))
    }

    pub fn find_pid(&self, ecu_id: &str, did: u16) -> Option<&EcmpPid> {
        self.ecu(ecu_id)?
            .dids
            .iter()
            .find(|pid| pid.did == did)
    }

    pub fn live(&self, key: &str) -> Option<&EcmpLive> {
        self.live.iter().find(|l| l.key == key)
    }

    pub fn summary_json(&self) -> Json {
        let ecus: Vec<Json> = self
            .ecus
            .iter()
            .map(|ecu| {
                Json::Object(vec![
                    ("id".into(), jstr(ecu.id.clone())),
                    ("name_en".into(), jstr(ecu.name_en.clone())),
                    ("request_id".into(), jstr(format!("{:X}", ecu.request_id))),
                    ("response_id".into(), jstr(format!("{:X}", ecu.response_id))),
                    ("dids".into(), jnum(ecu.dids.len())),
                ])
            })
            .collect();
        Json::Object(vec![
            ("schema".into(), jnum(self.schema as usize)),
            ("version".into(), jnum(self.version as usize)),
            ("license".into(), jstr(self.license.clone())),
            ("attribution".into(), jstr(self.attribution.clone())),
            ("platform".into(), jstr(self.platform_name.clone())),
            ("cars".into(), jstr(self.cars.clone())),
            ("elm_protocol".into(), jstr(self.elm_protocol.clone())),
            ("ecus".into(), jnum(self.ecus.len())),
            ("dids".into(), jnum(self.total_dids())),
            ("live".into(), jnum(self.live.len())),
            ("blocks".into(), jnum(self.blocks)),
            ("ecu_list".into(), Json::Array(ecus)),
        ])
    }
}

/// Parse `stellantis-ecmp.json` (e-CMP schema 2 PID dataset).
pub fn parse_ecmp_pid_json(input: &str) -> Result<EcmpPidDataset> {
    let root = json::parse(strip_bom(input))?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "ecmp dataset JSON root must be an object".into(),
        ));
    }
    let schema = ju32_at(Some(&root), "schema").unwrap_or(0);
    let version = ju32_at(Some(&root), "version").unwrap_or(0);
    let license = jstr_at(Some(&root), "license").unwrap_or("").to_string();
    let attribution = jstr_at(Some(&root), "attribution").unwrap_or("").to_string();
    let platform = root.get("platform");
    let platform_name = jstr_at(platform, "name").unwrap_or("").to_string();
    let cars = jstr_at(platform, "cars").unwrap_or("").to_string();
    let elm_protocol = jstr_at(platform, "elm_protocol").unwrap_or("").to_string();
    let ecu_items = root
        .get("ecus")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol("ecmp dataset: missing ecus array".into()))?;
    let mut ecus = Vec::new();
    for ecu_value in ecu_items {
        if ecu_value.as_object().is_none() {
            return Err(Error::Protocol("ecmp dataset: ecu must be an object".into()));
        }
        let id = jstr_at(Some(ecu_value), "id")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::Protocol("ecmp dataset: ecu missing id".into()))?
            .to_string();
        let (name_en, name_fi) = localized_pair(ecu_value.get("name"));
        let request_id = require_hex_u32(
            ecu_value.get("request"),
            &format!("ecmp ecu '{id}' request"),
        )?;
        let response_id = require_hex_u32(
            ecu_value.get("response"),
            &format!("ecmp ecu '{id}' response"),
        )?;
        let notes = jstr_at(Some(ecu_value), "notes").unwrap_or("").to_string();
        let empty = Vec::new();
        let did_items = ecu_value
            .get("dids")
            .and_then(Json::as_array)
            .unwrap_or(&empty);
        let mut dids = Vec::new();
        for did_value in did_items {
            if did_value.as_object().is_none() {
                return Err(Error::Protocol(format!(
                    "ecmp ecu '{id}': did entry must be an object"
                )));
            }
            let did_raw = did_value
                .get("did")
                .and_then(Json::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("ecmp ecu '{id}': did entry missing did"))
                })?
                .to_string();
            let did = parse_hex_u32(&did_raw)
                .filter(|v| *v <= 0xFFFF)
                .map(|v| v as u16)
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "ecmp ecu '{id}': invalid did '{did_raw}'"
                    ))
                })?;
            let (name_en, name_fi) = localized_pair(did_value.get("name"));
            dids.push(EcmpPid {
                did,
                did_raw,
                name_en,
                name_fi,
                unit: nonempty_at(Some(did_value), "unit"),
                bytes: ju32_at(Some(did_value), "bytes"),
                expression: nonempty_at(Some(did_value), "expression"),
                scale: jnum_at(Some(did_value), "scale"),
                offset: jnum_at(Some(did_value), "offset"),
                columns: ju32_at(Some(did_value), "columns"),
                encoding: nonempty_at(Some(did_value), "encoding"),
                confidence: jstr_at(Some(did_value), "confidence")
                    .unwrap_or("")
                    .to_string(),
                source: json_str_list(did_value.get("source")),
                notes: nonempty_at(Some(did_value), "notes"),
                changes: nonempty_at(Some(did_value), "changes"),
            });
        }
        ecus.push(EcmpEcu {
            id,
            name_en,
            name_fi,
            request_id,
            response_id,
            notes,
            dids,
        });
    }
    let mut live = Vec::new();
    if let Some(entries) = root.get("live").and_then(Json::as_object) {
        for (key, value) in entries {
            if value.as_object().is_none() {
                return Err(Error::Protocol(format!(
                    "ecmp live '{key}': entry must be an object"
                )));
            }
            let ecu = jstr_at(Some(value), "ecu")
                .ok_or_else(|| Error::Protocol(format!("ecmp live '{key}': missing ecu")))?
                .to_string();
            let did = require_hex_u16(
                value.get("did"),
                &format!("ecmp live '{key}' did"),
            )?;
            live.push(EcmpLive {
                key: key.clone(),
                ecu,
                did,
                poll: jstr_at(Some(value), "poll").unwrap_or("").to_string(),
                expression: nonempty_at(Some(value), "expression"),
                scale: jnum_at(Some(value), "scale"),
                offset: jnum_at(Some(value), "offset"),
                min: jnum_at(Some(value), "min"),
                max: jnum_at(Some(value), "max"),
                bytes: ju32_at(Some(value), "bytes"),
                columns: ju32_at(Some(value), "columns"),
            });
        }
    }
    let blocks = root
        .get("blocks")
        .and_then(Json::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    Ok(EcmpPidDataset {
        schema,
        version,
        license,
        attribution,
        platform_name,
        cars,
        elm_protocol,
        ecus,
        live,
        blocks,
    })
}

/// Load an e-CMP `stellantis-ecmp.json` file, or search `path` (directory)
/// recursively for that file name.
pub fn load_ecmp_pid_json(path: impl AsRef<Path>) -> Result<EcmpPidDataset> {
    let path = path.as_ref();
    let file = if path.is_file() {
        path.to_path_buf()
    } else if path.is_dir() {
        find_named_file(path, "stellantis-ecmp.json")?.ok_or_else(|| {
            Error::Protocol(format!(
                "stellantis-ecmp.json not found under {}",
                path.display()
            ))
        })?
    } else {
        return Err(Error::Io(format!(
            "stat {}: no such path",
            path.display()
        )));
    };
    let text = read_text(&file)?;
    parse_ecmp_pid_json(&text)
        .map_err(|e| wrap_context(e, &file.to_string_lossy()))
}

// ---------------------------------------------------------------------------
// Alfa Romeo Giulia/Stelvio CarScanner PIDs (CSV / CSP JSON / dashboard)
// ---------------------------------------------------------------------------

pub const ALFA_CSV_HEADER: [&str; 8] = [
    "Long description",
    "Short description",
    "Header",
    "Command ID (PID)",
    "Formula",
    "Measure unit",
    "Max value",
    "Min value",
];

/// One row of `custompids.csv` (semicolon-separated CarScanner table).
#[derive(Clone, Debug, PartialEq)]
pub struct AlfaPid {
    pub long_description: String,
    pub short_description: String,
    pub header: String,
    pub command: String,
    pub formula: String,
    pub unit: String,
    pub max_value: f64,
    pub min_value: f64,
}

impl AlfaPid {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("long_description".into(), jstr(self.long_description.clone())),
            ("short_description".into(), jstr(self.short_description.clone())),
            ("header".into(), jstr(self.header.clone())),
            ("command".into(), jstr(self.command.clone())),
            ("formula".into(), jstr(self.formula.clone())),
            ("unit".into(), jstr(self.unit.clone())),
            ("max".into(), Json::Number(self.max_value)),
            ("min".into(), Json::Number(self.min_value)),
        ])
    }
}

/// One entry of `custompids.csp` (CarScanner JSON export).
#[derive(Clone, Debug, PartialEq)]
pub struct AlfaCspPid {
    pub id: Option<u32>,
    pub command: String,
    pub header: String,
    pub formula: String,
    pub name: String,
    pub short_name: String,
    pub unit_code: Option<u32>,
    pub max: f64,
    pub min: f64,
    pub mul: f64,
    pub div: f64,
    pub ofs: f64,
    pub signed: bool,
    pub data_length: Option<u32>,
    pub skip_cycles: Option<u32>,
}

impl AlfaCspPid {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "id".into(),
                self.id.map(|v| Json::Number(v as f64)).unwrap_or(Json::Null),
            ),
            ("command".into(), jstr(self.command.clone())),
            ("header".into(), jstr(self.header.clone())),
            ("formula".into(), jstr(self.formula.clone())),
            ("name".into(), jstr(self.name.clone())),
            ("short_name".into(), jstr(self.short_name.clone())),
            (
                "unit_code".into(),
                self.unit_code
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            ("max".into(), Json::Number(self.max)),
            ("min".into(), Json::Number(self.min)),
            ("mul".into(), Json::Number(self.mul)),
            ("div".into(), Json::Number(self.div)),
            ("ofs".into(), Json::Number(self.ofs)),
            ("signed".into(), Json::Bool(self.signed)),
            (
                "data_length".into(),
                self.data_length
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            (
                "skip_cycles".into(),
                self.skip_cycles
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

/// One dashboard page from `dashboardv2.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlfaDashboard {
    pub title: String,
    pub dashboard_type: Option<u32>,
    pub item_count: usize,
    pub pid_ids: Vec<u32>,
}

impl AlfaDashboard {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("title".into(), jstr(self.title.clone())),
            (
                "dashboard_type".into(),
                self.dashboard_type
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
            ("items".into(), jnum(self.item_count)),
            (
                "pid_ids".into(),
                Json::Array(
                    self.pid_ids
                        .iter()
                        .map(|id| Json::Number(*id as f64))
                        .collect(),
                ),
            ),
        ])
    }
}

/// Combined Alfa Giulia/Stelvio PID dataset (CSV + CSP JSON + dashboards).
#[derive(Clone, Debug, PartialEq)]
pub struct AlfaPidDataset {
    pub csv: Vec<AlfaPid>,
    pub csp: Vec<AlfaCspPid>,
    pub dashboards: Vec<AlfaDashboard>,
}

impl AlfaPidDataset {
    pub fn csv_header_count(&self, header: &str) -> usize {
        self.csv.iter().filter(|p| p.header == header).count()
    }

    pub fn summary_json(&self) -> Json {
        let dashboard_items: usize = self.dashboards.iter().map(|d| d.item_count).sum();
        let dashboard_pid_refs: usize = self
            .dashboards
            .iter()
            .map(|d| d.pid_ids.len())
            .sum();
        Json::Object(vec![
            ("csv_pids".into(), jnum(self.csv.len())),
            ("csp_pids".into(), jnum(self.csp.len())),
            ("dashboards".into(), jnum(self.dashboards.len())),
            ("dashboard_items".into(), jnum(dashboard_items)),
            ("dashboard_pid_refs".into(), jnum(dashboard_pid_refs)),
        ])
    }
}

fn parse_csv_rows(input: &str) -> Result<Vec<Vec<String>>> {
    let text = strip_bom(input);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if !field_started && field.is_empty() => {
                in_quotes = true;
                field_started = true;
            }
            ';' => {
                row.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    // CRLF: let the '\n' terminate the row.
                } else {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    field_started = false;
                }
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                field_started = false;
            }
            _ => {
                field.push(ch);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err(Error::Protocol(
            "alfa csv: unterminated quoted field".into(),
        ));
    }
    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// Parse Alfa Giulia/Stelvio `custompids.csv` text (UTF-8 BOM tolerated).
pub fn parse_alfa_pid_csv(input: &str) -> Result<Vec<AlfaPid>> {
    let rows = parse_csv_rows(input)?;
    let mut iter = rows.into_iter().filter(|row| {
        !(row.len() == 1 && row[0].trim().is_empty())
    });
    let header = iter
        .next()
        .ok_or_else(|| Error::Protocol("alfa csv: missing header row".into()))?;
    let header_values: Vec<&str> = header.iter().map(|s| s.trim()).collect();
    if header_values.len() != ALFA_CSV_HEADER.len()
        || header_values
            .iter()
            .zip(ALFA_CSV_HEADER.iter())
            .any(|(got, want)| *got != *want)
    {
        return Err(Error::Protocol(format!(
            "alfa csv: unexpected header {:?}",
            header_values
        )));
    }
    let mut pids = Vec::new();
    for (idx, row) in iter.enumerate() {
        let line_no = idx + 2;
        if row.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        if row.len() != ALFA_CSV_HEADER.len() {
            return Err(Error::Protocol(format!(
                "alfa csv row {line_no}: expected {} columns, got {}",
                ALFA_CSV_HEADER.len(),
                row.len()
            )));
        }
        let header_code = row[2].trim().to_string();
        let command = row[3].trim().to_string();
        if !is_hex_text(&header_code) || header_code.len() % 2 != 0 {
            // CAN header ids in this corpus are 3-byte hex values ("DA10F1").
            return Err(Error::Protocol(format!(
                "alfa csv row {line_no}: invalid header '{header_code}'"
            )));
        }
        if !is_hex_text(&command) {
            return Err(Error::Protocol(format!(
                "alfa csv row {line_no}: invalid command id '{command}'"
            )));
        }
        let max_value = row[6]
            .trim()
            .parse::<f64>()
            .map_err(|_| {
                Error::Protocol(format!(
                    "alfa csv row {line_no}: invalid max value '{}'",
                    row[6].trim()
                ))
            })?;
        let min_value = row[7]
            .trim()
            .parse::<f64>()
            .map_err(|_| {
                Error::Protocol(format!(
                    "alfa csv row {line_no}: invalid min value '{}'",
                    row[7].trim()
                ))
            })?;
        pids.push(AlfaPid {
            long_description: row[0].trim().to_string(),
            short_description: row[1].trim().to_string(),
            header: header_code,
            command,
            formula: row[4].trim().to_string(),
            unit: row[5].trim().to_string(),
            max_value,
            min_value,
        });
    }
    Ok(pids)
}

/// Parse Alfa Giulia/Stelvio `custompids.csp` JSON text (UTF-8 BOM tolerated).
pub fn parse_alfa_pid_csp_json(input: &str) -> Result<Vec<AlfaCspPid>> {
    let root = json::parse(strip_bom(input))?;
    let arr = root
        .as_array()
        .ok_or_else(|| Error::Protocol("alfa csp: JSON root must be an array".into()))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "alfa csp[{idx}]: entry must be an object"
            )));
        }
        let require_str = |key: &str| -> Result<String> {
            item.get(key)
                .and_then(Json::as_str)
                .map(str::to_string)
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "alfa csp[{idx}]: missing string field '{key}'"
                    ))
                })
        };
        let command = require_str("CMD")?;
        let header = require_str("HDR")?;
        if !is_hex_text(&command) {
            return Err(Error::Protocol(format!(
                "alfa csp[{idx}]: invalid CMD '{command}'"
            )));
        }
        if !is_hex_text(&header) {
            return Err(Error::Protocol(format!(
                "alfa csp[{idx}]: invalid HDR '{header}'"
            )));
        }
        let formula = require_str("FR")?;
        let max = item
            .get("MAX")
            .and_then(Json::as_f64)
            .ok_or_else(|| Error::Protocol(format!("alfa csp[{idx}]: missing numeric MAX")))?;
        let min = item
            .get("MIN")
            .and_then(Json::as_f64)
            .ok_or_else(|| Error::Protocol(format!("alfa csp[{idx}]: missing numeric MIN")))?;
        out.push(AlfaCspPid {
            id: ju32_at(Some(item), "Id"),
            command,
            header,
            formula,
            name: jstr_at(Some(item), "NM").unwrap_or("").to_string(),
            short_name: jstr_at(Some(item), "SNM").unwrap_or("").to_string(),
            unit_code: ju32_at(Some(item), "UN"),
            max,
            min,
            mul: jnum_at(Some(item), "MUL").unwrap_or(1.0),
            div: jnum_at(Some(item), "DIV").unwrap_or(1.0),
            ofs: jnum_at(Some(item), "OFS").unwrap_or(0.0),
            signed: json_bool_loose(item.get("SIG")),
            data_length: ju32_at(Some(item), "DL"),
            skip_cycles: ju32_at(Some(item), "SkipCycles"),
        });
    }
    Ok(out)
}

/// Parse Alfa `dashboardv2.json` text (array of dashboard pages).
pub fn parse_alfa_dashboards_json(input: &str) -> Result<Vec<AlfaDashboard>> {
    let root = json::parse(strip_bom(input))?;
    let arr = root.as_array().ok_or_else(|| {
        Error::Protocol("alfa dashboards: JSON root must be an array".into())
    })?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, page) in arr.iter().enumerate() {
        if page.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "alfa dashboard[{idx}]: entry must be an object"
            )));
        }
        let title = jstr_at(Some(page), "Title").unwrap_or("").to_string();
        let dashboard_type = ju32_at(Some(page), "DashboardType");
        let mut item_count = 0usize;
        let mut pid_ids = Vec::new();
        if let Some(items) = page.get("Items").and_then(Json::as_array) {
            item_count = items.len();
            for item in items {
                if let Some(sources) = item.get("DataSources").and_then(Json::as_array) {
                    for ds in sources {
                        if let Some(pid) = ds.get("PID_Id").and_then(Json::as_u32) {
                            pid_ids.push(pid);
                        }
                    }
                }
            }
        }
        out.push(AlfaDashboard {
            title,
            dashboard_type,
            item_count,
            pid_ids,
        });
    }
    Ok(out)
}

pub fn load_alfa_pids_csv(path: impl AsRef<Path>) -> Result<Vec<AlfaPid>> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_alfa_pid_csv(&text).map_err(|e| wrap_context(e, &path.to_string_lossy()))
}

pub fn load_alfa_pids_csp(path: impl AsRef<Path>) -> Result<Vec<AlfaCspPid>> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_alfa_pid_csp_json(&text).map_err(|e| wrap_context(e, &path.to_string_lossy()))
}

pub fn load_alfa_dashboards_json(path: impl AsRef<Path>) -> Result<Vec<AlfaDashboard>> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_alfa_dashboards_json(&text).map_err(|e| wrap_context(e, &path.to_string_lossy()))
}

/// Load `custompids.csv`, `custompids.csp` and (if present) `dashboardv2.json`
/// from an Alfa Giulia/Stelvio data directory (or find these names under it).
pub fn load_alfa_pids_dir(dir: impl AsRef<Path>) -> Result<AlfaPidDataset> {
    let root = dir.as_ref();
    if !root.is_dir() {
        return Err(Error::Io(format!(
            "stat {}: not a directory",
            root.display()
        )));
    }
    let csv_path = find_named_file(root, "custompids.csv")?.ok_or_else(|| {
        Error::Protocol(format!(
            "custompids.csv not found under {}",
            root.display()
        ))
    })?;
    let csp_path = find_named_file(root, "custompids.csp")?.ok_or_else(|| {
        Error::Protocol(format!(
            "custompids.csp not found under {}",
            root.display()
        ))
    })?;
    let dashboards = match find_named_file(root, "dashboardv2.json")? {
        Some(path) => load_alfa_dashboards_json(path)?,
        None => Vec::new(),
    };
    Ok(AlfaPidDataset {
        csv: load_alfa_pids_csv(csv_path)?,
        csp: load_alfa_pids_csp(csp_path)?,
        dashboards,
    })
}

// ---------------------------------------------------------------------------
// Combined summary helper for CLI
// ---------------------------------------------------------------------------

/// Combined summary JSON for `pypsadiag summary`-style CLI commands.
pub fn pypsadiag_summary_json(
    dtc: &DtcCatalog,
    ecus: &[PyPsadiagEcu],
    translations: &TranslationCatalog,
) -> Json {
    Json::Object(vec![
        ("dtc".into(), dtc.summary_json()),
        ("ecus".into(), ecus_summary_json(ecus)),
        ("translations".into(), translations.summary_json()),
    ])
}

// ---------------------------------------------------------------------------
// Tests (real local data + malformed-input errors + simulator smoke)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddt4all_ecu::{simulate_read_did, EcuDatabase, ImportedTransport};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::sync::OnceLock;

    fn stellantis_root() -> Option<PathBuf> {
        ["data/stellantis", "../../data/stellantis"]
            .into_iter()
            .map(PathBuf::from)
            .find(|path| path.join("pypsadiag").is_dir())
    }

    fn dtc_catalog() -> Option<&'static DtcCatalog> {
        static CACHE: OnceLock<Option<DtcCatalog>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = stellantis_root()?;
                Some(
                    parse_pypsadiag_dtc_dir(root.join("pypsadiag/data/dtc"))
                        .expect("parse real PyPSADiag DTC dir"),
                )
            })
            .as_ref()
    }

    fn ecus() -> Option<&'static Vec<PyPsadiagEcu>> {
        static CACHE: OnceLock<Option<Vec<PyPsadiagEcu>>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = stellantis_root()?;
                Some(
                    load_pypsadiag_ecus_dir(root.join("pypsadiag/json"))
                        .expect("parse real PyPSADiag ECU JSON dir"),
                )
            })
            .as_ref()
    }

    fn translations() -> Option<&'static TranslationCatalog> {
        static CACHE: OnceLock<Option<TranslationCatalog>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = stellantis_root()?;
                Some(
                    load_qt_ts_translations(
                        root.join("pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts"),
                    )
                    .expect("parse real Turkish Qt .ts translations"),
                )
            })
            .as_ref()
    }

    fn ecmp() -> Option<&'static EcmpPidDataset> {
        static CACHE: OnceLock<Option<EcmpPidDataset>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = stellantis_root()?;
                Some(
                    load_ecmp_pid_json(
                        root.join("esco-ev-obd-scanner/EscoEvObdScanner/cars/stellantis-ecmp.json"),
                    )
                    .expect("parse real e-CMP PID dataset"),
                )
            })
            .as_ref()
    }

    fn alfa() -> Option<&'static AlfaPidDataset> {
        static CACHE: OnceLock<Option<AlfaPidDataset>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = stellantis_root()?;
                Some(
                    load_alfa_pids_dir(root.join("alfa-giulia-stelvio-pids"))
                        .expect("parse real Alfa Giulia/Stelvio PID dataset"),
                )
            })
            .as_ref()
    }

    #[test]
    fn pypsadiag_dtc_real_data_counts_metadata_and_lookup() {
        let Some(cat) = dtc_catalog() else { return; };
        assert_eq!(cat.files.len(), 29);
        assert_eq!(cat.entries.len(), 10052);
        assert!(cat.files.iter().all(|f| f.comment.is_some()));
        let aas = cat.files.iter().find(|f| f.module == "AAS").unwrap();
        assert_eq!(aas.entries.len(), 100);
        assert_eq!(
            aas.comment.as_deref(),
            Some(
                "AAS DTC Codes grabbed from Diagbox FDB. ECUTYPE union: AAS, AAS_MMC, AAS_UDS, AAS_UDS_G6. Conflicting labels resolved by majority vote across ECUTYPEs."
            )
        );
        let bcm = cat.files.iter().find(|f| f.module == "BCM").unwrap();
        assert_eq!(bcm.entries.len(), 653);
        assert!(bcm
            .comment
            .as_deref()
            .is_some_and(|c| c.starts_with("BCM DTC Codes grabbed from Diagbox FDB.")));
        assert_eq!(
            cat.files
                .iter()
                .find(|f| f.module == "INJ")
                .unwrap()
                .entries
                .len(),
            2428
        );
        assert_eq!(
            cat.files
                .iter()
                .find(|f| f.module == "VCU")
                .unwrap()
                .entries
                .len(),
            980
        );

        let hit = lookup_dtc(cat, "b1000").expect("AAS B1000");
        assert_eq!(hit.module, "AAS");
        assert_eq!(
            hit.description,
            "Parking assistance ECU calibration downloading fault"
        );
        let bcm_hit = cat.lookup_in("BCM", "B1000").expect("BCM B1000");
        assert_eq!(bcm_hit.description, "Calibration download");
        assert!(lookup_dtc(cat, "ZZ9999").is_none());

        let search = cat.search("calibration download");
        assert!(search.iter().any(|e| e.module == "AAS" && e.code == "B1000"));
        assert!(search.iter().any(|e| e.module == "BCM" && e.code == "B1000"));
        assert!(search_dtc(cat, "parking assistance").len() >= 2);

        let summary = cat.summary_json();
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(29));
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(10052));
        assert_eq!(
            summary.get("with_comment").and_then(Json::as_u32),
            Some(29)
        );
        assert!(json::stringify(&summary).contains("\"entries\":10052"));
    }

    #[test]
    fn pypsadiag_ecu_real_data_counts_fields_and_keys() {
        let Some(ecus) = ecus() else { return; };
        assert_eq!(ecus.len(), 54, "53 *.json + extensionless AIRBAG/RBG_UDS");
        let zones: usize = ecus.iter().map(|e| e.zones.len()).sum();
        let params: usize = ecus.iter().map(|e| e.param_count()).sum();
        let options: usize = ecus.iter().map(|e| e.option_count()).sum();
        let keys: usize = ecus.iter().map(|e| e.keys.len()).sum();
        let hex_keys: usize = ecus
            .iter()
            .flat_map(|e| e.keys.iter())
            .filter(|k| k.hex.is_some())
            .count();
        let tabs: usize = ecus.iter().map(|e| e.tabs.len()).sum();
        assert_eq!(zones, 1077);
        assert_eq!(params, 3707);
        assert_eq!(options, 12156);
        assert_eq!(keys, 92);
        assert_eq!(hex_keys, 85);
        assert_eq!(tabs, 190);
        assert_eq!(ecus.iter().filter(|e| e.coding).count(), 47);
        assert_eq!(ecus.iter().filter(|e| e.errors).count(), 48);
        assert_eq!(ecus.iter().filter(|e| e.protocol == "uds").count(), 44);
        assert_eq!(ecus.iter().filter(|e| e.protocol == "kwp_hab").count(), 9);
        assert_eq!(ecus.iter().filter(|e| e.protocol == "kwp_is").count(), 1);
        assert_eq!(ecus.iter().filter(|e| e.lin_id.is_some()).count(), 3);
        assert!(ecus.iter().all(|e| e.tx_id != 0 && e.rx_id != 0));
        assert!(ecus.iter().all(|e| !e.name.is_empty()));

        let vcu = ecus
            .iter()
            .find(|e| e.source == "VCU/E_VCU.json")
            .expect("VCU/E_VCU.json");
        assert_eq!(vcu.name, "E_VCU_CTE1");
        assert_eq!(vcu.tx_id, 0x6A2);
        assert_eq!(vcu.rx_id, 0x682);
        assert_eq!(vcu.protocol, "uds");
        assert_eq!(vcu.key_type, "single");
        assert_eq!(vcu.keys.len(), 1);
        assert_eq!(vcu.keys[0].value, "0107");
        assert_eq!(vcu.keys[0].hex, Some(0x0107));
        assert!(vcu.coding && vcu.errors);
        assert_eq!(vcu.dtc_lookup.as_deref(), Some("data/dtc/VCU.json"));
        assert_eq!(vcu.tabs.len(), 2);
        let vcu_zone = vcu.zone("2101").unwrap();
        assert_eq!(vcu_zone.params.len(), 1);
        let acc = &vcu_zone.params[0];
        assert_eq!(acc.id, "CFG_ACC_PRESENCE");
        assert_eq!(acc.name, "Adapted cruise control (ACC)");
        assert_eq!(acc.byte, Some(3));
        assert_eq!(acc.param_type, "bool");
        assert_eq!(acc.form_type, "combobox");
        assert_eq!(acc.mask.as_deref(), Some("10000000"));
        assert_eq!(acc.options.len(), 2);
        assert_eq!(acc.options[0].name, "Function ABSENT");
        assert_eq!(acc.options[0].mask.as_deref(), Some("10000000"));
        assert_eq!(acc.options[1].name, "Function present");
        assert_eq!(acc.options[1].mask.as_deref(), Some("00000000"));

        let aas = ecus
            .iter()
            .find(|e| e.source == "AAS/AAS_UDS_G5.json")
            .expect("AAS/AAS_UDS_G5.json");
        assert_eq!(aas.name, "AAS UDS G5");
        assert_eq!(aas.tx_id, 0x75D);
        assert_eq!(aas.rx_id, 0x65D);
        assert!(aas.coding, "string \"true\" accepted");
        assert_eq!(aas.keys.len(), 2);
        assert_eq!(aas.keys[0].label, "key 1");
        assert_eq!(aas.keys[0].value, "D1F5");
        assert_eq!(aas.keys[0].hex, Some(0xD1F5));
        let inline_zone = aas.zone("2102").unwrap();
        assert_eq!(inline_zone.params.len(), 8);
        let cam = inline_zone
            .params
            .iter()
            .find(|p| p.key == "CFG_BVV_AAS_AVR_000")
            .unwrap();
        assert_eq!(cam.name, "Availability of rear view camera function");
        assert_eq!(cam.byte, Some(0));
        assert_eq!(cam.mask.as_deref(), Some("00000001"));
        assert_eq!(cam.available_logic.as_deref(), Some("active_high"));

        let vci = ecus.iter().find(|e| e.source == "CSR/VCI.json").unwrap();
        assert_eq!(vci.name, "VCI");
        assert_eq!(vci.tx_id, 0x6C8);
        assert_eq!(vci.rx_id, 0x628);
        assert_eq!(vci.lin_id, Some(0x48));
        assert_eq!(vci.keys[0].value, "****");
        assert_eq!(vci.keys[0].hex, None);

        let empty_key = ecus
            .iter()
            .find(|e| e.source == "AFFICHEUR/EMF_A_T6_17_0A_9664222280.json")
            .unwrap();
        assert_eq!(empty_key.key_type, "single");
        assert_eq!(empty_key.keys.len(), 1);
        assert_eq!(empty_key.keys[0].value, "");
        assert_eq!(empty_key.keys[0].hex, None);

        let rbg = ecus
            .iter()
            .find(|e| e.source == "AIRBAG/RBG_UDS")
            .expect("extensionless RBG_UDS file parsed");
        assert_eq!(rbg.name, "AIRBAG UDS");
        assert_eq!(rbg.tx_id, 0x744);
        assert_eq!(rbg.rx_id, 0x644);
        assert_eq!(rbg.zones.len(), 4);

        let summary = ecus_summary_json(ecus);
        assert_eq!(summary.get("ecus").and_then(Json::as_u32), Some(54));
        assert_eq!(summary.get("zones").and_then(Json::as_u32), Some(1077));
        assert_eq!(summary.get("params").and_then(Json::as_u32), Some(3707));
        assert_eq!(summary.get("options").and_then(Json::as_u32), Some(12156));
        assert_eq!(summary.get("keys").and_then(Json::as_u32), Some(92));
        assert_eq!(summary.get("hex_keys").and_then(Json::as_u32), Some(85));
        let text = json::stringify(&summary);
        assert!(text.contains("\"uds\":44"));
        assert!(text.contains("\"single\":22"));
    }

    #[test]
    fn pypsadiag_coding_zone_search_smoke() {
        let Some(ecus) = ecus() else { return; };
        let hits = search_coding_zones(ecus, "CFG_ACC_PRESENCE");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].ecu.name, "E_VCU_CTE1");
        assert_eq!(hits[0].zone.zone_id, "2101");
        assert_eq!(hits[0].params.len(), 1);
        assert_eq!(hits[0].params[0].id, "CFG_ACC_PRESENCE");

        let acc_hits = search_coding_zones(ecus, "Adapted cruise control");
        assert_eq!(acc_hits.len(), 3);
        let names: Vec<&str> = acc_hits.iter().map(|h| h.ecu.name.as_str()).collect();
        assert!(names.contains(&"ARTIV_UDS"));
        assert!(names.contains(&"CVM3"));
        assert!(names.contains(&"E_VCU_CTE1"));
        assert_eq!(
            search_coding_zones(ecus, "Adapted cruise control (ACC)").len(),
            2
        );

        let front_hits = search_coding_zones(ecus, "CFG_ETX_FRONT_004");
        assert_eq!(front_hits.len(), 1);
        assert_eq!(front_hits[0].ecu.name, "CPK_UDS_G5");
        assert_eq!(front_hits[0].zone.zone_id, "2101");

        let none = search_coding_zones(ecus, "no-such-coding-param-xyz");
        assert!(none.is_empty());
        let json_hits = search_coding_zones_json(ecus, "CFG_ACC_PRESENCE");
        assert_eq!(json_hits.len(), 1);
        let rendered = json::stringify(&json_hits[0]);
        assert!(rendered.contains("\"ecu\":\"E_VCU_CTE1\""));
        assert!(rendered.contains("\"id\":\"CFG_ACC_PRESENCE\""));
    }

    #[test]
    fn pypsadiag_turkish_qt_translation_dictionary() {
        let Some(tr) = translations() else { return; };
        assert_eq!(tr.language, "tr_TR");
        assert_eq!(tr.source_language, "en_EN");
        assert_eq!(tr.entries.len(), 9889);
        assert!(tr.entries.iter().all(|e| !e.source.is_empty()));
        assert!(tr.entries.iter().all(|e| !e.translation.is_empty()));
        assert_eq!(tr.identical_count(), 1198);

        assert_eq!(tr.lookup("Zone"), Some("Alan"));
        assert_eq!(tr.lookup("Zone Description"), Some("Bölge Açıklaması"));
        assert_eq!(tr.lookup("Read ECU Faults"), Some("ECU Hatalarını Oku"));
        assert_eq!(tr.lookup("Telecoding"), Some("Telekodlama"));
        assert_eq!(tr.lookup("Supplier fault code"), Some("Tedarikçi arıza kodu"));
        // Meaningful trailing spaces are preserved verbatim from the XML.
        assert_eq!(
            tr.lookup("Include Zone file not found: "),
            Some("Include Bölge Dosyası Bulunamadı: ")
        );
        assert!(tr.lookup("Include Zone file not found:").is_none());
        assert!(tr.lookup("no-such-source-message").is_none());

        let hits = tr.search("Bölge", 10);
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|e| e.source == "Zone Description"));
        assert!(tr.search("arıza", 0).len() > 1000);
        assert_eq!(tr.search("Bölge", 2).len(), 2);
        let summary = tr.summary_json();
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(9889));
        assert_eq!(summary.get("identical").and_then(Json::as_u32), Some(1198));
        assert_eq!(
            summary.get("translated").and_then(Json::as_u32),
            Some(8691)
        );
    }

    #[test]
    fn pypsadiag_ecmp_real_data_and_provenance() {
        let Some(ds) = ecmp() else { return; };
        assert_eq!(ds.schema, 2);
        assert_eq!(ds.version, 4);
        assert_eq!(ds.license, "CC-BY-4.0");
        assert!(ds.attribution.contains("Esa Pelttari"));
        assert!(ds.attribution.contains("CC BY 4.0"));
        assert_eq!(ds.platform_name, "Stellantis e-CMP");
        assert!(ds.cars.contains("Opel Mokka-e"));
        assert!(ds.cars.contains("Corsa-e"));
        assert!(ds.cars.contains("Peugeot e-208"));
        assert_eq!(ds.elm_protocol, "6");
        assert_eq!(ds.ecus.len(), 11);
        assert_eq!(ds.total_dids(), 176);
        assert_eq!(ds.live.len(), 41);
        assert_eq!(ds.blocks, 6);

        let bms = ds.ecu("bms").unwrap();
        assert_eq!(bms.name_en, "Battery management (BMS)");
        assert_eq!(bms.request_id, 0x6B4);
        assert_eq!(bms.response_id, 0x694);
        assert_eq!(bms.dids.len(), 90);
        let soc = ds.find_pid("bms", 0xD410).unwrap();
        assert_eq!(soc.did_raw, "0xD410");
        assert_eq!(soc.name_en, "State of charge, calibrated");
        assert_eq!(soc.name_fi, "Varaustila, kalibroitu");
        assert_eq!(soc.unit.as_deref(), Some("%"));
        assert_eq!(soc.bytes, Some(2));
        assert_eq!(soc.expression.as_deref(), Some("[B4:B5]/512"));
        assert_eq!(soc.confidence, "confirmed");
        assert!(soc.source.iter().any(|s| s == "wican-fw#278"));
        assert!(soc.source.iter().any(|s| s == "own-scan"));

        let vcu = ds.ecu("vcu").unwrap();
        assert_eq!(vcu.name_en, "Vehicle control unit (VCU)");
        assert_eq!(vcu.request_id, 0x6A2);
        assert_eq!(vcu.response_id, 0x682);
        assert_eq!(vcu.dids.len(), 54);
        let speed = ds.find_pid("vcu", 0xD402).unwrap();
        assert_eq!(speed.name_en, "Speed");
        assert_eq!(speed.bytes, Some(2));
        assert_eq!(speed.expression.as_deref(), Some("[B4:B5]/128"));

        assert_eq!(ds.ecus.iter().filter(|e| !e.dids.is_empty()).count(), 6);
        let live_soc = ds.live("soc").unwrap();
        assert_eq!(live_soc.ecu, "bms");
        assert_eq!(live_soc.did, 0xD410);
        assert_eq!(live_soc.poll, "fast");
        let live_speed = ds.live("speed").unwrap();
        assert_eq!(live_speed.ecu, "vcu");
        assert_eq!(live_speed.did, 0xD402);

        let summary = ds.summary_json();
        assert_eq!(summary.get("ecus").and_then(Json::as_u32), Some(11));
        assert_eq!(summary.get("dids").and_then(Json::as_u32), Some(176));
        assert_eq!(summary.get("live").and_then(Json::as_u32), Some(41));
        assert_eq!(summary.get("license").and_then(Json::as_str), Some("CC-BY-4.0"));
        let rendered = json::stringify(&summary);
        assert!(rendered.contains("Esa Pelttari"));
    }

    #[test]
    fn pypsadiag_alfa_real_csv_csp_and_dashboards() {
        let Some(ds) = alfa() else { return; };
        assert_eq!(ds.csv.len(), 177);
        assert_eq!(ds.csp.len(), 177);
        assert_eq!(ds.dashboards.len(), 12);
        assert_eq!(ds.csv_header_count("DA10F1"), 129);
        assert_eq!(ds.csv_header_count("DABAF1"), 15);
        assert_eq!(ds.csv_header_count("DB33F1"), 11);
        assert_eq!(ds.csv_header_count("DAC7F1"), 8);
        assert_eq!(ds.csv_header_count("DA40F1"), 7);
        assert_eq!(ds.csv_header_count("DA18F1"), 5);
        assert_eq!(ds.csv_header_count("DA2AF1"), 1);
        assert_eq!(ds.csv_header_count("DA60F1"), 1);
        assert_eq!(
            ds.csv.iter().filter(|p| p.command.starts_with("22")).count(),
            166
        );
        assert_eq!(
            ds.csv.iter().filter(|p| p.command.starts_with("01")).count(),
            11
        );
        assert_eq!(
            ds.csv
                .iter()
                .filter(|p| p.short_description.is_empty())
                .count(),
            1
        );

        let first = &ds.csv[0];
        assert_eq!(first.long_description, "DPF clogging (DA10F1)");
        assert_eq!(first.short_description, "DPF");
        assert_eq!(first.header, "DA10F1");
        assert_eq!(first.command, "2218E4");
        assert_eq!(first.formula, "((A*256)+B)*1000/65535");
        assert_eq!(first.unit, "%");
        assert_eq!(first.max_value, 100.0);
        assert_eq!(first.min_value, 0.0);

        let rpm = ds
            .csv
            .iter()
            .find(|p| p.command == "010C")
            .expect("OBD RPM PID 010C");
        assert_eq!(rpm.header, "DB33F1");
        assert_eq!(rpm.long_description, "Engine RPM (DB33F1)");
        assert_eq!(rpm.short_description, "");
        assert_eq!(rpm.formula, "(((256*A)+B)/4)");
        assert_eq!(rpm.unit, "rpm");
        assert_eq!(rpm.max_value, 6000.0);
        assert_eq!(rpm.min_value, 0.0);
        let last = ds.csv.last().unwrap();
        assert_eq!(last.header, "DA10F1");
        assert_eq!(last.command, "22380E");

        let csv_cmds: Vec<&str> = ds.csv.iter().map(|p| p.command.as_str()).collect();
        let csp_cmds: Vec<&str> = ds.csp.iter().map(|p| p.command.as_str()).collect();
        assert_eq!(csv_cmds, csp_cmds);
        let csv_headers: Vec<&str> = ds.csv.iter().map(|p| p.header.as_str()).collect();
        let csp_headers: Vec<&str> = ds.csp.iter().map(|p| p.header.as_str()).collect();
        assert_eq!(csv_headers, csp_headers);

        let csp_first = &ds.csp[0];
        assert_eq!(csp_first.id, Some(1070));
        assert_eq!(csp_first.command, "2218E4");
        assert_eq!(csp_first.header, "DA10F1");
        assert_eq!(csp_first.formula, "((A*256)+B)*1000/65535");
        assert_eq!(csp_first.name, "DPF clogging (DA10F1)");
        assert_eq!(csp_first.short_name, "DPF");
        assert_eq!(csp_first.unit_code, Some(14));
        assert_eq!(csp_first.max, 100.0);
        assert_eq!(csp_first.min, 0.0);
        assert_eq!(csp_first.mul, 1.0);
        assert_eq!(csp_first.div, 1.0);
        assert_eq!(csp_first.ofs, 0.0);
        assert!(!csp_first.signed);
        assert_eq!(csp_first.data_length, Some(1));
        assert_eq!(csp_first.skip_cycles, Some(49));

        let dashboard_items: usize = ds.dashboards.iter().map(|d| d.item_count).sum();
        let dashboard_refs: usize = ds.dashboards.iter().map(|d| d.pid_ids.len()).sum();
        assert_eq!(dashboard_items, 95);
        assert_eq!(dashboard_refs, 97);
        assert_eq!(ds.dashboards[0].title, "Primario");
        assert_eq!(ds.dashboards[0].dashboard_type, Some(19));
        assert_eq!(ds.dashboards[0].item_count, 10);
        assert!(ds.dashboards[11].title.starts_with("Oil pump"));

        let summary = ds.summary_json();
        assert_eq!(summary.get("csv_pids").and_then(Json::as_u32), Some(177));
        assert_eq!(summary.get("csp_pids").and_then(Json::as_u32), Some(177));
        assert_eq!(summary.get("dashboards").and_then(Json::as_u32), Some(12));
        assert_eq!(
            summary.get("dashboard_items").and_then(Json::as_u32),
            Some(95)
        );
    }

    #[test]
    fn pypsadiag_malformed_inputs_return_errors() {
        // DTC JSON: root type, missing name, truncated JSON, minimal valid.
        assert!(parse_pypsadiag_dtc_json("[]").is_err());
        assert!(parse_pypsadiag_dtc_json(r#"{"B1000":{}}"#).is_err());
        assert!(parse_pypsadiag_dtc_json(r#"{"B1000":{"name":42}}"#).is_err());
        assert!(parse_pypsadiag_dtc_json(r#"{"_comment":{"name":"c"},"B1000":{"name":"ok"}"#).is_err());
        let minimal_dtc = parse_pypsadiag_dtc_json(
            r#"{"_comment":{"name":"meta"},"B1000":{"name":"ok"}}"#,
        )
        .unwrap();
        assert_eq!(minimal_dtc.comment.as_deref(), Some("meta"));
        assert_eq!(minimal_dtc.entries.len(), 1);
        assert_eq!(minimal_dtc.entries[0].code, "B1000");

        // ECU JSON: root type, missing required fields, valid minimal file.
        assert!(parse_pypsadiag_ecu_json("[]").is_err());
        assert!(parse_pypsadiag_ecu_json(r#"{"name":"X"}"#).is_err());
        assert!(
            parse_pypsadiag_ecu_json(
                r#"{"name":"X","tx_id":"ZZ","rx_id":"682","protocol":"uds","key_type":"single","keys":"","zones":{}}"#
            )
            .is_err()
        );
        let minimal_ecu = parse_pypsadiag_ecu_json(
            r#"{"name":"X","tx_id":"7E0","rx_id":"7E8","protocol":"uds","key_type":"single","keys":"","zones":{"2100":{"name":"z","tab":"tele","type":"raw","form_type":"multi","params":[]}}}"#,
        )
        .unwrap();
        assert_eq!(minimal_ecu.tx_id, 0x7E0);
        assert_eq!(minimal_ecu.rx_id, 0x7E8);
        assert_eq!(minimal_ecu.zones.len(), 1);

        // Qt .ts: truncated XML, wrong root, missing <source>; minimal valid.
        assert!(parse_qt_ts_translations("<TS><context>").is_err());
        assert!(parse_qt_ts_translations("<WRONG/>").is_err());
        assert!(parse_qt_ts_translations("<TS></TS").is_err());
        assert!(parse_qt_ts_translations(
            "<TS language=\"tr_TR\"><context><message><translation>x</translation></message></context></TS>"
        )
        .is_err());
        let minimal_tr = parse_qt_ts_translations(
            "<TS language=\"tr_TR\" sourcelanguage=\"en_EN\"><context><name/><message><source>Zone</source><translation>Alan</translation></message></context></TS>",
        )
        .unwrap();
        assert_eq!(minimal_tr.lookup("Zone"), Some("Alan"));
        assert_eq!(minimal_tr.entries.len(), 1);

        // e-CMP JSON: root/missing array/bad hex/invalid DID.
        assert!(parse_ecmp_pid_json("{}").is_err());
        assert!(parse_ecmp_pid_json("[]").is_err());
        assert!(parse_ecmp_pid_json(
            r#"{"ecus":[{"id":"x","request":"zz","response":"0x1"}]}"#
        )
        .is_err());
        assert!(parse_ecmp_pid_json(
            r#"{"ecus":[{"id":"x","request":"0x1","response":"0x2","dids":[{"did":"0x12345"}]}]}"#
        )
        .is_err());
        let minimal_ecmp = parse_ecmp_pid_json(
            r#"{"ecus":[{"id":"ecu","request":"0x600","response":"0x680","dids":[]}],"live":{}}"#,
        )
        .unwrap();
        assert_eq!(minimal_ecmp.ecus.len(), 1);
        assert_eq!(minimal_ecmp.ecus[0].request_id, 0x600);

        // Alfa CSV/JSON: bad headers, unterminated quote, bad number/column.
        assert!(parse_alfa_pid_csv("").is_err());
        assert!(parse_alfa_pid_csv("a;b;c\n1;2;3\n").is_err());
        assert!(parse_alfa_pid_csv(
            "Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\n\"unterminated;x;DA10F1;2218E4;A;%;1;0\n"
        )
        .is_err());
        let bad_rows = [
            "Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\nx;y;DA10F1;2218E4;A;%;1\n",
            "Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\nx;y;ZZZ;2218E4;A;%;1;0\n",
            "Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\nx;y;DA10F1;2218E4;A;%;notnum;0\n",
            "Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\nx;y;DA10F1;2218E4;A;%;1;0;extra\n",
        ];
        assert!(parse_alfa_pid_csv(bad_rows[0]).is_err());
        assert!(parse_alfa_pid_csv(bad_rows[1]).is_err());
        assert!(parse_alfa_pid_csv(bad_rows[2]).is_err());
        assert!(parse_alfa_pid_csv(bad_rows[3]).is_err());
        let good_csv = parse_alfa_pid_csv(
            "\u{feff}Long description;Short description;Header;Command ID (PID);Formula;Measure unit;Max value;Min value\r\n\"Quoted; desc\";\"Short \"\"x\"\"\";DA10F1;2218E4;A;%;100;0\r\n",
        )
        .unwrap();
        assert_eq!(good_csv.len(), 1);
        assert_eq!(good_csv[0].long_description, "Quoted; desc");
        assert_eq!(good_csv[0].short_description, "Short \"x\"");

        assert!(parse_alfa_pid_csp_json("{}").is_err());
        assert!(parse_alfa_pid_csp_json("[{}]").is_err());
        assert!(parse_alfa_pid_csp_json(
            r#"[{"CMD":"ZZ","HDR":"DA10F1","FR":"A","MAX":1,"MIN":0}]"#
        )
        .is_err());
        assert!(parse_alfa_dashboards_json("{}").is_err());
        assert!(parse_alfa_dashboards_json("[1]").is_err());
        let minimal_csp = parse_alfa_pid_csp_json(
            "\u{feff}[{\"CMD\":\"2218E4\",\"HDR\":\"DA10F1\",\"FR\":\"A\",\"NM\":\"n\",\"MAX\":1,\"MIN\":0}]",
        )
        .unwrap();
        assert_eq!(minimal_csp.len(), 1);
        assert_eq!(minimal_csp[0].command, "2218E4");

        // Missing paths return Io/Protocol errors.
        let missing = Path::new("/tmp/opencode/definitely-missing-pypsadiag-dir");
        assert!(matches!(
            parse_pypsadiag_dtc_dir(missing),
            Err(Error::Io(_))
        ));
        assert!(matches!(
            load_qt_ts_translations(missing),
            Err(Error::Io(_))
        ));
        assert!(matches!(
            load_pypsadiag_ecus_dir(missing),
            Err(Error::Io(_))
        ));
        assert!(matches!(
            load_alfa_pids_dir(missing),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn pypsadiag_simulator_smoke_with_grounded_tx_rx_and_dids() {
        let Some(ecus) = ecus() else { return; };
        let Some(ds) = ecmp() else { return; };
        let parsed_vcu = ecus
            .iter()
            .find(|e| e.source == "VCU/E_VCU.json")
            .expect("parsed E_VCU");
        let ecmp_vcu = ds.ecu("vcu").expect("e-CMP VCU");
        // Cross-source TX/RX agreement: PyPSADiag E_VCU_CTE1 and e-CMP vcu.
        assert_eq!(parsed_vcu.tx_id, ecmp_vcu.request_id);
        assert_eq!(parsed_vcu.rx_id, ecmp_vcu.response_id);
        let speed_pid = ds.find_pid("vcu", 0xD402).expect("vcu speed PID");

        // 1) ddt4all_ecu::simulate_read_did with real TX/RX and real PID DID.
        let record = simulate_read_did(parsed_vcu.tx_id, parsed_vcu.rx_id, speed_pid.did)
            .expect("simulate_read_did e-CMP speed");
        assert_eq!(record, vec![0x01]);

        // 2) ImportedTransport + EcuDatabase built with those same grounded
        // TX/RX/DID values and the PID's byte count / /128 expression scale.
        let did = speed_pid.did;
        let expected_bytes = speed_pid.bytes.unwrap_or(2);
        assert_eq!(expected_bytes, 2);
        let fixture = format!(
            r#"{{"endian":"Big","ecuname":"ECMP_VCU","obd":{{"protocol":"uds","send_id":"{:X}","recv_id":"{:X}"}},"requests":[{{"name":"ReadSpeed","sentbytes":"22 {:02X} {:02X}","receivebyte_dataitems":{{"Speed":{{"firstbyte":4}}}}}}],"data":{{"Speed":{{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":128,"unit":"km/h"}}}}}}"#,
            parsed_vcu.tx_id,
            parsed_vcu.rx_id,
            (did >> 8) & 0xFF,
            did & 0xFF
        );
        let db = EcuDatabase::parse_json(&fixture).expect("fixture db");
        let request = db.request_by_name("ReadSpeed").unwrap().clone();
        assert_eq!(request.read_did(), Some(did));
        let mut transport = ImportedTransport::new(db.clone());
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        client.set_response_id(parsed_vcu.tx_id, parsed_vcu.rx_id);
        let raw_record = client
            .read_did(parsed_vcu.tx_id, did)
            .expect("ImportedTransport read speed DID");
        assert_eq!(raw_record, vec![0x01, 0x00]);
        let mut response = vec![0x62, (did >> 8) as u8, did as u8];
        response.extend_from_slice(&raw_record);
        let decoded = db.decode_received(&request, &response);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].raw_value, Some(256));
        assert_eq!(decoded[0].text, "2 km/h");
    }

    #[test]
    fn pypsadiag_metadata_parses_lookups_overlap_and_rejects_malformed() {
        let failure_json = r#"{
            "_comment": "hand fixture",
            "0b": {"name": " Low signal "},
            "00": {"name": "No Sub Type Information"},
            "11": {"name": "Circuit Short To Ground"}
        }"#;
        let failure_types = parse_pypsadiag_failure_types_json(failure_json).unwrap();
        assert_eq!(failure_types.len(), 3);
        assert_eq!(failure_types[0].code, "00");
        assert_eq!(failure_types[0].byte, 0x00);
        assert_eq!(failure_types[1].code, "0B");
        assert_eq!(failure_types[1].name, "Low signal");
        assert_eq!(failure_types[2].code, "11");
        assert!(json::stringify(&failure_types[0].to_json()).contains("\"vehicle_verified\":false"));

        let families = parse_pypsadiag_ecu_families_json(
            r#"{"_comment":"fam source","1d":"AAS","00":"ZERO"}"#,
        )
        .unwrap();
        assert_eq!(families.len(), 2);
        assert_eq!(families[0].code, "00");
        assert_eq!(families[1].code, "1D");
        assert_eq!(families[1].name, "AAS");
        assert!(families.iter().all(|e| e.aliases.is_empty()));
        let suppliers =
            parse_pypsadiag_ecu_suppliers_json(r#"{"_comment":"sup source","03":"Bosch"}"#)
                .unwrap();
        assert_eq!(suppliers.len(), 1);
        assert_eq!(suppliers[0].name, "Bosch");

        let meta = PypsadiagMetadata {
            failure_types,
            ecu_families: families,
            ecu_suppliers: suppliers,
            failure_types_comment: Some("hand fixture".into()),
            ecu_families_comment: Some("fam source".into()),
            ecu_suppliers_comment: Some("sup source".into()),
        };
        assert_eq!(meta.lookup_failure_type(0x00).unwrap().name, "No Sub Type Information");
        assert_eq!(meta.lookup_failure_type(0x0B).unwrap().name, "Low signal");
        assert!(meta.lookup_failure_type(0x10).is_none());
        assert_eq!(
            meta.lookup_failure_type_code("0x11").unwrap().name,
            "Circuit Short To Ground"
        );
        assert_eq!(meta.lookup_ecu_family("1d"), Some("AAS"));
        assert_eq!(meta.lookup_ecu_family("0x00"), Some("ZERO"));
        assert_eq!(meta.lookup_ecu_family("ZZ"), None);
        assert_eq!(meta.lookup_ecu_supplier("03"), Some("Bosch"));
        assert_eq!(meta.lookup_ecu_supplier("04"), None);
        assert_eq!(meta.search_failure_types("circuit ground", 10).len(), 1);
        assert_eq!(meta.search_failure_types("", 10).len(), 0);
        assert_eq!(meta.search_failure_types("low", 0).len(), 0);
        assert_eq!(meta.search_ecu_families("aas", 10).len(), 1);
        assert_eq!(meta.search_ecu_suppliers("bosch", 10).len(), 1);

        let overlap = meta.dtc_failure_overlap();
        assert_eq!(
            overlap.dtc_known,
            vec![
                0x00, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x1F, 0x2F
            ]
        );
        assert_eq!(overlap.covered, vec![0x00, 0x11]);
        assert_eq!(overlap.missing.len(), 8);
        assert_eq!(overlap.metadata_only, vec![0x0B]);
        assert!(json::stringify(&overlap.to_json()).contains("\"missing_count\":8"));

        assert_eq!(
            failure_type_display_name(Some(&meta), 0x11),
            "Circuit Short To Ground"
        );
        assert_eq!(
            failure_type_display_name(Some(&meta), 0x9A),
            crate::dtc::failure_type_name(0x9A)
        );
        assert_eq!(
            failure_type_display_name(None, 0x11),
            "Circuit short to ground"
        );

        let summary = meta.summary_json();
        assert_eq!(summary.get("failure_types").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("ecu_families").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("ecu_suppliers").and_then(Json::as_u32), Some(1));
        assert_eq!(
            summary.get("ecu_families_comment").and_then(Json::as_str),
            Some("fam source")
        );
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        let overlap_json = summary.get("dtc_failure_type_overlap").unwrap();
        assert_eq!(
            overlap_json.get("covered_count").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(
            overlap_json.get("metadata_only_count").and_then(Json::as_u32),
            Some(1)
        );

        assert!(parse_pypsadiag_failure_types_json("[]").is_err());
        assert!(parse_pypsadiag_failure_types_json("not json").is_err());
        assert!(parse_pypsadiag_failure_types_json(r#"{"XYZ":{"name":"x"}}"#).is_err());
        assert!(parse_pypsadiag_failure_types_json(r#"{"01":"x"}"#).is_err());
        assert!(parse_pypsadiag_failure_types_json(r#"{"01":{}}"#).is_err());
        assert!(parse_pypsadiag_failure_types_json(r#"{"01":{"name":"  "}}"#).is_err());
        assert!(parse_pypsadiag_failure_types_json(
            r#"{"01":{"name":"a"},"01":{"name":"b"}}"#
        )
        .is_err());
        assert!(parse_pypsadiag_failure_types_json(
            r#"{"0a":{"name":"a"},"0A":{"name":"b"}}"#
        )
        .is_err());
        assert!(parse_pypsadiag_ecu_families_json("[]").is_err());
        assert!(parse_pypsadiag_ecu_families_json(r#"{"1D":5}"#).is_err());
        assert!(parse_pypsadiag_ecu_families_json(r#"{"ZZ":"x"}"#).is_err());
        assert!(parse_pypsadiag_ecu_families_json(r#"{"1D":"  "}"#).is_err());
        let dup_family =
            parse_pypsadiag_ecu_families_json(r#"{"1d":"A","1D":"B","1d":"C"}"#).unwrap();
        assert_eq!(dup_family.len(), 1);
        assert_eq!(dup_family[0].code, "1D");
        assert_eq!(dup_family[0].name, "C", "last repeated key wins like json.load");
        assert_eq!(dup_family[0].aliases, vec!["A", "B"]);
        let dup_supplier =
            parse_pypsadiag_ecu_suppliers_json(r#"{"03":"Bosch","03":"Bosch2"}"#).unwrap();
        assert_eq!(dup_supplier.len(), 1);
        assert_eq!(dup_supplier[0].name, "Bosch2");
        assert_eq!(dup_supplier[0].aliases, vec!["Bosch"]);

        // Loader on a temp fixture tree (`dir/pypsadiag/data/*.json`).
        let root = std::env::temp_dir().join(format!(
            "openlaunch-pypsadiag-meta-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let data = root.join("pypsadiag").join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("DTCFailureType.json"), failure_json).unwrap();
        std::fs::write(
            data.join("ECU_FAMILIES.json"),
            r#"{"_comment":"fam source","1d":"AAS"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("ECU_SUPPLIERS.json"),
            r#"{"_comment":"sup source","03":"Bosch"}"#,
        )
        .unwrap();
        let loaded = load_pypsadiag_metadata(root.join("pypsadiag")).unwrap();
        assert_eq!(loaded.failure_types.len(), 3);
        assert_eq!(loaded.ecu_families.len(), 1);
        assert_eq!(loaded.ecu_suppliers.len(), 1);
        assert_eq!(loaded.ecu_families_comment.as_deref(), Some("fam source"));
        let _ = std::fs::remove_dir_all(&root);
        assert!(matches!(
            load_pypsadiag_metadata("/no-such-pypsadiag-metadata-dir"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn pypsadiag_metadata_real_data_counts_lookup_and_overlap() {
        let Some(stellantis) = stellantis_root() else { return; };
        let root = stellantis.join("pypsadiag");
        let meta = load_pypsadiag_metadata(&root).expect("load real PyPSADiag metadata");
        assert_eq!(meta.failure_types.len(), 102);
        assert_eq!(meta.ecu_families.len(), 55);
        assert_eq!(meta.ecu_suppliers.len(), 195);
        let family_alias_count: usize = meta.ecu_families.iter().map(|e| e.aliases.len()).sum();
        assert_eq!(family_alias_count, 8, "8 repeated ECU_FAMILIES JSON keys preserved");
        assert!(meta.ecu_suppliers.iter().all(|e| e.aliases.is_empty()));
        assert_eq!(
            meta.ecu_families_comment.as_deref(),
            Some("ECU_FAMILIES.md grabbed from ludwig-v github")
        );
        assert_eq!(
            meta.ecu_suppliers_comment.as_deref(),
            Some("ECU_SUPPLIERS.md grabbed from ludwig-v github")
        );
        assert_eq!(meta.failure_types_comment, None);
        assert!(meta
            .failure_types
            .windows(2)
            .all(|pair| pair[0].code < pair[1].code));
        assert!(meta.ecu_families.iter().all(|e| e.code != "_COMMENT"));
        assert!(meta.ecu_suppliers.iter().all(|e| e.code != "_COMMENT"));

        let ft0 = meta.lookup_failure_type(0x00).unwrap();
        assert_eq!(ft0.code, "00");
        assert_eq!(ft0.name, "No Sub Type Information");
        let ft11 = meta.lookup_failure_type_code("11").unwrap();
        assert_eq!(ft11.name, "Circuit Short To Ground");
        let ft9a = meta.lookup_failure_type_code("0x9A").unwrap();
        assert_eq!(ft9a.byte, 0x9A);
        assert_eq!(ft9a.name, "Component or System Operating Conditions");
        assert!(meta.lookup_failure_type(0x10).is_none());
        assert_eq!(meta.ecu_families.first().unwrap().code, "01");
        assert_eq!(meta.lookup_ecu_family("1D"), Some("AAS"));
        assert_eq!(meta.lookup_ecu_family("0x1d"), Some("AAS"));
        assert_eq!(meta.lookup_ecu_family("0F"), Some("AVP"));
        assert_eq!(meta.lookup_ecu_family_all("0F"), vec!["AVP", "AVE"]);
        assert_eq!(
            meta.lookup_ecu_family_all("01"),
            vec!["SDCM", "BML"],
            "repeated key order follows source: last wins, earlier is alias"
        );
        assert!(meta.lookup_ecu_family_all("ZZ").is_empty());
        assert_eq!(meta.lookup_ecu_supplier("03"), Some("Bosch"));
        assert_eq!(meta.lookup_ecu_supplier("00"), Some("Aneo"));
        assert_eq!(meta.lookup_ecu_supplier("FF"), None);
        assert!(!meta.search_failure_types("circuit short ground", 10).is_empty());
        assert_eq!(meta.search_failure_types("failure", 3).len(), 3);
        assert_eq!(meta.search_ecu_families("aas", 10)[0].code, "1D");
        assert!(meta
            .search_ecu_families("ave", 10)
            .iter()
            .any(|e| e.code == "0F" && e.name == "AVP"));
        assert_eq!(meta.search_ecu_suppliers("bosch", 10)[0].code, "03");
        assert_eq!(meta.search_ecu_suppliers("", 10).len(), 0);

        let overlap = meta.dtc_failure_overlap();
        assert_eq!(
            overlap.dtc_known,
            vec![
                0x00, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x1F, 0x2F
            ]
        );
        assert_eq!(overlap.covered, overlap.dtc_known);
        assert!(overlap.missing.is_empty());
        assert_eq!(overlap.metadata_only.len(), 92);
        assert!(overlap
            .metadata_only
            .iter()
            .all(|&b| crate::dtc::failure_type_name(b) == "Failure type"));
        // Existing helper wording/behaviour is unchanged; metadata supplements it.
        assert_eq!(crate::dtc::failure_type_name(0x13), "Circuit open");
        assert_eq!(
            failure_type_display_name(Some(&meta), 0x13),
            "Circuit Open"
        );
        assert_eq!(
            failure_type_display_name(Some(&meta), 0x9A),
            "Component or System Operating Conditions"
        );
        assert_eq!(
            failure_type_display_name(Some(&meta), 0x10),
            "Failure type"
        );

        let summary = meta.summary_json();
        assert_eq!(summary.get("failure_types").and_then(Json::as_u32), Some(102));
        assert_eq!(summary.get("ecu_families").and_then(Json::as_u32), Some(55));
        assert_eq!(summary.get("ecu_suppliers").and_then(Json::as_u32), Some(195));
        assert_eq!(summary.get("ecu_family_aliases").and_then(Json::as_u32), Some(8));
        assert_eq!(summary.get("ecu_supplier_aliases").and_then(Json::as_u32), Some(0));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        let overlap_json = summary.get("dtc_failure_type_overlap").unwrap();
        assert_eq!(
            overlap_json.get("dtc_known_count").and_then(Json::as_u32),
            Some(10)
        );
        assert_eq!(
            overlap_json.get("covered_count").and_then(Json::as_u32),
            Some(10)
        );
        assert_eq!(
            overlap_json.get("missing_count").and_then(Json::as_u32),
            Some(0)
        );
        assert_eq!(
            overlap_json.get("metadata_only_count").and_then(Json::as_u32),
            Some(92)
        );
        eprintln!(
            "pypsadiag metadata smoke: failure_types={} families={} suppliers={} overlap_covered={} metadata_only={}",
            meta.failure_types.len(),
            meta.ecu_families.len(),
            meta.ecu_suppliers.len(),
            overlap.covered.len(),
            overlap.metadata_only.len()
        );
    }
}
