//! PSA-RE bus frame and topology loader (generated JSON, read-only).
//!
//! `tools/import_psa_re_buses.py` converts the local Apache-2.0
//! `prototux/PSA-RE` corpus (`data/stellantis/psa-re/buses/**/*.yml`,
//! `architectures.yml`, `nodes/*.yml`, `cars/*.yml`) into deterministic JSON
//! under gitignored `data/stellantis/psa-re-parsed/`:
//!
//! * `buses/<platform>.json` — CAN / CAN-TP / VAN / LIN frame definitions with
//!   signals, value tables, multiplexing and alternatives;
//! * `topology.json` — architectures/variants/networks, nodes and cars.
//!
//! This module is a std-only loader for that generated directory tree:
//!
//! * [`load_psa_re_buses`] reads a `psa-re-parsed` root (resolving its
//!   `buses/` child) or the `buses/` directory itself, parses every platform
//!   JSON file with schema [`PSA_RE_BUSES_SCHEMA`], optionally loads the
//!   sibling `topology.json` with schema [`PSA_RE_TOPOLOGY_SCHEMA`], and
//!   builds a [`PsaReBuses`] catalog.
//! * [`load_psa_re_buses_if_present`] returns `Ok(None)` instead of an error
//!   when the generated directory is missing, so runtime/tests stay graceful
//!   in clean checkouts where `data/` (gitignored) is absent.
//! * The catalog summarizes counts and exposes frame lookup by CAN/VAN/LIN id
//!   (optional platform filter), signal/name searches, node lookup and car
//!   lookup by project code or commercial name.
//!
//! Every record is reference metadata only (`vehicle_verified: false`,
//! Apache-2.0 source); the loader never writes or modifies files and never
//! sends frames. The local corpus is not embedded in the crate.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Schema id emitted by `tools/import_psa_re_buses.py` for `buses/*.json`.
pub const PSA_RE_BUSES_SCHEMA: &str = "openlaunch.psa_re_buses_import.v1";
/// Schema id of the aggregate `buses-summary.json`.
pub const PSA_RE_BUS_SUMMARY_SCHEMA: &str = "openlaunch.psa_re_buses_summary.v1";
/// Schema id emitted by `tools/import_psa_re_buses.py` for `topology.json`.
pub const PSA_RE_TOPOLOGY_SCHEMA: &str = "openlaunch.psa_re_topology_import.v1";
/// Upstream repository of the source corpus.
pub const PSA_RE_SOURCE: &str = "prototux/PSA-RE";
/// Upstream license of the PSA-RE source corpus.
pub const PSA_RE_LICENSE: &str = "Apache-2.0";

/// Localized `language -> text` map (languages sorted by key).
pub type LocalizedNames = BTreeMap<String, String>;

/// Raw invalid-value marker (`invalid` on a signal): one value or a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PsaReInvalid {
    Single(u64),
    List(Vec<u64>),
}

/// One value-table entry: either localized texts, an `unused` flag, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReValueEntry {
    pub unused: Option<bool>,
    pub texts: LocalizedNames,
}

impl PsaReValueEntry {
    /// True when the entry is marked `unused`.
    pub fn is_unused(&self) -> bool {
        self.unused == Some(true)
    }

    /// English meaning when localized text is present.
    pub fn english(&self) -> Option<&str> {
        self.texts.get("en").map(String::as_str)
    }
}

/// Multiplexing condition (`mux` on a signal).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReMux {
    pub selector: String,
    pub values: Vec<u64>,
}

/// One conflicting-observation override (`alternatives[]` of a signal).
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReSignalAlternative {
    pub note: LocalizedNames,
    pub bits: Option<String>,
    pub unused: Option<bool>,
    pub comment: LocalizedNames,
    pub signal_type: Option<String>,
    pub factor: Option<f64>,
    pub offset: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub units: Option<String>,
    pub invalid: Option<PsaReInvalid>,
    pub default: Option<u64>,
    pub values: BTreeMap<String, PsaReValueEntry>,
}

/// One signal inside a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReSignal {
    pub name: String,
    pub bits: String,
    pub unused: bool,
    pub alt_names: Vec<String>,
    pub comment: LocalizedNames,
    pub signal_type: Option<String>,
    pub signed: Option<bool>,
    pub factor: Option<f64>,
    pub resolution: Option<f64>,
    pub offset: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub units: Option<String>,
    pub invalid: Option<PsaReInvalid>,
    pub default: Option<u64>,
    pub values: BTreeMap<String, PsaReValueEntry>,
    pub mux_selector: bool,
    pub mux: Option<PsaReMux>,
    pub alternatives: Vec<PsaReSignalAlternative>,
    pub receivers: Vec<String>,
    pub byte_order: Option<String>,
}

impl PsaReSignal {
    /// English comment when present, else the first localized value.
    pub fn comment_en(&self) -> Option<&str> {
        self.comment
            .get("en")
            .or_else(|| self.comment.values().next())
            .map(String::as_str)
    }
}

/// ISO-TP transport block of `can-tp` frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReIsotp {
    pub flow_control_id: Option<String>,
    pub addressing: Option<String>,
    pub address: Option<String>,
    pub padding: Option<u32>,
    pub block_size: Option<u32>,
    pub st_min: Option<u32>,
    pub functional: Option<bool>,
}

/// VAN (ISO 11519-3) block of `van` frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReVan {
    pub access: Option<String>,
    pub ack: Option<bool>,
    pub rtr: Option<bool>,
    pub reply: Option<String>,
    pub requested_by: Vec<String>,
}

/// LIN block of `lin` frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReLin {
    pub protected_id: Option<String>,
    pub checksum: Option<String>,
    pub frame_type: Option<String>,
    pub master: Option<String>,
}

/// One frame-level alternative layout (`alternatives[]` of a message).
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReFrameAlternative {
    pub note: LocalizedNames,
    pub length: Option<u32>,
    pub length_min: Option<u32>,
    pub comment: LocalizedNames,
    pub periodicity: Vec<String>,
    pub senders: Vec<String>,
    pub receivers: Vec<String>,
    pub signals: Vec<PsaReSignal>,
}

/// One bus frame from a generated `buses/<platform>.json` file.
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReFrame {
    pub platform: String,
    pub bus: String,
    pub source_file: String,
    /// Canonical uppercase hex id string, e.g. `0x10C`.
    pub id: String,
    /// Numeric value of `id`.
    pub id_value: u32,
    pub name: String,
    pub frame_type: String,
    pub length: Option<u32>,
    pub length_min: Option<u32>,
    pub extended: Option<bool>,
    pub alt_names: Vec<String>,
    pub comment: LocalizedNames,
    pub observations: LocalizedNames,
    pub periodicity: Vec<String>,
    pub senders: Vec<String>,
    pub receivers: Vec<String>,
    pub isotp: Option<PsaReIsotp>,
    pub van: Option<PsaReVan>,
    pub lin: Option<PsaReLin>,
    pub signals: Vec<PsaReSignal>,
    pub alternatives: Vec<PsaReFrameAlternative>,
    pub license: String,
    pub vehicle_verified: bool,
}

impl PsaReFrame {
    /// English comment when present, else the first localized value.
    pub fn comment_en(&self) -> Option<&str> {
        self.comment
            .get("en")
            .or_else(|| self.comment.values().next())
            .map(String::as_str)
    }

    /// Lookup one signal by name (case-insensitive).
    pub fn signal(&self, name: &str) -> Option<&PsaReSignal> {
        let wanted = name.trim();
        if wanted.is_empty() {
            return None;
        }
        self.signals
            .iter()
            .find(|signal| signal.name.eq_ignore_ascii_case(wanted))
    }

    /// True when the `extended` flag is set.
    pub fn is_extended(&self) -> bool {
        self.extended.unwrap_or(false)
    }

    /// Small deterministic JSON summary for this frame.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("platform".into(), Json::String(self.platform.clone())),
            ("bus".into(), Json::String(self.bus.clone())),
            ("id".into(), Json::String(self.id.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("type".into(), Json::String(self.frame_type.clone())),
            (
                "length".into(),
                self.length.map_or(Json::Null, |n| Json::Number(n as f64)),
            ),
            ("signals".into(), Json::Number(self.signals.len() as f64)),
            ("source_file".into(), Json::String(self.source_file.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
        ])
    }
}

/// One bus definition under an architecture network.
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReBusDef {
    pub protocol: String,
    pub bitrate: Option<f64>,
    pub display_name: LocalizedNames,
    pub comment: LocalizedNames,
}

/// One architecture variant (`architectures.<ARCH>.<variant>`).
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReArchitectureVariant {
    pub architecture: String,
    pub variant: String,
    pub parent: Option<String>,
    pub years: Option<String>,
    pub status: Option<String>,
    pub display_name: LocalizedNames,
    pub comment: LocalizedNames,
    pub protocols: Vec<String>,
    pub networks: BTreeMap<String, BTreeMap<String, PsaReBusDef>>,
}

impl PsaReArchitectureVariant {
    /// Concise `<ARCH>.<variant>` identifier used by cars/nodes.
    pub fn id(&self) -> String {
        format!("{}.{}", self.architecture, self.variant)
    }

    /// English comment when present, else the first localized value.
    pub fn comment_en(&self) -> Option<&str> {
        self.comment
            .get("en")
            .or_else(|| self.comment.values().next())
            .map(String::as_str)
    }
}

/// Short diagnostic addressing summary of a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReNodeDiag {
    pub protocols: Vec<String>,
    pub bus: Option<String>,
    pub request_id: Option<String>,
    pub response_id: Option<String>,
    pub kline_address: Option<String>,
    pub obd_request_id: Option<String>,
    pub obd_response_id: Option<String>,
}

/// One ECU node of an architecture variant (`nodes/<ARCH>.<variant>.yml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReNode {
    /// Node file platform, e.g. `AEE2010.hybrid`.
    pub platform: String,
    /// Node acronym, e.g. `BSI`.
    pub node: String,
    pub name: LocalizedNames,
    pub buses: Vec<String>,
    pub ids: BTreeMap<String, String>,
    pub alt: Vec<String>,
    pub comment: LocalizedNames,
    pub released: Option<bool>,
    pub diag: Option<PsaReNodeDiag>,
    pub diag_services: Vec<String>,
}

