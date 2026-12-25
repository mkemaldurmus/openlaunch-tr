//! PSA-RE ECU metadata loader (generated JSON, read-only).
//!
//! `tools/import_psa_re.py` converts the local Apache-2.0 `prototux/PSA-RE`
//! corpus (`data/stellantis/psa-re/diag/**/ecu.yml`) into compact per-platform
//! JSON files under gitignored `data/stellantis/psa-re-parsed/ecu/*.json`.
//! This module is a std-only loader for that generated directory tree:
//!
//! * [`load_psa_re_ecus`] reads a `psa-re-parsed` root (resolving its `ecu/`
//!   child) or the `ecu/` directory itself, parses every platform JSON file
//!   with schema [`PSA_RE_ECU_SCHEMA`], and builds a [`PsaReEcuCatalog`].
//! * [`load_psa_re_ecus_if_present`] returns `Ok(None)` instead of an error
//!   when the generated directory is missing, so runtime/tests stay graceful
//!   in clean checkouts where `data/` (gitignored) is absent.
//! * The catalog summarizes counts and exposes lookups by platform, node,
//!   model, variant name and part number.
//!
//! Every record is metadata only (`vehicle_verified: false`, Apache-2.0
//! source); the loader never writes or modifies files and never sends frames.
//! The local corpus is not embedded in the crate.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Schema id emitted by `tools/import_psa_re.py` for `ecu/*.json`.
pub const PSA_RE_ECU_SCHEMA: &str = "openlaunch.psa_re_ecu_import.v1";
/// Upstream license of the PSA-RE source corpus.
pub const PSA_RE_LICENSE: &str = "Apache-2.0";

/// Localized `language -> text` map (languages sorted by key).
pub type LocalizedNames = BTreeMap<String, String>;

/// One ECU variant (`variants.<name>` in `ecu.yml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaVariant {
    pub name: String,
    pub parts: Vec<String>,
    pub cars: Vec<String>,
    pub comment: LocalizedNames,
}

/// One diagnostic addressing entry from `addressing` (usually `can-tp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaAddressing {
    pub transport: Option<String>,
    pub bus: Option<String>,
    pub protocol: Option<String>,
    pub request_id: Option<String>,
    pub response_id: Option<String>,
    pub comment: LocalizedNames,
}

/// One id -> localized name entry (`sessions` / `resets`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaNamedEntry {
    pub id: String,
    pub name: LocalizedNames,
}

/// One `security_access` entry (level plus optional algorithm/key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaSecurityAccess {
    pub level: String,
    pub algorithm: Option<String>,
    pub key: Option<String>,
    pub comment: LocalizedNames,
}

/// `identification` block of an ECU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaIdentification {
    pub request: Option<String>,
    pub part_number: Option<String>,
    pub comment: LocalizedNames,
}

/// `tester_present` block of an ECU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaTesterPresent {
    pub request: Option<String>,
    pub period_ms: Option<u32>,
}

/// One ECU record from a generated `ecu/<platform>.json` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaEcu {
    pub platform: String,
    /// Directory path relative to `diag/` (e.g. `AEE2001.full/CMM/DCN2`).
    pub path: String,
    /// Source `ecu.yml` path relative to `diag/`.
    pub source_file: String,
    pub node: String,
    pub model: String,
    pub display_name: LocalizedNames,
    pub protocols: Vec<String>,
    pub cars: Vec<String>,
    pub addressing: Vec<PsaAddressing>,
    pub services: Vec<String>,
    pub variants: Vec<PsaVariant>,
    pub identification: Option<PsaIdentification>,
    pub sessions: Vec<PsaNamedEntry>,
    pub security_access: Vec<PsaSecurityAccess>,
    pub tester_present: Option<PsaTesterPresent>,
    pub resets: Vec<PsaNamedEntry>,
    pub comment: LocalizedNames,
    pub license: String,
    pub vehicle_verified: bool,
}

impl PsaEcu {
    /// English display name when present, else the first localized value.
    pub fn display_name_en(&self) -> Option<&str> {
        self.display_name
            .get("en")
            .or_else(|| self.display_name.values().next())
            .map(String::as_str)
    }

    /// Lookup one variant by name (case-insensitive).
    pub fn variant(&self, name: &str) -> Option<&PsaVariant> {
        let wanted = name.trim();
        if wanted.is_empty() {
            return None;
        }
        self.variants
            .iter()
            .find(|variant| variant.name.eq_ignore_ascii_case(wanted))
    }

    /// True when any protocol matches case-insensitively (e.g. `KWP-PSA2000`).
    pub fn has_protocol(&self, protocol: &str) -> bool {
        self.protocols
            .iter()
            .any(|p| p.eq_ignore_ascii_case(protocol.trim()))
    }

    /// All parts listed by this ECU's variants (deduplicated, sorted).
    pub fn all_parts(&self) -> BTreeSet<&str> {
        self.variants
            .iter()
            .flat_map(|variant| variant.parts.iter().map(String::as_str))
            .collect()
    }

    /// Small deterministic JSON summary for this ECU.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("platform".into(), Json::String(self.platform.clone())),
            ("node".into(), Json::String(self.node.clone())),
            ("model".into(), Json::String(self.model.clone())),
            (
                "display_name".into(),
                self.display_name_en()
                    .map_or(Json::Null, |s| Json::String(s.to_string())),
            ),
            (
                "protocols".into(),
                Json::Array(self.protocols.iter().cloned().map(Json::String).collect()),
            ),
            ("cars".into(), Json::Array(self.cars.iter().cloned().map(Json::String).collect())),
            ("variants".into(), Json::Number(self.variants.len() as f64)),
            ("source_file".into(), Json::String(self.source_file.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
        ])
    }
}

/// A part-number match returned by [`PsaReEcuCatalog::lookup_part`].
#[derive(Clone, Copy, Debug)]
pub struct PsaPartMatch<'a> {
    pub ecu: &'a PsaEcu,
    pub variant: &'a PsaVariant,
}