impl PsaReNode {
    /// English name when present, else the first localized value.
    pub fn name_en(&self) -> Option<&str> {
        self.name
            .get("en")
            .or_else(|| self.name.values().next())
            .map(String::as_str)
    }

    /// True when the node matches an alternate acronym (case-insensitive).
    pub fn has_alt(&self, alt: &str) -> bool {
        let wanted = alt.trim();
        !wanted.is_empty()
            && self
                .alt
                .iter()
                .any(|value| value.eq_ignore_ascii_case(wanted))
    }
}

/// One version/variant of a car project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReCarVersion {
    pub architecture: Option<String>,
    pub years: Option<String>,
    pub codes: Vec<String>,
    pub comment: LocalizedNames,
    pub nodes: BTreeMap<String, Vec<String>>,
    pub optional_nodes: Vec<String>,
    pub buses: Vec<String>,
    pub ecu_models: BTreeMap<String, Vec<String>>,
}

/// One car project (`cars/<ID>.yml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaReCar {
    pub id: String,
    pub source_file: String,
    /// Project/silhouette code -> commercial name(s).
    pub codes: BTreeMap<String, Vec<String>>,
    pub brands: Vec<String>,
    pub names: Vec<String>,
    pub platform: Option<String>,
    pub years: Option<String>,
    pub comment: LocalizedNames,
    pub versions: BTreeMap<String, PsaReCarVersion>,
}

impl PsaReCar {
    /// True when any project code maps to the given commercial name.
    pub fn has_code_name(&self, name: &str) -> bool {
        let wanted = name.trim();
        !wanted.is_empty()
            && self.codes.values().flatten().any(|value| {
                value.eq_ignore_ascii_case(wanted)
                    || value
                        .to_ascii_lowercase()
                        .contains(&wanted.to_ascii_lowercase())
            })
    }
}

/// Parsed `topology.json` document.
#[derive(Clone, Debug, PartialEq)]
pub struct PsaReTopology {
    pub license: String,
    pub vehicle_verified: bool,
    pub source_files: Vec<String>,
    pub ignored_files: Vec<String>,
    pub architectures: Vec<PsaReArchitectureVariant>,
    pub nodes: Vec<PsaReNode>,
    pub cars: Vec<PsaReCar>,
}

/// Catalog of all loaded PSA-RE frames and topology metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PsaReBuses {
    pub frames: Vec<PsaReFrame>,
    pub architectures: Vec<PsaReArchitectureVariant>,
    pub nodes: Vec<PsaReNode>,
    pub cars: Vec<PsaReCar>,
    /// Platform -> frame count map.
    pub platforms: BTreeMap<String, usize>,
    /// Platform -> (network.bus -> frame count).
    pub platform_buses: BTreeMap<String, BTreeMap<String, usize>>,
    pub licenses: BTreeSet<String>,
    pub file_count: usize,
    pub topology_present: bool,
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
            return Err(Error::Protocol(format!("{context}: unknown key '{key}'")));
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
        let text = item
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}[{idx}]: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}[{idx}]: empty string")));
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

fn optional_u32(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<u32>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(_)) => get_field(obj, key)
            .and_then(Json::as_u32)
            .map(Some)
            .ok_or_else(|| {
                Error::Protocol(format!("{context}: '{key}' must be a non-negative integer"))
            }),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a non-negative integer"
        ))),
    }
}

fn optional_f64(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<f64>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(value)) if value.is_finite() => Ok(Some(*value)),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a finite number"
        ))),
    }
}

fn u64_value(value: &Json, context: &str) -> Result<u64> {
    let number = value
        .as_f64()
        .ok_or_else(|| Error::Protocol(format!("{context}: expected non-negative integer")))?;
    if number >= 0.0 && number.fract() == 0.0 && number <= 9_007_199_254_740_992.0 {
        Ok(number as u64)
    } else {
        Err(Error::Protocol(format!(
            "{context}: expected non-negative integer"
        )))
    }
}

fn optional_u64(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<u64>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => u64_value(value, &format!("{context}.{key}")).map(Some),
    }
}

fn u64_list_value(value: &Json, context: &str) -> Result<Vec<u64>> {
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{context}: expected array")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        out.push(u64_value(item, &format!("{context}[{idx}]"))?);
    }
    Ok(out)
}

fn localized_from_value(value: &Json, context: &str) -> Result<LocalizedNames> {
    let obj = as_object(value, context)?;
    let mut out = BTreeMap::new();
    for (lang, text) in obj {
        if lang.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}: empty language key")));
        }
        let text = text
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}.{lang}: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.{lang}: empty text")));
        }
        if out.insert(lang.clone(), text.to_string()).is_some() {
            return Err(Error::Protocol(format!(
                "{context}: duplicate language '{lang}'"
            )));
        }
    }
    Ok(out)
}

fn required_localized(obj: &[(String, Json)], key: &str, context: &str) -> Result<LocalizedNames> {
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

fn optional_localized(obj: &[(String, Json)], key: &str, context: &str) -> Result<LocalizedNames> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(BTreeMap::new()),
        Some(value) => localized_from_value(value, &format!("{context}.{key}")),
    }
}

fn parse_hex_u32(text: &str) -> Option<u32> {
    let trimmed = text.trim();
    let body = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))?;
    if body.is_empty() {
        return None;
    }
    u32::from_str_radix(body, 16).ok()
}

fn parse_bool_text(value: Option<&Json>, context: &str) -> Result<bool> {
    match value {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: 'vehicle_verified' must be a boolean"
        ))),
    }
}

fn parse_value_entry(value: &Json, context: &str) -> Result<PsaReValueEntry> {
    let obj = as_object(value, context)?;
    let mut unused = None;
    let mut texts = BTreeMap::new();
    for (key, item) in obj {
        if key == "unused" {
            let flag = match item {
                Json::Bool(flag) => *flag,
                _ => {
                    return Err(Error::Protocol(format!(
                        "{context}.unused: expected boolean"
                    )))
                }
            };
            unused = Some(flag);
            continue;
        }
        if key.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}: empty value language key"
            )));
        }
        let text = item
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}.{key}: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.{key}: empty text")));
        }
        if texts.insert(key.clone(), text.to_string()).is_some() {
            return Err(Error::Protocol(format!(
                "{context}: duplicate language '{key}'"
            )));
        }
    }
    if unused.is_none() && texts.is_empty() {
        return Err(Error::Protocol(format!("{context}: empty value entry")));
    }
    Ok(PsaReValueEntry { unused, texts })
}

fn optional_values(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<BTreeMap<String, PsaReValueEntry>> {
    let Some(value) = get_field(obj, key) else {
        return Ok(BTreeMap::new());
    };
    if matches!(value, Json::Null) {
        return Ok(BTreeMap::new());
    }
    let map = as_object(value, &format!("{context}.{key}"))?;
    let mut out = BTreeMap::new();
    for (raw, entry) in map {
        if raw.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.{key}: empty value key")));
        }
        out.insert(
            raw.clone(),
            parse_value_entry(entry, &format!("{context}.{key}.{raw}"))?,
        );
    }
    Ok(out)
}

fn optional_invalid(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<Option<PsaReInvalid>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(value @ Json::Number(_)) => u64_value(value, &format!("{context}.{key}"))
            .map(|value| Some(PsaReInvalid::Single(value))),
        Some(Json::Array(items)) => {
            let mut values = Vec::with_capacity(items.len());
            for (idx, item) in items.iter().enumerate() {
                values.push(u64_value(item, &format!("{context}.{key}[{idx}]"))?);
            }
            Ok(Some(PsaReInvalid::List(values)))
        }
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a non-negative integer, array or null"
        ))),
    }
}

fn parse_mux(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<PsaReMux>> {
    let Some(value) = get_field(obj, key) else {
        return Ok(None);
    };
    if matches!(value, Json::Null) {
        return Ok(None);
    }
    let ctx = format!("{context}.{key}");
    let map = as_object(value, &ctx)?;
    reject_unknown_keys(map, &["selector", "values"], &ctx)?;
    let selector = require_string(map, "selector", &ctx)?;
    let values_value = get_field(map, "values")
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing 'values'")))?;
    let values = u64_list_value(values_value, &format!("{ctx}.values"))?;
    if values.is_empty() {
        return Err(Error::Protocol(format!("{ctx}.values: must not be empty")));
    }
    Ok(Some(PsaReMux { selector, values }))
}

fn parse_signal_alternative(value: &Json, context: &str) -> Result<PsaReSignalAlternative> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "note", "bits", "unused", "comment", "type", "factor", "offset", "min", "max", "units",
            "invalid", "default", "values",
        ],
        context,
    )?;
    let note = required_localized(obj, "note", context)?;
    Ok(PsaReSignalAlternative {
        note,
        bits: optional_string(obj, "bits", context)?,
        unused: optional_bool(obj, "unused", context)?,
        comment: optional_localized(obj, "comment", context)?,
        signal_type: optional_string(obj, "type", context)?,
        factor: optional_f64(obj, "factor", context)?,
        offset: optional_f64(obj, "offset", context)?,
        min: optional_f64(obj, "min", context)?,
        max: optional_f64(obj, "max", context)?,
        units: optional_string(obj, "units", context)?,
        invalid: optional_invalid(obj, "invalid", context)?,
        default: optional_u64(obj, "default", context)?,
        values: optional_values(obj, "values", context)?,
    })
}

const SIGNAL_KEYS: &[&str] = &[
    "name",
    "bits",
    "unused",
    "alt_names",
    "comment",
    "type",
    "signed",
    "factor",
    "resolution",
    "offset",
    "min",
    "max",
    "units",
    "invalid",
    "default",
    "values",
    "mux_selector",
    "mux",
    "alternatives",
    "receivers",
    "byte_order",
];

fn parse_signal(name: &str, value: &Json, context: &str) -> Result<PsaReSignal> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(obj, SIGNAL_KEYS, context)?;
    let bits = require_string(obj, "bits", context)?;
    let alternatives_value = get_field(obj, "alternatives");
    let mut alternatives = Vec::new();
    if let Some(value) = alternatives_value {
        if !matches!(value, Json::Null) {
            let items = value.as_array().ok_or_else(|| {
                Error::Protocol(format!("{context}.alternatives: expected array"))
            })?;
            for (idx, item) in items.iter().enumerate() {
                alternatives.push(parse_signal_alternative(
                    item,
                    &format!("{context}.alternatives[{idx}]"),
                )?);
            }
        }
    }
    Ok(PsaReSignal {
        name: name.to_string(),
        bits,
        unused: optional_bool(obj, "unused", context)?.unwrap_or(false),
        alt_names: optional_string_list(obj, "alt_names", context, false)?,
        comment: optional_localized(obj, "comment", context)?,
        signal_type: optional_string(obj, "type", context)?,
        signed: optional_bool(obj, "signed", context)?,
        factor: optional_f64(obj, "factor", context)?,
        resolution: optional_f64(obj, "resolution", context)?,
        offset: optional_f64(obj, "offset", context)?,
        min: optional_f64(obj, "min", context)?,
        max: optional_f64(obj, "max", context)?,
        units: optional_string(obj, "units", context)?,
        invalid: optional_invalid(obj, "invalid", context)?,
        default: optional_u64(obj, "default", context)?,
        values: optional_values(obj, "values", context)?,
        mux_selector: optional_bool(obj, "mux_selector", context)?.unwrap_or(false),
        mux: parse_mux(obj, "mux", context)?,
        alternatives,
        receivers: optional_string_list(obj, "receivers", context, false)?,
        byte_order: optional_string(obj, "byte_order", context)?,
    })
}

fn parse_signals(obj: &[(String, Json)], key: &str, context: &str) -> Result<Vec<PsaReSignal>> {
    let value = get_field(obj, key)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing '{key}'")))?;
    let map = as_object(value, &format!("{context}.{key}"))?;
    if map.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}.{key}: signal map must not be empty"
        )));
    }
    let mut signals = Vec::with_capacity(map.len());
    for (name, item) in map {
        if name.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.{key}: empty signal name"
            )));
        }
        signals.push(parse_signal(
            name,
            item,
            &format!("{context}.{key}.{name}"),
        )?);
    }
    signals.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(signals)
}

fn parse_isotp(obj: &[(String, Json)], context: &str) -> Result<PsaReIsotp> {
    let ctx = format!("{context}.isotp");
    let value = get_field(obj, "isotp")
        .ok_or_else(|| Error::Protocol(format!("{context}: missing 'isotp'")))?;
    let map = as_object(value, &ctx)?;
    reject_unknown_keys(
        map,
        &[
            "flow_control_id",
            "addressing",
            "address",
            "padding",
            "block_size",
            "st_min",
            "functional",
        ],
        &ctx,
    )?;
    Ok(PsaReIsotp {
        flow_control_id: optional_string(map, "flow_control_id", &ctx)?,
        addressing: optional_string(map, "addressing", &ctx)?,
        address: optional_string(map, "address", &ctx)?,
        padding: optional_u32(map, "padding", &ctx)?,
        block_size: optional_u32(map, "block_size", &ctx)?,
        st_min: optional_u32(map, "st_min", &ctx)?,
        functional: optional_bool(map, "functional", &ctx)?,
    })
}

fn parse_van(obj: &[(String, Json)], context: &str) -> Result<PsaReVan> {
    let ctx = format!("{context}.van");
    let value = get_field(obj, "van")
        .ok_or_else(|| Error::Protocol(format!("{context}: missing 'van'")))?;
    let map = as_object(value, &ctx)?;
    reject_unknown_keys(
        map,
        &["access", "ack", "rtr", "reply", "requested_by"],
        &ctx,
    )?;
    Ok(PsaReVan {
        access: optional_string(map, "access", &ctx)?,
        ack: optional_bool(map, "ack", &ctx)?,
        rtr: optional_bool(map, "rtr", &ctx)?,
        reply: optional_string(map, "reply", &ctx)?,
        requested_by: optional_string_list(map, "requested_by", &ctx, false)?,
    })
}

fn parse_lin(obj: &[(String, Json)], context: &str) -> Result<PsaReLin> {
    let ctx = format!("{context}.lin");
    let value = get_field(obj, "lin")
        .ok_or_else(|| Error::Protocol(format!("{context}: missing 'lin'")))?;
    let map = as_object(value, &ctx)?;
    reject_unknown_keys(
        map,
        &["protected_id", "checksum", "frame_type", "master"],
        &ctx,
    )?;
    Ok(PsaReLin {
        protected_id: optional_string(map, "protected_id", &ctx)?,
        checksum: optional_string(map, "checksum", &ctx)?,
        frame_type: optional_string(map, "frame_type", &ctx)?,
        master: optional_string(map, "master", &ctx)?,
    })
}

fn parse_frame_alternative(value: &Json, context: &str) -> Result<PsaReFrameAlternative> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "note",
            "length",
            "length_min",
            "comment",
            "periodicity",
            "senders",
            "receivers",
            "signals",
        ],
        context,
    )?;
    let note = required_localized(obj, "note", context)?;
    let signals = if get_field(obj, "signals").is_some() {
        parse_signals(obj, "signals", context)?
    } else {
        Vec::new()
    };
    Ok(PsaReFrameAlternative {
        note,
        length: optional_u32(obj, "length", context)?,
        length_min: optional_u32(obj, "length_min", context)?,
        comment: optional_localized(obj, "comment", context)?,
        periodicity: optional_string_list(obj, "periodicity", context, false)?,
        senders: optional_string_list(obj, "senders", context, false)?,
        receivers: optional_string_list(obj, "receivers", context, false)?,
        signals,
    })
}

const FRAME_KEYS: &[&str] = &[
    "platform",
    "bus",
    "source_file",
    "id",
    "name",
    "type",
    "length",
    "length_min",
    "extended",
    "alt_names",
    "comment",
    "observations",
    "periodicity",
    "senders",
    "receivers",
    "isotp",
    "van",
    "lin",
    "signals",
    "alternatives",
    "license",
    "vehicle_verified",
];

fn parse_frame_record(
    value: &Json,
    file_platform: &str,
    file_license: &str,
    file_verified: bool,
    source_name: &str,
    index: usize,
) -> Result<PsaReFrame> {
    let context = format!("{source_name} frame[{index}]");
    let obj = as_object(value, &context)?;
    reject_unknown_keys(obj, FRAME_KEYS, &context)?;
    let platform =
        optional_string(obj, "platform", &context)?.unwrap_or_else(|| file_platform.to_string());
    if !platform.eq_ignore_ascii_case(file_platform) {
        return Err(Error::Protocol(format!(
            "{context}: platform '{platform}' does not match file platform '{file_platform}'"
        )));
    }
    let bus = require_string(obj, "bus", &context)?;
    let source_file =
        optional_string(obj, "source_file", &context)?.unwrap_or_else(|| source_name.to_string());
    let id = require_string(obj, "id", &context)?;
    let id_value = parse_hex_u32(&id)
        .ok_or_else(|| Error::Protocol(format!("{context}: '{id}' is not a hex frame id")))?;
    let name = require_string(obj, "name", &context)?;
    let frame_type = require_string(obj, "type", &context)?;
    let license =
        optional_string(obj, "license", &context)?.unwrap_or_else(|| file_license.to_string());
    let vehicle_verified =
        optional_bool(obj, "vehicle_verified", &context)?.unwrap_or(file_verified);
    let alternatives_value = get_field(obj, "alternatives");
    let mut alternatives = Vec::new();
    if let Some(value) = alternatives_value {
        if !matches!(value, Json::Null) {
            let items = value.as_array().ok_or_else(|| {
                Error::Protocol(format!("{context}.alternatives: expected array"))
            })?;
            for (idx, item) in items.iter().enumerate() {
                alternatives.push(parse_frame_alternative(
                    item,
                    &format!("{context}.alternatives[{idx}]"),
                )?);
            }
        }
    }
    Ok(PsaReFrame {
        platform,
        bus,
        source_file,
        id,
        id_value,
        name,
        frame_type,
        length: optional_u32(obj, "length", &context)?,
        length_min: optional_u32(obj, "length_min", &context)?,
        extended: optional_bool(obj, "extended", &context)?,
        alt_names: optional_string_list(obj, "alt_names", &context, false)?,
        comment: optional_localized(obj, "comment", &context)?,
        observations: optional_localized(obj, "observations", &context)?,
        periodicity: optional_string_list(obj, "periodicity", &context, false)?,
        senders: optional_string_list(obj, "senders", &context, false)?,
        receivers: optional_string_list(obj, "receivers", &context, false)?,
        isotp: if get_field(obj, "isotp").is_some() {
            Some(parse_isotp(obj, &context)?)
        } else {
            None
        },
        van: if get_field(obj, "van").is_some() {
            Some(parse_van(obj, &context)?)
        } else {
            None
        },
        lin: if get_field(obj, "lin").is_some() {
            Some(parse_lin(obj, &context)?)
        } else {
            None
        },
        signals: parse_signals(obj, "signals", &context)?,
        alternatives,
        license,
        vehicle_verified,
    })
}

const BUS_FILE_KEYS: &[&str] = &[
    "schema",
    "source",
    "license",
    "vehicle_verified",
    "read_only",
    "platform",
    "counts",
    "source_files",
    "malformed",
    "frames",
];

/// Parse one generated platform document (`buses/<platform>.json`).
pub fn parse_psa_re_buses_json(input: &str, source_name: &str) -> Result<Vec<PsaReFrame>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| wrap_context(e, source_name))?;
    let obj = as_object(&root, source_name)?;
    reject_unknown_keys(obj, BUS_FILE_KEYS, source_name)?;
    let schema = require_string(obj, "schema", source_name)?;
    if schema != PSA_RE_BUSES_SCHEMA {
        return Err(Error::Protocol(format!(
            "{source_name}: unsupported schema '{schema}' (expected {PSA_RE_BUSES_SCHEMA})"
        )));
    }
    let platform = require_string(obj, "platform", source_name)?;
    let license =
        optional_string(obj, "license", source_name)?.unwrap_or_else(|| PSA_RE_LICENSE.to_string());
    let file_verified = parse_bool_text(get_field(obj, "vehicle_verified"), source_name)?;
    if get_field(obj, "source_files").is_some() {
        optional_string_list(obj, "source_files", source_name, false)?;
    }
    let frames_value = get_field(obj, "frames")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'frames' array")))?;
    let frames_array = frames_value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{source_name}: 'frames' must be an array")))?;
    let mut frames = Vec::with_capacity(frames_array.len());
    for (idx, item) in frames_array.iter().enumerate() {
        frames.push(parse_frame_record(
            item,
            &platform,
            &license,
            file_verified,
            source_name,
            idx,
        )?);
    }
    frames.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.bus.cmp(&b.bus))
            .then_with(|| a.id_value.cmp(&b.id_value))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    Ok(frames)
}