/// Catalog of all loaded PSA-RE ECU metadata records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PsaReEcuCatalog {
    pub ecus: Vec<PsaEcu>,
    pub platforms: BTreeMap<String, usize>,
    pub file_count: usize,
    pub licenses: BTreeSet<String>,
}

fn wrap_context(err: Error, context: &str) -> Error {
    match err {
        Error::Protocol(msg) => Error::Protocol(format!("{context}: {msg}")),
        other => other,
    }
}

fn as_object<'a>(value: &'a Json, context: &str) -> Result<&'a [(String, Json)]> {
    value
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("{context}: expected object")))
}

fn get_field<'a>(obj: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    obj.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn reject_unknown_keys(obj: &[(String, Json)], allowed: &[&str], context: &str) -> Result<()> {
    for (key, _) in obj {
        if !allowed.contains(&key.as_str()) {
            return Err(Error::Protocol(format!(
                "{context}: unknown key '{key}'"
            )));
        }
    }
    Ok(())
}

fn require_string(obj: &[(String, Json)], key: &str, context: &str) -> Result<String> {
    let value = get_field(obj, key)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing '{key}'")))?;
    let text = value
        .as_str()
        .ok_or_else(|| Error::Protocol(format!("{context}: '{key}' must be a string")))?;
    if text.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: '{key}' must not be empty"
        )));
    }
    Ok(text.to_string())
}

fn optional_string(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<String>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => {
            if text.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "{context}: '{key}' must not be empty"
                )));
            }
            Ok(Some(text.clone()))
        }
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a string or null"
        ))),
    }
}

fn optional_bool(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<bool>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a boolean"
        ))),
    }
}

fn string_list_value(value: &Json, context: &str) -> Result<Vec<String>> {
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{context}: expected array")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let text = item.as_str().ok_or_else(|| {
            Error::Protocol(format!("{context}[{idx}]: expected string"))
        })?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}[{idx}]: empty string"
            )));
        }
        out.push(text.to_string());
    }
    Ok(out)
}

fn optional_string_list(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
    required: bool,
) -> Result<Vec<String>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => {
            if required {
                Err(Error::Protocol(format!("{context}: missing '{key}'")))
            } else {
                Ok(Vec::new())
            }
        }
        Some(value) => string_list_value(value, &format!("{context}.{key}")),
    }
}

fn localized_from_value(value: &Json, context: &str) -> Result<LocalizedNames> {
    let obj = as_object(value, context)?;
    let mut out = BTreeMap::new();
    for (lang, text) in obj {
        if lang.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}: empty language key"
            )));
        }
        let text = text
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}.{lang}: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.{lang}: empty text"
            )));
        }
        if out.insert(lang.clone(), text.to_string()).is_some() {
            return Err(Error::Protocol(format!(
                "{context}: duplicate language '{lang}'"
            )));
        }
    }
    Ok(out)
}

fn required_localized(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<LocalizedNames> {
    let value = get_field(obj, key)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing '{key}'")))?;
    let out = localized_from_value(value, &format!("{context}.{key}"))?;
    if out.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: '{key}' must not be empty"
        )));
    }
    Ok(out)
}

fn optional_localized(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<LocalizedNames> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(BTreeMap::new()),
        Some(value) => localized_from_value(value, &format!("{context}.{key}")),
    }
}

fn parse_variants(obj: &[(String, Json)], context: &str) -> Result<Vec<PsaVariant>> {
    let Some(value) = get_field(obj, "variants") else {
        return Ok(Vec::new());
    };
    if matches!(value, Json::Null) {
        return Ok(Vec::new());
    }
    let map = as_object(value, &format!("{context}.variants"))?;
    let mut variants = Vec::with_capacity(map.len());
    for (name, item) in map {
        let ctx = format!("{context}.variants.{name}");
        let item_obj = as_object(item, &ctx)?;
        reject_unknown_keys(item_obj, &["parts", "cars", "comment"], &ctx)?;
        variants.push(PsaVariant {
            name: name.clone(),
            parts: optional_string_list(item_obj, "parts", &ctx, false)?,
            cars: optional_string_list(item_obj, "cars", &ctx, false)?,
            comment: optional_localized(item_obj, "comment", &ctx)?,
        });
    }
    variants.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(variants)
}

fn parse_addressing(obj: &[(String, Json)], context: &str) -> Result<Vec<PsaAddressing>> {
    let Some(value) = get_field(obj, "addressing") else {
        return Ok(Vec::new());
    };
    if matches!(value, Json::Null) {
        return Ok(Vec::new());
    }
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{context}.addressing: expected array")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let ctx = format!("{context}.addressing[{idx}]");
        let entry = as_object(item, &ctx)?;
        reject_unknown_keys(
            entry,
            &["transport", "bus", "protocol", "request_id", "response_id", "comment"],
            &ctx,
        )?;
        let addressing = PsaAddressing {
            transport: optional_string(entry, "transport", &ctx)?,
            bus: optional_string(entry, "bus", &ctx)?,
            protocol: optional_string(entry, "protocol", &ctx)?,
            request_id: optional_string(entry, "request_id", &ctx)?,
            response_id: optional_string(entry, "response_id", &ctx)?,
            comment: optional_localized(entry, "comment", &ctx)?,
        };
        if addressing.transport.is_none()
            && addressing.bus.is_none()
            && addressing.protocol.is_none()
            && addressing.request_id.is_none()
            && addressing.response_id.is_none()
            && addressing.comment.is_empty()
        {
            return Err(Error::Protocol(format!("{ctx}: empty addressing entry")));
        }
        out.push(addressing);
    }
    Ok(out)
}