fn parse_bus_def(value: &Json, context: &str) -> Result<PsaReBusDef> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &["protocol", "bitrate", "display_name", "comment"],
        context,
    )?;
    Ok(PsaReBusDef {
        protocol: require_string(obj, "protocol", context)?,
        bitrate: optional_f64(obj, "bitrate", context)?,
        display_name: optional_localized(obj, "display_name", context)?,
        comment: optional_localized(obj, "comment", context)?,
    })
}

fn parse_architecture_variant(
    architecture: &str,
    variant: &str,
    value: &Json,
    context: &str,
) -> Result<PsaReArchitectureVariant> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "comment",
            "display_name",
            "parent",
            "years",
            "status",
            "networks",
            "protocols",
        ],
        context,
    )?;
    let comment = required_localized(obj, "comment", context)?;
    let mut networks = BTreeMap::new();
    if let Some(networks_value) = get_field(obj, "networks") {
        if !matches!(networks_value, Json::Null) {
            let networks_map = as_object(networks_value, &format!("{context}.networks"))?;
            for (net_name, buses_value) in networks_map {
                let buses_map = as_object(buses_value, &format!("{context}.networks.{net_name}"))?;
                let mut buses = BTreeMap::new();
                for (bus_name, bus_value) in buses_map {
                    buses.insert(
                        bus_name.clone(),
                        parse_bus_def(
                            bus_value,
                            &format!("{context}.networks.{net_name}.{bus_name}"),
                        )?,
                    );
                }
                if networks.insert(net_name.clone(), buses).is_some() {
                    return Err(Error::Protocol(format!(
                        "{context}.networks: duplicate network '{net_name}'"
                    )));
                }
            }
        }
    }
    Ok(PsaReArchitectureVariant {
        architecture: architecture.to_string(),
        variant: variant.to_string(),
        parent: optional_string(obj, "parent", context)?,
        years: optional_string(obj, "years", context)?,
        status: optional_string(obj, "status", context)?,
        display_name: optional_localized(obj, "display_name", context)?,
        comment,
        protocols: optional_string_list(obj, "protocols", context, false)?,
        networks,
    })
}

fn parse_node_diag(value: &Json, context: &str) -> Result<PsaReNodeDiag> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "protocols",
            "bus",
            "request_id",
            "response_id",
            "kline_address",
            "obd_request_id",
            "obd_response_id",
        ],
        context,
    )?;
    Ok(PsaReNodeDiag {
        protocols: optional_string_list(obj, "protocols", context, false)?,
        bus: optional_string(obj, "bus", context)?,
        request_id: optional_string(obj, "request_id", context)?,
        response_id: optional_string(obj, "response_id", context)?,
        kline_address: optional_string(obj, "kline_address", context)?,
        obd_request_id: optional_string(obj, "obd_request_id", context)?,
        obd_response_id: optional_string(obj, "obd_response_id", context)?,
    })
}

fn parse_string_map(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<BTreeMap<String, String>> {
    let Some(value) = get_field(obj, key) else {
        return Ok(BTreeMap::new());
    };
    if matches!(value, Json::Null) {
        return Ok(BTreeMap::new());
    }
    let map = as_object(value, &format!("{context}.{key}"))?;
    let mut out = BTreeMap::new();
    for (k, v) in map {
        if k.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.{key}: empty key")));
        }
        let text = v
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}.{key}.{k}: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.{key}.{k}: empty string"
            )));
        }
        if out.insert(k.clone(), text.to_string()).is_some() {
            return Err(Error::Protocol(format!(
                "{context}.{key}: duplicate key '{k}'"
            )));
        }
    }
    Ok(out)
}

fn parse_string_list_map(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<BTreeMap<String, Vec<String>>> {
    let Some(value) = get_field(obj, key) else {
        return Ok(BTreeMap::new());
    };
    if matches!(value, Json::Null) {
        return Ok(BTreeMap::new());
    }
    let map = as_object(value, &format!("{context}.{key}"))?;
    let mut out = BTreeMap::new();
    for (k, v) in map {
        if k.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.{key}: empty key")));
        }
        let list = string_list_value(v, &format!("{context}.{key}.{k}"))?;
        if out.insert(k.clone(), list).is_some() {
            return Err(Error::Protocol(format!(
                "{context}.{key}: duplicate key '{k}'"
            )));
        }
    }
    Ok(out)
}

fn parse_node(platform: &str, node_name: &str, value: &Json, context: &str) -> Result<PsaReNode> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "platform",
            "name",
            "bus",
            "id",
            "alt",
            "comment",
            "released",
            "diag",
            "diag_services",
        ],
        context,
    )?;
    if let Some(inner_platform) = optional_string(obj, "platform", context)? {
        if !inner_platform.eq_ignore_ascii_case(platform) {
            return Err(Error::Protocol(format!(
                "{context}: platform '{inner_platform}' does not match outer '{platform}'"
            )));
        }
    }
    let buses = optional_string_list(obj, "bus", context, true)?;
    if buses.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: node must list at least one bus"
        )));
    }
    let diag = match get_field(obj, "diag") {
        None | Some(Json::Null) => None,
        Some(value) => Some(parse_node_diag(value, &format!("{context}.diag"))?),
    };
    Ok(PsaReNode {
        platform: platform.to_string(),
        node: node_name.to_string(),
        name: required_localized(obj, "name", context)?,
        buses,
        ids: parse_string_map(obj, "id", context)?,
        alt: optional_string_list(obj, "alt", context, false)?,
        comment: optional_localized(obj, "comment", context)?,
        released: optional_bool(obj, "released", context)?,
        diag,
        diag_services: optional_string_list(obj, "diag_services", context, false)?,
    })
}

fn parse_code_names(value: &Json, context: &str) -> Result<Vec<String>> {
    match value {
        Json::String(text) => {
            if text.trim().is_empty() {
                return Err(Error::Protocol(format!("{context}: empty car code name")));
            }
            Ok(vec![text.clone()])
        }
        Json::Array(_) => string_list_value(value, context),
        _ => Err(Error::Protocol(format!(
            "{context}: expected string or string array"
        ))),
    }
}

fn parse_car_version(value: &Json, context: &str) -> Result<PsaReCarVersion> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "architecture",
            "years",
            "codes",
            "comment",
            "nodes",
            "optional_nodes",
            "buses",
            "ecu_models",
        ],
        context,
    )?;
    Ok(PsaReCarVersion {
        architecture: optional_string(obj, "architecture", context)?,
        years: optional_string(obj, "years", context)?,
        codes: optional_string_list(obj, "codes", context, false)?,
        comment: optional_localized(obj, "comment", context)?,
        nodes: parse_string_list_map(obj, "nodes", context)?,
        optional_nodes: optional_string_list(obj, "optional_nodes", context, false)?,
        buses: optional_string_list(obj, "buses", context, false)?,
        ecu_models: parse_string_list_map(obj, "ecu_models", context)?,
    })
}

fn parse_car(car_id: &str, value: &Json, context: &str) -> Result<PsaReCar> {
    let obj = as_object(value, context)?;
    reject_unknown_keys(
        obj,
        &[
            "id",
            "source_file",
            "codes",
            "brand",
            "names",
            "platform",
            "years",
            "comment",
            "versions",
        ],
        context,
    )?;
    if let Some(inner_id) = optional_string(obj, "id", context)? {
        if !inner_id.eq_ignore_ascii_case(car_id) {
            return Err(Error::Protocol(format!(
                "{context}: car id '{inner_id}' does not match key '{car_id}'"
            )));
        }
    }
    let source_file = optional_string(obj, "source_file", context)?
        .unwrap_or_else(|| format!("cars/{car_id}.yml"));
    let codes_value = get_field(obj, "codes")
        .ok_or_else(|| Error::Protocol(format!("{context}: missing 'codes'")))?;
    let codes_map = as_object(codes_value, &format!("{context}.codes"))?;
    let mut codes = BTreeMap::new();
    for (code, names_value) in codes_map {
        if code.trim().is_empty() {
            return Err(Error::Protocol(format!("{context}.codes: empty code key")));
        }
        let names = parse_code_names(names_value, &format!("{context}.codes.{code}"))?;
        codes.insert(code.clone(), names);
    }
    let versions_value = get_field(obj, "versions")
        .ok_or_else(|| Error::Protocol(format!("{context}: missing 'versions'")))?;
    let versions_map = as_object(versions_value, &format!("{context}.versions"))?;
    let mut versions = BTreeMap::new();
    for (name, version_value) in versions_map {
        if name.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.versions: empty version key"
            )));
        }
        versions.insert(
            name.clone(),
            parse_car_version(version_value, &format!("{context}.versions.{name}"))?,
        );
    }
    Ok(PsaReCar {
        id: car_id.to_string(),
        source_file,
        codes,
        brands: optional_string_list(obj, "brand", context, false)?,
        names: optional_string_list(obj, "names", context, false)?,
        platform: optional_string(obj, "platform", context)?,
        years: optional_string(obj, "years", context)?,
        comment: optional_localized(obj, "comment", context)?,
        versions,
    })
}

const TOPOLOGY_KEYS: &[&str] = &[
    "schema",
    "source",
    "source_root",
    "license",
    "vehicle_verified",
    "read_only",
    "counts",
    "malformed",
    "source_files",
    "ignored_files",
    "architectures",
    "nodes",
    "cars",
];

/// Parse the generated `topology.json` document.
pub fn parse_psa_re_topology_json(input: &str, source_name: &str) -> Result<PsaReTopology> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| wrap_context(e, source_name))?;
    let obj = as_object(&root, source_name)?;
    reject_unknown_keys(obj, TOPOLOGY_KEYS, source_name)?;
    let schema = require_string(obj, "schema", source_name)?;
    if schema != PSA_RE_TOPOLOGY_SCHEMA {
        return Err(Error::Protocol(format!(
            "{source_name}: unsupported schema '{schema}' (expected {PSA_RE_TOPOLOGY_SCHEMA})"
        )));
    }
    let license =
        optional_string(obj, "license", source_name)?.unwrap_or_else(|| PSA_RE_LICENSE.to_string());
    let vehicle_verified = parse_bool_text(get_field(obj, "vehicle_verified"), source_name)?;
    let source_files = optional_string_list(obj, "source_files", source_name, false)?;
    let ignored_files = optional_string_list(obj, "ignored_files", source_name, false)?;

    let architectures_value = get_field(obj, "architectures")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'architectures'")))?;
    let architectures_map =
        as_object(architectures_value, &format!("{source_name}.architectures"))?;
    let mut architectures = Vec::new();
    for (architecture, variants_value) in architectures_map {
        if architecture.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{source_name}.architectures: empty architecture key"
            )));
        }
        let variants_map = as_object(
            variants_value,
            &format!("{source_name}.architectures.{architecture}"),
        )?;
        for (variant, variant_value) in variants_map {
            if variant.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "{source_name}.architectures.{architecture}: empty variant key"
                )));
            }
            architectures.push(parse_architecture_variant(
                architecture,
                variant,
                variant_value,
                &format!("{source_name}.architectures.{architecture}.{variant}"),
            )?);
        }
    }
    architectures.sort_by(|a, b| {
        a.architecture
            .cmp(&b.architecture)
            .then_with(|| a.variant.cmp(&b.variant))
    });

    let nodes_value = get_field(obj, "nodes")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'nodes'")))?;
    let nodes_map = as_object(nodes_value, &format!("{source_name}.nodes"))?;
    let mut nodes = Vec::new();
    for (platform, platform_nodes_value) in nodes_map {
        if platform.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{source_name}.nodes: empty platform key"
            )));
        }
        let platform_nodes = as_object(
            platform_nodes_value,
            &format!("{source_name}.nodes.{platform}"),
        )?;
        for (node_name, node_value) in platform_nodes {
            if node_name.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "{source_name}.nodes.{platform}: empty node key"
                )));
            }
            nodes.push(parse_node(
                platform,
                node_name,
                node_value,
                &format!("{source_name}.nodes.{platform}.{node_name}"),
            )?);
        }
    }
    nodes.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.node.cmp(&b.node))
    });

    let cars_value = get_field(obj, "cars")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'cars'")))?;
    let cars_map = as_object(cars_value, &format!("{source_name}.cars"))?;
    let mut cars = Vec::new();
    for (car_id, car_value) in cars_map {
        if car_id.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{source_name}.cars: empty car key"
            )));
        }
        cars.push(parse_car(
            car_id,
            car_value,
            &format!("{source_name}.cars.{car_id}"),
        )?);
    }
    cars.sort_by(|a, b| a.id.cmp(&b.id));

    Ok(PsaReTopology {
        license,
        vehicle_verified,
        source_files,
        ignored_files,
        architectures,
        nodes,
        cars,
    })
}

fn resolve_buses_dir(root: &str) -> Option<PathBuf> {
    let path = Path::new(root);
    let child = path.join("buses");
    if child.is_dir() {
        return Some(child);
    }
    if path.is_dir()
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "buses")
    {
        return Some(path.to_path_buf());
    }
    None
}

fn topology_path_for(buses_dir: &Path) -> Option<PathBuf> {
    let parent = buses_dir.parent()?;
    Some(parent.join("topology.json"))
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn load_psa_re_buses_from_dir(dir: &Path) -> Result<PsaReBuses> {
    let entries =
        fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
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
            "PSA-RE buses directory has no platform JSON files: {}",
            dir.display()
        )));
    }
    let mut catalog = PsaReBuses {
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
        let frames = parse_psa_re_buses_json(&text, &name)
            .map_err(|e| wrap_context(e, &path.to_string_lossy()))?;
        for frame in &frames {
            *catalog.platforms.entry(frame.platform.clone()).or_insert(0) += 1;
            *catalog
                .platform_buses
                .entry(frame.platform.clone())
                .or_default()
                .entry(frame.bus.clone())
                .or_insert(0) += 1;
            catalog.licenses.insert(frame.license.clone());
        }
        catalog.frames.extend(frames);
    }
    catalog.frames.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.bus.cmp(&b.bus))
            .then_with(|| a.id_value.cmp(&b.id_value))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
    if let Some(topology_path) = topology_path_for(dir) {
        if topology_path.is_file() {
            let text = read_text(&topology_path)?;
            let topology = parse_psa_re_topology_json(&text, "topology.json")
                .map_err(|e| wrap_context(e, &topology_path.to_string_lossy()))?;
            catalog.licenses.insert(topology.license);
            catalog.architectures = topology.architectures;
            catalog.nodes = topology.nodes;
            catalog.cars = topology.cars;
            catalog.topology_present = true;
        }
    }
    Ok(catalog)
}

/// Load generated PSA-RE bus/topology JSON from `root` (either a
/// `psa-re-parsed` directory containing `buses/`, or the `buses/` directory
/// itself; a sibling `topology.json` is loaded when present).
pub fn load_psa_re_buses(root: &str) -> Result<PsaReBuses> {
    let dir = resolve_buses_dir(root).ok_or_else(|| {
        Error::Io(format!(
            "PSA-RE buses JSON directory not found under {root} (run tools/import_psa_re_buses.py first)"
        ))
    })?;
    load_psa_re_buses_from_dir(&dir)
}

/// Like [`load_psa_re_buses`], but returns `Ok(None)` when the generated
/// directory is absent (clean checkout without gitignored `data/`).
pub fn load_psa_re_buses_if_present(root: &str) -> Result<Option<PsaReBuses>> {
    match resolve_buses_dir(root) {
        None => Ok(None),
        Some(dir) => load_psa_re_buses_from_dir(&dir).map(Some),
    }
}

fn id_query_values(input: &str) -> Vec<u32> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        if let Ok(value) = u32::from_str_radix(hex, 16) {
            out.push(value);
        }
        return out;
    }
    if let Ok(value) = u32::from_str_radix(trimmed, 16) {
        out.push(value);
    }
    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        if let Ok(value) = trimmed.parse::<u32>() {
            if !out.contains(&value) {
                out.push(value);
            }
        }
    }
    out
}

impl PsaReBuses {
    /// Number of loaded frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// True when no frames were loaded.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Total number of top-level signals across all frames.
    pub fn signal_count(&self) -> usize {
        self.frames.iter().map(|frame| frame.signals.len()).sum()
    }

    /// Number of distinct platform/bus pairs.
    pub fn bus_count(&self) -> usize {
        self.platform_buses.values().map(BTreeMap::len).sum()
    }