fn parse_named_localized(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<Vec<PsaNamedEntry>> {
    let Some(value) = get_field(obj, key) else {
        return Ok(Vec::new());
    };
    if matches!(value, Json::Null) {
        return Ok(Vec::new());
    }
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{context}.{key}: expected array")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let ctx = format!("{context}.{key}[{idx}]");
        let entry = as_object(item, &ctx)?;
        reject_unknown_keys(entry, &["id", "name"], &ctx)?;
        let id = require_string(entry, "id", &ctx)?;
        let name = required_localized(entry, "name", &ctx)?;
        out.push(PsaNamedEntry { id, name });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn parse_security_access(
    obj: &[(String, Json)],
    context: &str,
) -> Result<Vec<PsaSecurityAccess>> {
    let Some(value) = get_field(obj, "security_access") else {
        return Ok(Vec::new());
    };
    if matches!(value, Json::Null) {
        return Ok(Vec::new());
    }
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{context}.security_access: expected array")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let ctx = format!("{context}.security_access[{idx}]");
        let entry = as_object(item, &ctx)?;
        reject_unknown_keys(entry, &["level", "algorithm", "key", "comment"], &ctx)?;
        out.push(PsaSecurityAccess {
            level: require_string(entry, "level", &ctx)?,
            algorithm: optional_string(entry, "algorithm", &ctx)?,
            key: optional_string(entry, "key", &ctx)?,
            comment: optional_localized(entry, "comment", &ctx)?,
        });
    }
    Ok(out)
}

fn parse_identification(
    obj: &[(String, Json)],
    context: &str,
) -> Result<Option<PsaIdentification>> {
    let Some(value) = get_field(obj, "identification") else {
        return Ok(None);
    };
    if matches!(value, Json::Null) {
        return Ok(None);
    }
    let ctx = format!("{context}.identification");
    let entry = as_object(value, &ctx)?;
    reject_unknown_keys(entry, &["request", "part_number", "comment"], &ctx)?;
    Ok(Some(PsaIdentification {
        request: optional_string(entry, "request", &ctx)?,
        part_number: optional_string(entry, "part_number", &ctx)?,
        comment: optional_localized(entry, "comment", &ctx)?,
    }))
}

fn parse_tester_present(
    obj: &[(String, Json)],
    context: &str,
) -> Result<Option<PsaTesterPresent>> {
    let Some(value) = get_field(obj, "tester_present") else {
        return Ok(None);
    };
    if matches!(value, Json::Null) {
        return Ok(None);
    }
    let ctx = format!("{context}.tester_present");
    let entry = as_object(value, &ctx)?;
    reject_unknown_keys(entry, &["request", "period_ms"], &ctx)?;
    let period_ms = match get_field(entry, "period_ms") {
        None | Some(Json::Null) => None,
        Some(Json::Number(_)) => Some(
            get_field(entry, "period_ms")
                .and_then(Json::as_u32)
                .ok_or_else(|| Error::Protocol(format!("{ctx}: invalid period_ms")))?,
        ),
        Some(_) => {
            return Err(Error::Protocol(format!(
                "{ctx}: 'period_ms' must be a non-negative integer"
            )))
        }
    };
    Ok(Some(PsaTesterPresent {
        request: optional_string(entry, "request", &ctx)?,
        period_ms,
    }))
}

const ECU_KEYS: &[&str] = &[
    "platform",
    "path",
    "source_file",
    "node",
    "model",
    "display_name",
    "protocols",
    "cars",
    "addressing",
    "services",
    "variants",
    "identification",
    "sessions",
    "security_access",
    "tester_present",
    "resets",
    "comment",
    "license",
    "vehicle_verified",
];

fn parse_text_vehicle_verified(value: Option<&Json>, context: &str) -> Result<bool> {
    match value {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: 'vehicle_verified' must be a boolean"
        ))),
    }
}

fn parse_ecu_record(
    value: &Json,
    file_platform: &str,
    file_license: &str,
    file_verified: bool,
    source_name: &str,
    index: usize,
) -> Result<PsaEcu> {
    let context = format!("{source_name} ecu[{index}]");
    let entry = as_object(value, &context)?;
    reject_unknown_keys(entry, ECU_KEYS, &context)?;

    let platform = match optional_string(entry, "platform", &context)? {
        Some(platform) => platform,
        None => file_platform.to_string(),
    };
    if !platform.eq_ignore_ascii_case(file_platform) {
        return Err(Error::Protocol(format!(
            "{context}: platform '{platform}' does not match file platform '{file_platform}'"
        )));
    }
    let node = require_string(entry, "node", &context)?;
    let model = require_string(entry, "model", &context)?;
    let display_name = required_localized(entry, "display_name", &context)?;
    let protocols = optional_string_list(entry, "protocols", &context, true)?;
    if protocols.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: protocols must not be empty"
        )));
    }
    let source_file = optional_string(entry, "source_file", &context)?
        .unwrap_or_else(|| source_name.to_string());
    let path = optional_string(entry, "path", &context)?.unwrap_or_else(|| source_file.clone());
    let license = optional_string(entry, "license", &context)?
        .unwrap_or_else(|| file_license.to_string());
    let vehicle_verified = optional_bool(entry, "vehicle_verified", &context)?
        .unwrap_or(file_verified);
    Ok(PsaEcu {
        platform,
        path,
        source_file,
        node,
        model,
        display_name,
        protocols,
        cars: optional_string_list(entry, "cars", &context, false)?,
        addressing: parse_addressing(entry, &context)?,
        services: optional_string_list(entry, "services", &context, false)?,
        variants: parse_variants(entry, &context)?,
        identification: parse_identification(entry, &context)?,
        sessions: parse_named_localized(entry, "sessions", &context)?,
        security_access: parse_security_access(entry, &context)?,
        tester_present: parse_tester_present(entry, &context)?,
        resets: parse_named_localized(entry, "resets", &context)?,
        comment: optional_localized(entry, "comment", &context)?,
        license,
        vehicle_verified,
    })
}