    /// Number of distinct architecture families (e.g. `AEE2010`).
    pub fn architecture_family_count(&self) -> usize {
        self.architectures
            .iter()
            .map(|variant| variant.architecture.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// All frames in deterministic platform/bus/id/name order.
    pub fn frames(&self) -> &[PsaReFrame] {
        &self.frames
    }

    /// Platform -> frame count map.
    pub fn platform_counts(&self) -> &BTreeMap<String, usize> {
        &self.platforms
    }

    /// Frames of one platform (case-insensitive).
    pub fn frames_for_platform(&self, platform: &str) -> Vec<&PsaReFrame> {
        let wanted = platform.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.frames
            .iter()
            .filter(|frame| frame.platform.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Frames of one bus (`network.bus`, case-insensitive), optionally
    /// restricted to a platform.
    pub fn frames_for_bus(&self, bus: &str, platform: Option<&str>) -> Vec<&PsaReFrame> {
        let wanted_bus = bus.trim();
        let wanted_platform = platform.map(str::trim).filter(|s| !s.is_empty());
        if wanted_bus.is_empty() {
            return Vec::new();
        }
        self.frames
            .iter()
            .filter(|frame| {
                frame.bus.eq_ignore_ascii_case(wanted_bus)
                    && wanted_platform.is_none_or(|p| frame.platform.eq_ignore_ascii_case(p))
            })
            .collect()
    }

    /// Lookup frames by numeric CAN/VAN/LIN id.  Accepts `0x10C`, `10C`, or
    /// decimal (`268`); the optional platform filter is case-insensitive.
    pub fn lookup_by_id(&self, id: &str, platform: Option<&str>) -> Vec<&PsaReFrame> {
        let candidates = id_query_values(id);
        if candidates.is_empty() {
            return Vec::new();
        }
        let wanted_platform = platform.map(str::trim).filter(|s| !s.is_empty());
        self.frames
            .iter()
            .filter(|frame| {
                candidates.contains(&frame.id_value)
                    && wanted_platform.is_none_or(|p| frame.platform.eq_ignore_ascii_case(p))
            })
            .collect()
    }

    /// Lookup frames by exact name (case-insensitive).
    pub fn lookup_frame_name(&self, name: &str) -> Vec<&PsaReFrame> {
        let wanted = name.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.frames
            .iter()
            .filter(|frame| frame.name.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Search frames by frame-name substring (case-insensitive).
    pub fn search_name(&self, query: &str) -> Vec<&PsaReFrame> {
        let wanted = query.trim().to_lowercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.frames
            .iter()
            .filter(|frame| frame.name.to_lowercase().contains(&wanted))
            .collect()
    }

    /// Alias of [`PsaReBuses::search_name`] for frame-name searches.
    pub fn search_frames(&self, query: &str) -> Vec<&PsaReFrame> {
        self.search_name(query)
    }

    /// Search signals by signal-name substring (case-insensitive), returning
    /// `(frame, signal)` pairs in deterministic frame/signal order.
    pub fn search_signals(&self, query: &str) -> Vec<(&PsaReFrame, &PsaReSignal)> {
        let wanted = query.trim().to_lowercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for frame in &self.frames {
            for signal in &frame.signals {
                if signal.name.to_lowercase().contains(&wanted) {
                    out.push((frame, signal));
                }
            }
        }
        out
    }

    /// Lookup one architecture variant by family and variant names.
    pub fn architecture_variant(
        &self,
        architecture: &str,
        variant: &str,
    ) -> Option<&PsaReArchitectureVariant> {
        let arch = architecture.trim();
        let var = variant.trim();
        if arch.is_empty() || var.is_empty() {
            return None;
        }
        self.architectures.iter().find(|item| {
            item.architecture.eq_ignore_ascii_case(arch) && item.variant.eq_ignore_ascii_case(var)
        })
    }

    /// Lookup nodes by acronym or alternate acronym, optionally restricted
    /// to a platform (`ARCH.variant`, case-insensitive).
    pub fn lookup_node(&self, node: &str, platform: Option<&str>) -> Vec<&PsaReNode> {
        let wanted = node.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let wanted_platform = platform.map(str::trim).filter(|s| !s.is_empty());
        self.nodes
            .iter()
            .filter(|item| {
                (item.node.eq_ignore_ascii_case(wanted) || item.has_alt(wanted))
                    && wanted_platform.is_none_or(|p| item.platform.eq_ignore_ascii_case(p))
            })
            .collect()
    }

    /// Lookup cars by project id, project code (e.g. `A08`), or commercial
    /// name substring (case-insensitive).
    pub fn lookup_car(&self, query: &str) -> Vec<&PsaReCar> {
        let wanted = query.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.cars
            .iter()
            .filter(|car| {
                car.id.eq_ignore_ascii_case(wanted)
                    || car
                        .codes
                        .keys()
                        .any(|code| code.eq_ignore_ascii_case(wanted))
                    || car
                        .names
                        .iter()
                        .any(|name| name.to_lowercase().contains(&wanted.to_lowercase()))
                    || car.has_code_name(wanted)
            })
            .collect()
    }

    /// Deterministic summary JSON (counts, platforms, types, topology, provenance).
    pub fn summary_json(&self) -> Json {
        let platforms = Json::Object(
            self.platforms
                .iter()
                .map(|(platform, count)| (platform.clone(), Json::Number(*count as f64)))
                .collect(),
        );
        let mut type_counts: BTreeMap<String, usize> = BTreeMap::new();
        for frame in &self.frames {
            *type_counts.entry(frame.frame_type.clone()).or_insert(0) += 1;
        }
        let types = Json::Object(
            type_counts
                .into_iter()
                .map(|(name, count)| (name, Json::Number(count as f64)))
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
            !self.frames.is_empty() && self.frames.iter().all(|f| f.vehicle_verified);
        Json::Object(vec![
            ("schema".into(), Json::String(PSA_RE_BUSES_SCHEMA.into())),
            (
                "topology_schema".into(),
                Json::String(PSA_RE_TOPOLOGY_SCHEMA.into()),
            ),
            ("source".into(), Json::String(PSA_RE_SOURCE.into())),
            ("license".into(), license),
            ("licenses".into(), licenses),
            ("files".into(), Json::Number(self.file_count as f64)),
            ("frames".into(), Json::Number(self.frames.len() as f64)),
            ("signals".into(), Json::Number(self.signal_count() as f64)),
            (
                "platform_count".into(),
                Json::Number(self.platforms.len() as f64),
            ),
            ("platforms".into(), platforms),
            ("buses".into(), Json::Number(self.bus_count() as f64)),
            ("types".into(), types),
            (
                "architectures".into(),
                Json::Number(self.architecture_family_count() as f64),
            ),
            (
                "architecture_variants".into(),
                Json::Number(self.architectures.len() as f64),
            ),
            ("nodes".into(), Json::Number(self.nodes.len() as f64)),
            ("cars".into(), Json::Number(self.cars.len() as f64)),
            ("topology_present".into(), Json::Bool(self.topology_present)),
            ("vehicle_verified".into(), Json::Bool(vehicle_verified)),
            ("read_only".into(), Json::Bool(true)),
        ])
    }
}

/// Helper for summary JSON tests / callers: stringify the catalog summary.
pub fn summary_json_string(catalog: &PsaReBuses) -> String {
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
            "openlaunch-psa-re-buses-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("buses")).unwrap();
        root
    }

    const FIXTURE_PLATFORM_JSON: &str = r#"{
      "schema": "openlaunch.psa_re_buses_import.v1",
      "source": "prototux/PSA-RE",
      "license": "Apache-2.0",
      "vehicle_verified": false,
      "read_only": true,
      "platform": "TEST.full",
      "counts": {"files": 3, "buses": 2, "frames": 3, "signals": 3,
                 "frame_alternatives": 1, "signal_alternatives": 1,
                 "malformed_files": 0, "malformed_lines": 0},
      "source_files": ["TEST.full/HS.IS/10C.yml"],
      "malformed": {"files": 0, "lines": 0, "samples": []},
      "frames": [
        {
          "platform": "TEST.full", "bus": "HS.IS",
          "source_file": "TEST.full/HS.IS/10C.yml",
          "license": "Apache-2.0", "vehicle_verified": false,
          "id": "0x10C", "name": "GAS_ECU_VERSION", "type": "can",
          "length": 8, "periodicity": ["trigger"],
          "senders": ["CGPL", "GAS"], "receivers": ["BSI"],
          "comment": {"en": "Fixture frame comment"},
          "observations": {"en": "Sent once at start-up"},
          "signals": {
            "SYSTEM_VERSION": {
              "bits": "1.7-1.0", "type": "uint", "min": 0, "max": 255,
              "comment": {"en": "System version."},
              "values": {
                "0x00": {"unused": true},
                "0x01": {"en": "Version one", "fr": "Version un"}
              }
            },
            "MODE": {
              "bits": "2.7", "type": "enum", "mux_selector": true,
              "mux": {"selector": "SYSTEM_VERSION", "values": [1]},
              "invalid": 255, "default": 0, "byte_order": "little_endian",
              "values": {"0x00": {"en": "Off"}, "0x01": {"en": "On"}}
            },
            "SPEED": {
              "bits": "3.7-4.0", "type": "uint", "factor": 0.01,
              "units": "km/h", "invalid": [0, 65535],
              "alternatives": [
                {"note": {"en": "Also seen at other bits"}, "bits": "2.2-2.0"}
              ]
            }
          },
          "alternatives": [
            {"note": {"en": "Also seen with 1000ms"},
             "periodicity": ["1000ms", "trigger"]}
          ]
        },
        {
          "platform": "TEST.full", "bus": "HS.IS",
          "source_file": "TEST.full/HS.IS/647.yml",
          "license": "Apache-2.0", "vehicle_verified": false,
          "id": "0x647", "name": "DIAG_RESPONSE", "type": "can-tp",
          "periodicity": ["request"], "senders": ["BSI"],
          "isotp": {"flow_control_id": "0x657", "addressing": "normal"},
          "signals": {
            "DIAGNOSTIC_DATA": {"bits": "1.7-n", "type": "bytes"}
          }
        },
        {
          "platform": "TEST.full", "bus": "VAN.CAR",
          "source_file": "TEST.full/VAN.CAR/460.yml",
          "license": "Apache-2.0", "vehicle_verified": false,
          "id": "0x460", "name": "ADDITIVE_SYSTEM_VEHICLE_INFO", "type": "van",
          "length": 7, "periodicity": ["100ms", "trigger"],
          "senders": ["BSI"], "receivers": ["ADDGO"],
          "van": {"access": "write", "ack": true, "rtr": false,
                  "reply": "none", "requested_by": ["BSI"]},
          "signals": {
            "VEHICLE_SPEED": {
              "bits": "3.7-4.0", "type": "uint", "factor": 0.01,
              "min": 0, "max": 655.34, "units": "km/h",
              "invalid": 65535, "default": 0,
              "comment": {"en": "Vehicle speed"}
            }
          }
        }
      ]
    }"#;

    const FIXTURE_TOPOLOGY_JSON: &str = r#"{
      "schema": "openlaunch.psa_re_topology_import.v1",
      "source": "prototux/PSA-RE",
      "source_root": ".",
      "license": "Apache-2.0",
      "vehicle_verified": false,
      "read_only": true,
      "counts": {},
      "malformed": {"files": 0, "lines": 0, "samples": []},
      "source_files": ["architectures.yml", "cars/T0.yml", "nodes/TEST.full.yml"],
      "ignored_files": [],
      "architectures": {
        "TEST": {
          "full": {
            "comment": {"en": "Fixture architecture"},
            "years": "2004-2012",
            "status": "partial",
            "protocols": ["CAN", "CAN-TP"],
            "networks": {
              "HS": {
                "IS": {
                  "protocol": "CAN",
                  "bitrate": 500,
                  "display_name": {"en": "Inter-systems"}
                }
              }
            }
          },
          "ev": {
            "parent": "full",
            "comment": {"en": "Evolution fixture"},
            "status": "partial"
          }
        }
      },
      "nodes": {
        "TEST.full": {
          "BSI": {
            "platform": "TEST.full",
            "bus": ["HS.IS", "VAN.CAR"],
            "id": {"HS": "0x12"},
            "alt": ["VSM", "BCM"],
            "name": {"en": "Body control module"},
            "comment": {"en": "Central body computer"},
            "diag": {"request_id": "0x752", "response_id": "0x652"},
            "released": true
          },
          "ABS": {
            "platform": "TEST.full",
            "bus": ["HS.IS"],
            "name": {"en": "ABS/ESP brake control unit"}
          }
        }
      },
      "cars": {
        "T0": {
          "id": "T0",
          "source_file": "cars/T0.yml",
          "codes": {"T0": "peugeot fixture", "T1": ["citroen fixture", "ds fixture"]},
          "brand": ["peugeot"],
          "platform": "PF1",
          "years": "2005-2009",
          "comment": {"en": "Fixture car"},
          "versions": {
            "van": {
              "architecture": "TEST.full",
              "years": "2005-2006",
              "codes": ["T0"],
              "nodes": {"HS": ["BSI", "ABS"]},
              "optional_nodes": ["ABS"],
              "buses": ["HS.IS"],
              "ecu_models": {"BSI": ["BSI", "BSI_UDS"]},
              "comment": {"en": "Fixture variant"}
            }
          }
        }
      }
    }"#;

    #[test]
    fn synthetic_fixture_roundtrip_and_lookups() {
        let root = temp_root("fixture");
        fs::write(root.join("buses/TEST.full.json"), FIXTURE_PLATFORM_JSON).unwrap();
        fs::write(root.join("topology.json"), FIXTURE_TOPOLOGY_JSON).unwrap();
        let root_str = root.to_str().unwrap();

        let missing = root.join("does-not-exist");
        assert!(load_psa_re_buses_if_present(missing.to_str().unwrap())
            .unwrap()
            .is_none());
        assert!(load_psa_re_buses(missing.to_str().unwrap()).is_err());

        let parsed = parse_psa_re_buses_json(FIXTURE_PLATFORM_JSON, "TEST.full.json").unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].id, "0x10C");
        assert_eq!(parsed[0].id_value, 0x10C);
        assert!(parse_psa_re_buses_json(
            &FIXTURE_PLATFORM_JSON.replace("openlaunch.psa_re_buses_import.v1", "bad"),
            "TEST.full.json"
        )
        .is_err());

        let catalog = load_psa_re_buses(root_str).unwrap();
        assert!(catalog.topology_present);
        assert_eq!(catalog.file_count, 1);
        assert_eq!(catalog.len(), 3);
        assert!(!catalog.is_empty());
        assert_eq!(catalog.signal_count(), 5);
        assert_eq!(catalog.bus_count(), 2);
        assert_eq!(catalog.platforms.get("TEST.full"), Some(&3));
        assert_eq!(catalog.architecture_family_count(), 1);
        assert_eq!(catalog.licenses.len(), 1);
        assert!(catalog.licenses.contains("Apache-2.0"));

        let frame = &catalog.lookup_by_id("0x10C", Some("TEST.full"))[0];
        assert_eq!(frame.name, "GAS_ECU_VERSION");
        assert_eq!(frame.bus, "HS.IS");
        assert_eq!(frame.frame_type, "can");
        assert_eq!(frame.length, Some(8));
        assert_eq!(frame.periodicity, vec!["trigger"]);
        assert_eq!(frame.senders, vec!["CGPL", "GAS"]);
        assert_eq!(frame.receivers, vec!["BSI"]);
        assert_eq!(frame.signals.len(), 3);
        assert_eq!(frame.signal("SYSTEM_VERSION").unwrap().bits, "1.7-1.0");
        let version = frame.signal("SYSTEM_VERSION").unwrap();
        assert_eq!(version.min, Some(0.0));
        assert_eq!(version.max, Some(255.0));
        assert_eq!(version.comment_en(), Some("System version."));
        assert!(version.values["0x00"].is_unused());
        assert_eq!(version.values["0x01"].english(), Some("Version one"));
        let mode = frame.signal("MODE").unwrap();
        assert!(mode.mux_selector);
        assert_eq!(mode.mux.as_ref().unwrap().selector, "SYSTEM_VERSION");
        assert_eq!(mode.mux.as_ref().unwrap().values, vec![1]);
        assert_eq!(mode.invalid, Some(PsaReInvalid::Single(255)));
        assert_eq!(mode.byte_order.as_deref(), Some("little_endian"));
        let speed = frame.signal("SPEED").unwrap();
        assert_eq!(speed.factor, Some(0.01));
        assert_eq!(speed.units.as_deref(), Some("km/h"));
        assert_eq!(speed.invalid, Some(PsaReInvalid::List(vec![0, 65535])));
        assert_eq!(speed.alternatives.len(), 1);
        assert_eq!(speed.alternatives[0].bits.as_deref(), Some("2.2-2.0"));
        assert_eq!(frame.alternatives.len(), 1);
        assert_eq!(frame.alternatives[0].periodicity, vec!["1000ms", "trigger"]);
        assert_eq!(frame.comment_en(), Some("Fixture frame comment"));

        let isotp = &catalog.lookup_by_id("0x647", Some("TEST.full"))[0];
        assert_eq!(isotp.frame_type, "can-tp");
        assert_eq!(isotp.length, None);
        assert_eq!(
            isotp.isotp.as_ref().unwrap().flow_control_id.as_deref(),
            Some("0x657")
        );
        assert_eq!(isotp.signals[0].bits, "1.7-n");

        let van = catalog.lookup_by_id("0x460", None);
        assert_eq!(van.len(), 1);
        assert_eq!(van[0].name, "ADDITIVE_SYSTEM_VEHICLE_INFO");
        assert_eq!(van[0].van.as_ref().unwrap().ack, Some(true));
        assert_eq!(van[0].van.as_ref().unwrap().requested_by, vec!["BSI"]);
        assert_eq!(catalog.lookup_by_id("0x460", Some("OTHER")).len(), 0);
        assert_eq!(catalog.lookup_by_id("460", None).len(), 1);
        assert_eq!(catalog.lookup_by_id("not-an-id", None).len(), 0);
        assert_eq!(catalog.lookup_frame_name("gas_ecu_version").len(), 1);
        assert_eq!(catalog.search_name("ADDITIVE").len(), 1);
        assert_eq!(catalog.search_frames("GAS_ECU").len(), 1);
        let signal_hits = catalog.search_signals("vehicle_speed");
        assert_eq!(signal_hits.len(), 1);
        assert_eq!(signal_hits[0].0.name, "ADDITIVE_SYSTEM_VEHICLE_INFO");
        assert_eq!(signal_hits[0].1.name, "VEHICLE_SPEED");
        assert!(catalog.search_signals("").is_empty());
        assert_eq!(catalog.frames_for_platform("TEST.full").len(), 3);
        assert_eq!(catalog.frames_for_bus("HS.IS", None).len(), 2);
        assert_eq!(
            catalog.frames_for_bus("van.car", Some("TEST.full")).len(),
            1
        );

        let variant = catalog.architecture_variant("TEST", "ev").unwrap();
        assert_eq!(variant.id(), "TEST.ev");
        assert_eq!(variant.parent.as_deref(), Some("full"));
        assert_eq!(variant.comment_en(), Some("Evolution fixture"));
        let full = catalog.architecture_variant("test", "full").unwrap();
        assert_eq!(full.years.as_deref(), Some("2004-2012"));
        assert_eq!(full.networks["HS"]["IS"].protocol, "CAN");
        assert_eq!(full.networks["HS"]["IS"].bitrate, Some(500.0));

        let bsi = catalog.lookup_node("BSI", Some("TEST.full"));
        assert_eq!(bsi.len(), 1);
        assert_eq!(bsi[0].name_en(), Some("Body control module"));
        assert_eq!(bsi[0].buses, vec!["HS.IS", "VAN.CAR"]);
        assert_eq!(bsi[0].ids.get("HS").map(String::as_str), Some("0x12"));
        assert_eq!(bsi[0].alt, vec!["VSM", "BCM"]);
        assert!(bsi[0].has_alt("vsm"));
        assert_eq!(
            bsi[0].diag.as_ref().unwrap().request_id.as_deref(),
            Some("0x752")
        );
        assert_eq!(bsi[0].released, Some(true));
        assert_eq!(catalog.lookup_node("VSM", None).len(), 1);
        assert_eq!(catalog.lookup_node("ABS", Some("OTHER")).len(), 0);

        let car = catalog.lookup_car("T0")[0];
        assert_eq!(car.id, "T0");
        assert_eq!(car.codes["T0"], vec!["peugeot fixture"]);
        assert_eq!(car.codes["T1"], vec!["citroen fixture", "ds fixture"]);
        assert_eq!(car.brands, vec!["peugeot"]);
        assert_eq!(car.platform.as_deref(), Some("PF1"));
        assert_eq!(car.years.as_deref(), Some("2005-2009"));
        let version = &car.versions["van"];
        assert_eq!(version.architecture.as_deref(), Some("TEST.full"));
        assert_eq!(version.nodes["HS"], vec!["BSI", "ABS"]);
        assert_eq!(version.optional_nodes, vec!["ABS"]);
        assert_eq!(version.buses, vec!["HS.IS"]);
        assert_eq!(version.ecu_models["BSI"], vec!["BSI", "BSI_UDS"]);
        assert_eq!(catalog.lookup_car("T1").len(), 1);
        assert_eq!(catalog.lookup_car("citroen fixture")[0].id, "T0");
        assert_eq!(catalog.lookup_car("nsa").len(), 0);

        let summary = catalog.summary_json();
        assert_eq!(
            summary.get("schema").and_then(Json::as_str),
            Some(PSA_RE_BUSES_SCHEMA)
        );
        assert_eq!(
            summary.get("topology_schema").and_then(Json::as_str),
            Some(PSA_RE_TOPOLOGY_SCHEMA)
        );
        assert_eq!(
            summary.get("license").and_then(Json::as_str),
            Some("Apache-2.0")
        );
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("frames").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("signals").and_then(Json::as_u32), Some(5));
        assert_eq!(
            summary.get("platform_count").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(summary.get("buses").and_then(Json::as_u32), Some(2));
        assert_eq!(
            summary
                .get("platforms")
                .and_then(|p| p.get("TEST.full"))
                .and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            summary
                .get("types")
                .and_then(|t| t.get("can"))
                .and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            summary
                .get("types")
                .and_then(|t| t.get("can-tp"))
                .and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            summary
                .get("types")
                .and_then(|t| t.get("van"))
                .and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(summary.get("architectures").and_then(Json::as_u32), Some(1));
        assert_eq!(
            summary.get("architecture_variants").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(summary.get("nodes").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("cars").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("topology_present"), Some(&Json::Bool(true)));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(summary.get("read_only"), Some(&Json::Bool(true)));
        let text = summary_json_string(&catalog);
        assert!(text.contains("\"frames\":3"));
        assert!(text.contains("\"license\":\"Apache-2.0\""));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn real_data_smoke_2943_frames_675_nodes_118_cars() {
        let mut found = None;
        for base in [
            "../../data/stellantis/psa-re-parsed",
            "data/stellantis/psa-re-parsed",
            "../data/stellantis/psa-re-parsed",
            "../../../data/stellantis/psa-re-parsed",
        ] {
            if let Some(catalog) = load_psa_re_buses_if_present(base)
                .unwrap_or_else(|e| panic!("load generated PSA-RE bus JSON under {base}: {e}"))
            {
                found = Some((base, catalog));
                break;
            }
        }
        let Some((base, catalog)) = found else {
            return;
        };
        assert_eq!(catalog.file_count, 11);
        assert_eq!(catalog.len(), 2943);
        assert_eq!(catalog.signal_count(), 27664);
        assert_eq!(catalog.bus_count(), 55);
        assert_eq!(catalog.platforms.len(), 11);
        assert_eq!(catalog.platforms.get("AEE2010.full"), Some(&1629));
        assert_eq!(catalog.platforms.get("AEE2010.hybrid"), Some(&102));
        assert_eq!(catalog.platforms.get("AEE2004.ev"), Some(&211));
        assert_eq!(catalog.licenses.len(), 1);
        assert!(catalog.licenses.contains("Apache-2.0"));
        assert!(catalog.frames.iter().all(|frame| !frame.vehicle_verified));
        assert!(catalog
            .frames
            .iter()
            .all(|frame| frame.license == "Apache-2.0"));

        // 0x10C GAS_ECU_VERSION (one of several 0x10C frames).
        let hits = catalog.lookup_by_id("0x10C", Some("AEE2010.full"));
        assert_eq!(hits.len(), 4);
        let gas = hits
            .iter()
            .find(|frame| frame.name == "GAS_ECU_VERSION")
            .expect("AEE2010.full 0x10C GAS_ECU_VERSION");
        assert_eq!(gas.bus, "HS.IS");
        assert_eq!(
            gas.source_file,
            "AEE2010.full/HS.IS/10C_GAS_ECU_VERSION.yml"
        );
        assert_eq!(gas.frame_type, "can");
        assert_eq!(gas.length, Some(8));
        assert_eq!(gas.periodicity, vec!["trigger"]);
        assert_eq!(gas.senders, vec!["CGPL", "GAS"]);
        assert_eq!(gas.signals.len(), 8);
        let system_version = gas.signal("SYSTEM_VERSION").unwrap();
        assert_eq!(system_version.bits, "1.7-1.0");
        assert_eq!(system_version.signal_type.as_deref(), Some("uint"));
        assert_eq!(system_version.min, Some(0.0));
        assert_eq!(system_version.max, Some(255.0));
        assert_eq!(system_version.comment_en(), Some("System version."));
        assert_eq!(
            catalog.lookup_by_id("0x10C", None).len(),
            6,
            "all platforms 0x10C frames"
        );

        // AEE2010.hybrid/HS.HCU/226.yml HCU2_DYNAMIC_DATA_2.
        let hcu_frames = catalog.frames_for_platform("AEE2010.hybrid");
        assert_eq!(hcu_frames.len(), 102);
        let hcu = catalog
            .lookup_by_id("0x226", Some("AEE2010.hybrid"))
            .into_iter()
            .find(|frame| frame.name == "HCU2_DYNAMIC_DATA_2")
            .expect("HCU2_DYNAMIC_DATA_2");
        assert_eq!(hcu.bus, "HS.HCU");
        assert_eq!(hcu.source_file, "AEE2010.hybrid/HS.HCU/226.yml");
        assert_eq!(hcu.frame_type, "can");
        assert_eq!(hcu.length, Some(8));
        assert_eq!(hcu.periodicity, vec!["10ms"]);
        assert_eq!(hcu.senders, vec!["HCU2"]);
        assert_eq!(hcu.receivers, vec!["HCU1"]);
        assert_eq!(hcu.signals.len(), 8);
        assert_eq!(hcu.signal("FRAME_CHECKSUM").unwrap().bits, "1.7-1.4");
        let inv = hcu.signal("INVERTER_DC_LINK_VOLTAGE").unwrap();
        assert_eq!(inv.bits, "2.7-3.0");
        assert_eq!(inv.factor, Some(0.0078125));
        assert_eq!(inv.min, Some(0.0));
        assert_eq!(inv.max, Some(500.0));
        assert_eq!(inv.units.as_deref(), Some("V"));
        assert_eq!(inv.invalid, Some(PsaReInvalid::Single(0xFFFF)));
        assert_eq!(inv.default, Some(0));
        let emergency = hcu.signal("EDTS_STANDBY_REQUEST_EMERGENCY").unwrap();
        assert_eq!(emergency.bits, "8.4");
        assert_eq!(emergency.signal_type.as_deref(), Some("bool"));
        assert_eq!(emergency.values.len(), 2);
        assert_eq!(emergency.values["0x00"].english(), Some("No request"));
        assert_eq!(emergency.values["0x01"].english(), Some("Requested"));
        let torque = hcu.signal("FRONT_EMOTOR_MAX_TORQUE_AN0").unwrap();
        assert_eq!(torque.bits, "4.7-5.3");
        assert_eq!(torque.factor, Some(0.0625));
        assert_eq!(torque.units.as_deref(), Some("Nm"));
        assert_eq!(torque.invalid, Some(PsaReInvalid::Single(0x1FFF)));

        let signal_hits = catalog.search_signals("HCU2_DYNAMIC");
        assert!(signal_hits.is_empty(), "frame names are not signal names");
        let inv_hits = catalog.search_signals("INVERTER_DC_LINK_VOLTAGE");
        assert!(inv_hits.iter().any(|(frame, signal)| {
            frame.platform == "AEE2010.hybrid"
                && frame.name == "HCU2_DYNAMIC_DATA_2"
                && signal.name == "INVERTER_DC_LINK_VOLTAGE"
        }));
        assert!(catalog.search_name("HCU2_DYNAMIC").iter().any(|frame| {
            frame.platform == "AEE2010.hybrid" && frame.name == "HCU2_DYNAMIC_DATA_2"
        }));

        // Topology: architectures, nodes, cars.
        assert!(catalog.topology_present);
        assert_eq!(catalog.architecture_family_count(), 7);
        assert_eq!(catalog.architectures.len(), 16);
        assert_eq!(catalog.nodes.len(), 675);
        assert_eq!(catalog.cars.len(), 118);
        let ev = catalog.architecture_variant("AEE2004", "ev").unwrap();
        assert_eq!(ev.parent.as_deref(), Some("full"));
        assert_eq!(ev.status.as_deref(), Some("partial"));
        assert!(ev.comment_en().is_some());
        let hybrid = catalog.architecture_variant("AEE2010", "hybrid").unwrap();
        assert_eq!(hybrid.parent.as_deref(), Some("full"));
        assert!(catalog.architecture_variant("AEE2010", "missing").is_none());

        let bsi = catalog.lookup_node("BSI", Some("AEE2010.hybrid"));
        assert_eq!(bsi.len(), 1);
        assert_eq!(bsi[0].name_en(), Some("Body control module / main gateway"));
        assert_eq!(bsi[0].buses, vec!["HS.HS1", "HS.HS2", "HS.IS", "HS.LAS"]);
        assert_eq!(bsi[0].ids.get("HS").map(String::as_str), Some("0x12"));
        assert_eq!(bsi[0].alt, vec!["VSM", "BCM", "BCCM", "BVCU"]);
        let bsi_diag = bsi[0].diag.as_ref().unwrap();
        assert_eq!(bsi_diag.request_id.as_deref(), Some("0x752"));
        assert_eq!(bsi_diag.response_id.as_deref(), Some("0x652"));
        assert!(!catalog.lookup_node("BSI", None).is_empty());

        let a0 = catalog.lookup_car("A0");
        assert_eq!(a0.len(), 1);
        let car = a0[0];
        assert_eq!(car.brands, vec!["peugeot"]);
        assert_eq!(car.platform.as_deref(), Some("PF1"));
        assert_eq!(car.years.as_deref(), Some("2005-2009"));
        assert_eq!(car.codes["A08"], vec!["peugeot 1007"]);
        assert_eq!(
            car.versions["van"].architecture.as_deref(),
            Some("AEE2001.full")
        );
        assert_eq!(
            car.versions["can"].architecture.as_deref(),
            Some("AEE2004.full")
        );
        assert_eq!(catalog.lookup_car("A08").len(), 1);
        assert_eq!(catalog.lookup_car("peugeot 1007").len(), 1);
        assert!(catalog.lookup_car("no-such-car").is_empty());

        let summary = catalog.summary_json();
        assert_eq!(
            summary.get("schema").and_then(Json::as_str),
            Some(PSA_RE_BUSES_SCHEMA)
        );
        assert_eq!(
            summary.get("license").and_then(Json::as_str),
            Some("Apache-2.0")
        );
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(11));
        assert_eq!(summary.get("frames").and_then(Json::as_u32), Some(2943));
        assert_eq!(summary.get("signals").and_then(Json::as_u32), Some(27664));
        assert_eq!(
            summary.get("platform_count").and_then(Json::as_u32),
            Some(11)
        );
        assert_eq!(summary.get("buses").and_then(Json::as_u32), Some(55));
        let types = summary.get("types").unwrap();
        assert_eq!(types.get("can").and_then(Json::as_u32), Some(2535));
        assert_eq!(types.get("can-tp").and_then(Json::as_u32), Some(219));
        assert_eq!(types.get("van").and_then(Json::as_u32), Some(105));
        assert_eq!(types.get("lin").and_then(Json::as_u32), Some(84));
        assert_eq!(summary.get("architectures").and_then(Json::as_u32), Some(7));
        assert_eq!(
            summary.get("architecture_variants").and_then(Json::as_u32),
            Some(16)
        );
        assert_eq!(summary.get("nodes").and_then(Json::as_u32), Some(675));
        assert_eq!(summary.get("cars").and_then(Json::as_u32), Some(118));
        assert_eq!(summary.get("topology_present"), Some(&Json::Bool(true)));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(summary.get("read_only"), Some(&Json::Bool(true)));
        eprintln!(
            "psa_re_buses real smoke ({base}): files={} frames={} signals={} platforms={} buses={} nodes={} cars={}",
            catalog.file_count,
            catalog.len(),
            catalog.signal_count(),
            catalog.platforms.len(),
            catalog.bus_count(),
            catalog.nodes.len(),
            catalog.cars.len()
        );
    }
}