/// Parse one generated platform JSON document (`schema`, `platform`,
/// `license`, `vehicle_verified`, `ecus`). `source_name` is used in error
/// contexts and as fallback provenance.
pub fn parse_psa_re_ecus_json(input: &str, source_name: &str) -> Result<Vec<PsaEcu>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| wrap_context(e, source_name))?;
    let obj = as_object(&root, source_name)?;
    let schema = require_string(obj, "schema", source_name)?;
    if schema != PSA_RE_ECU_SCHEMA {
        return Err(Error::Protocol(format!(
            "{source_name}: unsupported schema '{schema}' (expected {PSA_RE_ECU_SCHEMA})"
        )));
    }
    let platform = require_string(obj, "platform", source_name)?;
    let license = optional_string(obj, "license", source_name)?
        .unwrap_or_else(|| PSA_RE_LICENSE.to_string());
    let file_verified = parse_text_vehicle_verified(get_field(obj, "vehicle_verified"), source_name)?;
    let ecus_value = get_field(obj, "ecus")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'ecus' array")))?;
    let ecus_array = ecus_value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{source_name}: 'ecus' must be an array")))?;
    let mut ecus = Vec::with_capacity(ecus_array.len());
    for (idx, item) in ecus_array.iter().enumerate() {
        ecus.push(parse_ecu_record(
            item,
            &platform,
            &license,
            file_verified,
            source_name,
            idx,
        )?);
    }
    ecus.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.node.cmp(&b.node))
            .then_with(|| a.model.cmp(&b.model))
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    Ok(ecus)
}

fn resolve_ecu_dir(root: &str) -> Option<PathBuf> {
    let path = Path::new(root);
    let child = path.join("ecu");
    if child.is_dir() {
        return Some(child);
    }
    if path.is_dir() {
        let has_json = fs::read_dir(path).ok().is_some_and(|entries| {
            entries.filter_map(std::result::Result::ok).any(|entry| {
                entry.path().is_file()
                    && entry
                        .path()
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            })
        });
        if has_json {
            return Some(path.to_path_buf());
        }
    }
    None
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn load_psa_re_ecus_from_dir(dir: &Path) -> Result<PsaReEcuCatalog> {
    let entries = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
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
            "PSA-RE ecu directory has no platform JSON files: {}",
            dir.display()
        )));
    }
    let mut catalog = PsaReEcuCatalog {
        file_count: paths.len(),
        ..Default::default()
    };
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let ecus = parse_psa_re_ecus_json(&text, &name)
            .map_err(|e| wrap_context(e, &path.to_string_lossy()))?;
        for ecu in &ecus {
            *catalog.platforms.entry(ecu.platform.clone()).or_insert(0) += 1;
            catalog.licenses.insert(ecu.license.clone());
        }
        catalog.ecus.extend(ecus);
    }
    catalog.ecus.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.node.cmp(&b.node))
            .then_with(|| a.model.cmp(&b.model))
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    Ok(catalog)
}

/// Load generated PSA-RE ECU JSON from `root` (either a `psa-re-parsed`
/// directory containing `ecu/`, or the `ecu/` directory itself).
pub fn load_psa_re_ecus(root: &str) -> Result<PsaReEcuCatalog> {
    let dir = resolve_ecu_dir(root).ok_or_else(|| {
        Error::Io(format!(
            "PSA-RE ECU JSON directory not found under {root} (run tools/import_psa_re.py first)"
        ))
    })?;
    load_psa_re_ecus_from_dir(&dir)
}

/// Like [`load_psa_re_ecus`], but returns `Ok(None)` when the generated
/// directory is absent (clean checkout without gitignored `data/`).
pub fn load_psa_re_ecus_if_present(root: &str) -> Result<Option<PsaReEcuCatalog>> {
    match resolve_ecu_dir(root) {
        None => Ok(None),
        Some(dir) => load_psa_re_ecus_from_dir(&dir).map(Some),
    }
}

impl PsaReEcuCatalog {
    /// Number of loaded ECU records.
    pub fn len(&self) -> usize {
        self.ecus.len()
    }

    /// True when no records were loaded.
    pub fn is_empty(&self) -> bool {
        self.ecus.is_empty()
    }

    /// All loaded records in deterministic platform/node/model order.
    pub fn ecus(&self) -> &[PsaEcu] {
        &self.ecus
    }

    /// Platform -> ECU count map.
    pub fn platform_counts(&self) -> &BTreeMap<String, usize> {
        &self.platforms
    }

    /// Records for one platform name (case-insensitive).
    pub fn ecus_for_platform(&self, platform: &str) -> Vec<&PsaEcu> {
        let wanted = platform.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.ecus
            .iter()
            .filter(|ecu| ecu.platform.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Records for one node acronym such as `CMM` (case-insensitive).
    pub fn ecus_for_node(&self, node: &str) -> Vec<&PsaEcu> {
        let wanted = node.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.ecus
            .iter()
            .filter(|ecu| ecu.node.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Records for one model name such as `DCN2` (case-insensitive).
    pub fn ecus_for_model(&self, model: &str) -> Vec<&PsaEcu> {
        let wanted = model.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.ecus
            .iter()
            .filter(|ecu| ecu.model.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Filter records by any combination of platform, node and model
    /// (all comparisons case-insensitive; empty strings are ignored).
    pub fn lookup(
        &self,
        platform: Option<&str>,
        node: Option<&str>,
        model: Option<&str>,
    ) -> Vec<&PsaEcu> {
        let platform = platform.map(str::trim).filter(|s| !s.is_empty());
        let node = node.map(str::trim).filter(|s| !s.is_empty());
        let model = model.map(str::trim).filter(|s| !s.is_empty());
        self.ecus
            .iter()
            .filter(|ecu| {
                platform.is_none_or(|p| ecu.platform.eq_ignore_ascii_case(p))
                    && node.is_none_or(|n| ecu.node.eq_ignore_ascii_case(n))
                    && model.is_none_or(|m| ecu.model.eq_ignore_ascii_case(m))
            })
            .collect()
    }

    /// Find ECUs with a variant of the given name (case-insensitive).
    pub fn lookup_variant(&self, name: &str) -> Vec<(&PsaEcu, &PsaVariant)> {
        let wanted = name.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ecu in &self.ecus {
            for variant in &ecu.variants {
                if variant.name.eq_ignore_ascii_case(wanted) {
                    out.push((ecu, variant));
                }
            }
        }
        out
    }

    /// Find variants listing the given part number (case-insensitive).
    pub fn lookup_part(&self, part: &str) -> Vec<PsaPartMatch<'_>> {
        let wanted = part.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ecu in &self.ecus {
            for variant in &ecu.variants {
                if variant
                    .parts
                    .iter()
                    .any(|value| value.eq_ignore_ascii_case(wanted))
                {
                    out.push(PsaPartMatch { ecu, variant });
                }
            }
        }
        out
    }

    /// Total variant rows across all ECUs.
    pub fn variants_count(&self) -> usize {
        self.ecus.iter().map(|ecu| ecu.variants.len()).sum()
    }

    /// Number of distinct part numbers across all variants.
    pub fn unique_parts_count(&self) -> usize {
        self.ecus
            .iter()
            .flat_map(|ecu| {
                ecu.variants
                    .iter()
                    .flat_map(|variant| variant.parts.iter().map(String::as_str))
            })
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// Deterministic summary JSON (platform counts, totals, provenance).
    pub fn summary_json(&self) -> Json {
        let platforms = Json::Object(
            self.platforms
                .iter()
                .map(|(platform, count)| (platform.clone(), Json::Number(*count as f64)))
                .collect(),
        );
        let license = if self.licenses.len() == 1 {
            self.licenses
                .iter()
                .next()
                .map_or(Json::Null, |l| Json::String(l.clone()))
        } else {
            Json::Null
        };
        let licenses = Json::Array(
            self.licenses
                .iter()
                .map(|l| Json::String(l.clone()))
                .collect(),
        );
        let vehicle_verified =
            !self.ecus.is_empty() && self.ecus.iter().all(|ecu| ecu.vehicle_verified);
        Json::Object(vec![
            ("schema".into(), Json::String(PSA_RE_ECU_SCHEMA.into())),
            ("source".into(), Json::String("prototux/PSA-RE".into())),
            ("license".into(), license),
            ("licenses".into(), licenses),
            ("files".into(), Json::Number(self.file_count as f64)),
            ("ecus".into(), Json::Number(self.ecus.len() as f64)),
            ("variants".into(), Json::Number(self.variants_count() as f64)),
            (
                "unique_parts".into(),
                Json::Number(self.unique_parts_count() as f64),
            ),
            ("platforms".into(), platforms),
            ("vehicle_verified".into(), Json::Bool(vehicle_verified)),
            ("read_only".into(), Json::Bool(true)),
        ])
    }
}

/// Helper for summary JSON tests / callers: stringify the catalog summary.
pub fn summary_json_string(catalog: &PsaReEcuCatalog) -> String {
    json::stringify(&catalog.summary_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "openlaunch-psa-re-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    const FIXTURE_JSON: &str = r#"{
      "schema": "openlaunch.psa_re_ecu_import.v1",
      "source": "prototux/PSA-RE",
      "platform": "AEE2004.full",
      "license": "Apache-2.0",
      "read_only": true,
      "vehicle_verified": false,
      "ecus": [
        {
          "platform": "AEE2004.full",
          "path": "AEE2004.full/BSI/BSI_KILO",
          "source_file": "AEE2004.full/BSI/BSI_KILO/ecu.yml",
          "node": "BSI",
          "model": "BSI_KILO",
          "display_name": {"en": "Body system interface (BSI)", "fr": "Boitier (BSI)"},
          "protocols": ["KWP-PSA2000"],
          "cars": ["T3", "D2"],
          "addressing": [
            {"transport": "can-tp", "protocol": "KWP-PSA2000", "request_id": "0x752", "response_id": "0x652", "comment": {"en": "Through gateway"}},
            {"transport": "can-tp", "bus": "HS.IS", "protocol": "KWP-PSA2000", "request_id": "0x6BC", "response_id": "0x69C"}
          ],
          "services": ["0x10", "0x21", "0x3E"],
          "variants": {
            "T3_V2": {"parts": ["9641390180"], "cars": ["T3"], "comment": {"en": "Second hardware"}},
            "T3_V1": {"parts": ["9639587680"], "cars": ["T3"]}
          },
          "identification": {"request": "21 80", "part_number": "8.7-12.0", "comment": {"en": "BCD bytes 8-12"}},
          "sessions": [{"id": "0x81", "name": {"en": "Default session"}}, {"id": "0xC0", "name": {"en": "Diagnostic session"}}],
          "security_access": [{"level": "0x83", "algorithm": "PSA_SEED_KEY", "key": "0A2D"}],
          "tester_present": {"request": "3E", "period_ms": 1000},
          "resets": [{"id": "0xB0", "name": {"en": "Reset 0xB0"}}],
          "comment": {"en": "Fixture ECU note"},
          "license": "Apache-2.0",
          "vehicle_verified": false
        },
        {
          "platform": "AEE2004.full",
          "path": "AEE2004.full/ABS/ABS80",
          "source_file": "AEE2004.full/ABS/ABS80/ecu.yml",
          "node": "ABS",
          "model": "ABS80",
          "display_name": {"en": "ABS control unit"},
          "protocols": ["UDS", "KWP-PSA2000"],
          "services": ["0x10", "0x22"],
          "cars": ["X250"],
          "variants": {"BASE_V1": {"parts": ["1234567890"]}},
          "license": "Apache-2.0",
          "vehicle_verified": false
        }
      ]
    }"#;

    #[test]
    fn parses_fixture_and_exposes_lookups() {
        let ecus = parse_psa_re_ecus_json(FIXTURE_JSON, "fixture").unwrap();
        assert_eq!(ecus.len(), 2);
        let catalog = PsaReEcuCatalog {
            ecus,
            platforms: BTreeMap::from([("AEE2004.full".to_string(), 2)]),
            file_count: 1,
            licenses: BTreeSet::from(["Apache-2.0".to_string()]),
        };
        assert_eq!(catalog.len(), 2);
        assert!(!catalog.is_empty());
        assert_eq!(catalog.variants_count(), 3);
        assert_eq!(catalog.unique_parts_count(), 3);
        assert_eq!(catalog.platforms.get("AEE2004.full"), Some(&2));
        assert_eq!(catalog.ecus_for_platform("aee2004.full").len(), 2);
        assert_eq!(catalog.ecus_for_platform("").len(), 0);
        assert_eq!(catalog.ecus_for_node("bsi").len(), 1);
        assert_eq!(catalog.ecus_for_node("ABS").len(), 1);
        assert_eq!(catalog.ecus_for_model("DCN2").len(), 0);
        assert_eq!(
            catalog
                .lookup(Some("AEE2004.full"), Some("BSI"), Some("BSI_KILO"))
                .len(),
            1
        );
        assert_eq!(catalog.lookup(None, Some("BSI"), None).len(), 1);
        assert_eq!(catalog.lookup(Some("FIAT.full"), None, None).len(), 0);
        // JSON output variants are sorted by name even if the input is not.
        let bsi = catalog.ecus_for_model("BSI_KILO")[0];
        assert_eq!(
            bsi.variants.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
            vec!["T3_V1", "T3_V2"]
        );
        assert_eq!(bsi.display_name_en(), Some("Body system interface (BSI)"));
        assert_eq!(bsi.display_name.get("fr").map(String::as_str), Some("Boitier (BSI)"));
        assert_eq!(bsi.cars, vec!["T3", "D2"]);
        assert!(bsi.has_protocol("kwp-psa2000"));
        assert!(!bsi.has_protocol("UDS"));
        assert_eq!(bsi.path, "AEE2004.full/BSI/BSI_KILO");
        assert_eq!(bsi.source_file, "AEE2004.full/BSI/BSI_KILO/ecu.yml");
        assert_eq!(bsi.license, "Apache-2.0");
        assert!(!bsi.vehicle_verified);
        assert_eq!(bsi.addressing.len(), 2);
        assert_eq!(bsi.addressing[0].request_id.as_deref(), Some("0x752"));
        assert_eq!(bsi.addressing[0].comment.get("en").map(String::as_str), Some("Through gateway"));
        assert_eq!(bsi.addressing[1].bus.as_deref(), Some("HS.IS"));
        assert_eq!(bsi.addressing[1].response_id.as_deref(), Some("0x69C"));
        assert_eq!(bsi.services, vec!["0x10", "0x21", "0x3E"]);
        let v1 = bsi.variant("t3_v1").unwrap();
        assert_eq!(v1.parts, vec!["9639587680"]);
        assert_eq!(v1.cars, vec!["T3"]);
        let v2 = bsi.variant("T3_V2").unwrap();
        assert_eq!(v2.comment.get("en").map(String::as_str), Some("Second hardware"));
        assert!(bsi.variant("").is_none());
        let ident = bsi.identification.as_ref().unwrap();
        assert_eq!(ident.request.as_deref(), Some("21 80"));
        assert_eq!(ident.part_number.as_deref(), Some("8.7-12.0"));
        assert_eq!(ident.comment.get("en").map(String::as_str), Some("BCD bytes 8-12"));
        assert_eq!(bsi.sessions.len(), 2);
        assert_eq!(bsi.sessions[0].id, "0x81");
        assert_eq!(bsi.sessions[1].name.get("en").map(String::as_str), Some("Diagnostic session"));
        assert_eq!(bsi.resets.len(), 1);
        assert_eq!(bsi.resets[0].id, "0xB0");
        let sec = &bsi.security_access[0];
        assert_eq!(sec.level, "0x83");
        assert_eq!(sec.algorithm.as_deref(), Some("PSA_SEED_KEY"));
        assert_eq!(sec.key.as_deref(), Some("0A2D"));
        let tp = bsi.tester_present.as_ref().unwrap();
        assert_eq!(tp.request.as_deref(), Some("3E"));
        assert_eq!(tp.period_ms, Some(1000));
        assert_eq!(bsi.comment.get("en").map(String::as_str), Some("Fixture ECU note"));
        assert_eq!(
            bsi.all_parts().into_iter().collect::<Vec<_>>(),
            vec!["9639587680", "9641390180"]
        );

        let abs = catalog.ecus_for_model("ABS80")[0];
        assert_eq!(abs.variants[0].cars, Vec::<String>::new());
        assert!(abs.identification.is_none());
        assert!(abs.tester_present.is_none());

        let hits = catalog.lookup_variant("t3_v2");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.model, "BSI_KILO");
        assert_eq!(hits[0].1.name, "T3_V2");
        assert!(catalog.lookup_variant("").is_empty());
        let part_hits = catalog.lookup_part("9641390180");
        assert_eq!(part_hits.len(), 1);
        assert_eq!(part_hits[0].ecu.node, "BSI");
        assert_eq!(part_hits[0].variant.name, "T3_V2");
        assert_eq!(catalog.lookup_part(" 1234567890 ").len(), 1);
        assert!(catalog.lookup_part("NOPE").is_empty());
        assert!(catalog.lookup_part("").is_empty());

        let summary = catalog.summary_json();
        assert_eq!(summary.get("schema").and_then(Json::as_str), Some(PSA_RE_ECU_SCHEMA));
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("ecus").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("variants").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("unique_parts").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("license").and_then(Json::as_str), Some("Apache-2.0"));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(summary_json_string(&catalog).contains("\"AEE2004.full\":2"));
        assert!(json::stringify(&bsi.summary_json()).contains("\"node\":\"BSI\""));
    }

    #[test]
    fn rejects_malformed_json_schema_and_records() {
        assert!(parse_psa_re_ecus_json("not json", "bad").is_err());
        assert!(parse_psa_re_ecus_json("[]", "bad").is_err());
        assert!(parse_psa_re_ecus_json("{}", "bad").is_err());
        let base = r#"{"schema":"openlaunch.psa_re_ecu_import.v1","platform":"P","license":"Apache-2.0","vehicle_verified":false,"ecus":[]}"#;
        assert!(parse_psa_re_ecus_json(base, "bad").unwrap().is_empty());
        let wrong_schema = base.replace("openlaunch.psa_re_ecu_import.v1", "wrong");
        assert!(parse_psa_re_ecus_json(&wrong_schema, "bad").is_err());

        let minimal_ecu = r#"{"platform":"P","node":"N","model":"M","display_name":{"en":"X"},"protocols":["UDS"]}"#;
        let ok = format!(
            r#"{{"schema":"openlaunch.psa_re_ecu_import.v1","platform":"P","ecus":[{minimal_ecu}]}}"#
        );
        let parsed = parse_psa_re_ecus_json(&ok, "ok").unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].source_file, "ok");
        assert_eq!(parsed[0].license, "Apache-2.0");

        let mutate = |from: &str, to: &str| {
            let doc = format!(
                r#"{{"schema":"openlaunch.psa_re_ecu_import.v1","platform":"P","ecus":[{}]}}"#,
                minimal_ecu.replace(from, to)
            );
            parse_psa_re_ecus_json(&doc, "bad")
        };
        assert!(mutate(r#""node":"N""#, r#""node":5"#).is_err());
        assert!(mutate(r#""node":"N""#, r#""node":"""#).is_err());
        assert!(mutate(r#""model":"M""#, r#""model":5"#).is_err());
        assert!(mutate(r#""model":"M""#, r#""model":"""#).is_err());
        assert!(mutate(r#""display_name":{"en":"X"}"#, r#""display_name":[]"#).is_err());
        assert!(mutate(r#""display_name":{"en":"X"}"#, r#""display_name":{}"#).is_err());
        assert!(mutate(r#""display_name":{"en":"X"}"#, r#""display_name":{"en":""}"#).is_err());
        assert!(mutate(r#""protocols":["UDS"]"#, r#""protocols":[]"#).is_err());
        assert!(mutate(r#""protocols":["UDS"]"#, r#""protocols":"UDS""#).is_err());
        assert!(mutate(r#""protocols":["UDS"]"#, r#""protocols":[5]"#).is_err());
        assert!(mutate(r#""protocols":["UDS"]"#, r#""protocols":[""]"#).is_err());
        let mismatch = format!(
            r#"{{"schema":"openlaunch.psa_re_ecu_import.v1","platform":"P","ecus":[{}]}}"#,
            minimal_ecu.replace(r#""platform":"P""#, r#""platform":"Q""#)
        );
        assert!(parse_psa_re_ecus_json(&mismatch, "bad").is_err());
        assert!(mutate(r#""model":"M""#, r#""model":"M","bogus":1"#).is_err());
        assert!(mutate(r#""model":"M""#, r#""model":"M","vehicle_verified":"no""#).is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","variants":{"V":{"parts":["1"],"bogus":true}}"#
        )
        .is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","variants":{"V":{"parts":"not-list"}}"#
        )
        .is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","addressing":[{"bogus":"x"}]"#
        )
        .is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","tester_present":{"request":"3E","period_ms":-1}"#
        )
        .is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","security_access":[{"algorithm":"x"}]"#
        )
        .is_err());
        assert!(mutate(
            r#""model":"M""#,
            r#""model":"M","sessions":[{"id":"0x81"}]"#
        )
        .is_err());
    }

    #[test]
    fn loader_reads_fixture_tree_and_handles_missing_dirs() {
        let root = temp_root("fixture");
        let ecu_dir = root.join("ecu");
        fs::create_dir_all(&ecu_dir).unwrap();
        fs::write(ecu_dir.join("AEE2004.full.json"), FIXTURE_JSON).unwrap();
        fs::write(ecu_dir.join("README.txt"), "ignored").unwrap();
        let catalog = load_psa_re_ecus(&root.to_string_lossy()).unwrap();
        assert_eq!(catalog.file_count, 1);
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog.platforms.get("AEE2004.full"), Some(&2));
        assert_eq!(catalog.licenses, BTreeSet::from(["Apache-2.0".to_string()]));
        assert_eq!(catalog.lookup(Some("AEE2004.full"), Some("BSI"), Some("BSI_KILO")).len(), 1);
        assert_eq!(catalog.lookup_part("9639587680").len(), 1);

        // Direct ecu directory also works.
        let direct = load_psa_re_ecus(&ecu_dir.to_string_lossy()).unwrap();
        assert_eq!(direct, catalog);

        // Missing directory: strict loader errors, optional loader returns None.
        let missing = root.join("definitely-missing");
        let missing_str = missing.to_string_lossy().to_string();
        assert!(matches!(load_psa_re_ecus(&missing_str), Err(Error::Io(_))));
        assert_eq!(load_psa_re_ecus_if_present(&missing_str).unwrap(), None);
        let empty = temp_root("empty");
        assert_eq!(load_psa_re_ecus_if_present(&empty.to_string_lossy()).unwrap(), None);
        assert!(matches!(load_psa_re_ecus(&empty.to_string_lossy()), Err(Error::Io(_))));

        // Empty ecu/ directory is a protocol error, not a silent empty catalog.
        let empty_ecu = empty.join("ecu");
        fs::create_dir_all(&empty_ecu).unwrap();
        assert!(matches!(
            load_psa_re_ecus(&empty.to_string_lossy()),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            load_psa_re_ecus_if_present(&empty.to_string_lossy()),
            Err(Error::Protocol(_))
        ));

        // Malformed platform JSON surfaces an error with context.
        fs::write(ecu_dir.join("bad.json"), "{not json").unwrap();
        assert!(load_psa_re_ecus(&root.to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn real_data_smoke_486_ecus_platform_counts_and_sample_dcn2() {
        let mut found = None;
        for base in [
            "../../data/stellantis/psa-re-parsed",
            "data/stellantis/psa-re-parsed",
            "../data/stellantis/psa-re-parsed",
            "../../../data/stellantis/psa-re-parsed",
        ] {
            if let Some(catalog) = load_psa_re_ecus_if_present(base)
                .unwrap_or_else(|e| panic!("load generated PSA-RE ECU JSON under {base}: {e}"))
            {
                found = Some((base, catalog));
                break;
            }
        }
        let Some((base, catalog)) = found else {
            eprintln!(
                "psa_re real-data smoke skipped: generated ecu/ dir missing (run tools/import_psa_re.py)"
            );
            return;
        };
        assert_eq!(catalog.file_count, 9, "9 per-platform JSON files under {base}");
        assert_eq!(catalog.len(), 486);
        let expected_platforms = BTreeMap::from([
            ("AEE2001.full".to_string(), 9usize),
            ("AEE2004.ev".to_string(), 65),
            ("AEE2004.full".to_string(), 86),
            ("AEE2010.eco".to_string(), 10),
            ("AEE2010.ev".to_string(), 119),
            ("AEE2010.full".to_string(), 76),
            ("FIAT.full".to_string(), 40),
            ("MMC.full".to_string(), 63),
            ("TOYOTA.full".to_string(), 18),
        ]);
        assert_eq!(catalog.platforms, expected_platforms);
        assert_eq!(catalog.variants_count(), 33203);
        assert_eq!(catalog.unique_parts_count(), 24315);
        assert_eq!(catalog.licenses, BTreeSet::from(["Apache-2.0".to_string()]));
        assert!(catalog.ecus.iter().all(|ecu| !ecu.vehicle_verified));
        assert!(catalog.ecus.iter().all(|ecu| ecu.license == "Apache-2.0"));
        assert_eq!(
            catalog.ecus.iter().filter(|e| e.has_protocol("KWP-PSA2000")).count(),
            297
        );
        assert_eq!(
            catalog.ecus.iter().filter(|e| e.has_protocol("UDS")).count(),
            244
        );
        assert_eq!(catalog.ecus_for_platform("AEE2010.ev").len(), 119);
        assert!(catalog.ecus_for_node("CMM").len() >= 9);
        assert_eq!(catalog.ecus_for_node("").len(), 0);

        let matches = catalog.lookup(Some("AEE2001.full"), Some("CMM"), Some("DCN2"));
        assert_eq!(matches.len(), 1);
        let dcn2 = matches[0];
        assert_eq!(dcn2.platform, "AEE2001.full");
        assert_eq!(dcn2.node, "CMM");
        assert_eq!(dcn2.model, "DCN2");
        assert_eq!(dcn2.display_name_en(), Some("Engine control unit (DCN2)"));
        assert_eq!(dcn2.protocols, vec!["KWP-PSA2000"]);
        assert_eq!(dcn2.cars, vec!["T3"]);
        assert_eq!(dcn2.variants.len(), 5);
        let first = dcn2.variant("T3_V1").unwrap();
        assert_eq!(first.parts, vec!["9639587680"]);
        assert_eq!(first.cars, vec!["T3"]);
        assert!(dcn2.has_protocol("KWP-PSA2000"));
        assert_eq!(dcn2.services.len(), 11);
        assert_eq!(dcn2.services[0], "0x11");
        assert!(dcn2.services.contains(&"0x81".to_string()));
        assert!(dcn2.sessions.is_empty(), "DCN2 source has resets but no sessions");
        assert_eq!(dcn2.resets.len(), 1);
        assert_eq!(dcn2.resets[0].id, "0xB0");
        assert_eq!(dcn2.security_access.len(), 1);
        assert_eq!(dcn2.security_access[0].level, "0x83");
        let ident = dcn2.identification.as_ref().unwrap();
        assert_eq!(ident.request.as_deref(), Some("21 80"));
        assert_eq!(ident.part_number.as_deref(), Some("8.7-12.0"));
        let tp = dcn2.tester_present.as_ref().unwrap();
        assert_eq!(tp.request.as_deref(), Some("3E"));
        assert_eq!(tp.period_ms, Some(1000));
        assert_eq!(dcn2.source_file, "AEE2001.full/CMM/DCN2/ecu.yml");
        assert_eq!(dcn2.path, "AEE2001.full/CMM/DCN2");

        let com2000 = catalog.ecus_for_model("COM2000");
        assert_eq!(com2000.len(), 1);
        assert_eq!(com2000[0].node, "HDC");
        assert!(com2000[0]
            .comment
            .get("en")
            .is_some_and(|text| text.starts_with("Some configuration / measure LIDs")));
        assert_eq!(catalog.ecus_for_model("DCN2").len(), 1);
        let part_hits = catalog.lookup_part("9639587680");
        assert!(part_hits
            .iter()
            .any(|hit| hit.ecu.model == "DCN2" && hit.variant.name == "T3_V1"));
        assert!(!catalog.lookup_part("3283a485b3").is_empty());
        assert!(!catalog.lookup_variant("T3_V1").is_empty());
        assert!(catalog.lookup_part("NOPE-NOT-A-PART").is_empty());

        let summary = catalog.summary_json();
        assert_eq!(summary.get("schema").and_then(Json::as_str), Some(PSA_RE_ECU_SCHEMA));
        assert_eq!(summary.get("license").and_then(Json::as_str), Some("Apache-2.0"));
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(9));
        assert_eq!(summary.get("ecus").and_then(Json::as_u32), Some(486));
        assert_eq!(summary.get("variants").and_then(Json::as_u32), Some(33203));
        assert_eq!(summary.get("unique_parts").and_then(Json::as_u32), Some(24315));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        let platform_json = summary.get("platforms").unwrap();
        assert_eq!(platform_json.get("AEE2010.ev").and_then(Json::as_u32), Some(119));
        assert_eq!(platform_json.get("TOYOTA.full").and_then(Json::as_u32), Some(18));
        let text = json::stringify(&summary);
        assert!(text.contains("\"ecus\":486"));
        eprintln!(
            "psa_re real smoke ({base}): files={} ecus={} platforms={} variants={} unique_parts={}",
            catalog.file_count,
            catalog.len(),
            catalog.platforms.len(),
            catalog.variants_count(),
            catalog.unique_parts_count()
        );
    }
}
