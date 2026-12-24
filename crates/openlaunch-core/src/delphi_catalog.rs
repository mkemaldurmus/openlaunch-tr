//! Delphi-OBD catalogue parser, provenance metadata and VIN/WMI lookup.
//!
//! Reads the local `data/global/erdesigns-delphi-obd/catalogs/` corpus:
//!
//! * OEM v2 brand catalogues (`<brand>.json`, `agricultural/`, `marine/`,
//!   `motorcycle/`, `powersports/`) — 81 brand catalogues with 75,442 own
//!   entries (`ecus`, `dids`, `routines`, `coding_blocks`, `adaptations`,
//!   `actuator_tests`, `live_pids`, `dtc_extended_data`).
//! * DTC starter catalogues (`dtc-<oem>.json`) — 47 catalogues / 12,864 DTCs.
//! * VIN tables (`vin/wmi.json` — 914 WMI/prefix entries; `vin/vds-rules.json`
//!   — 24,158 vPIC VDS schemas / 398,670 patterns).
//! * EV battery decoders (`ev-battery/*.json` — 21 vendor files / 344 UDS
//!   fields, plus 2 phase-1 and 2 passive-CAN fields).
//!
//! ## Provenance rule
//!
//! Every imported entry keeps its raw `verified` boolean exactly as stored.
//! Missing or `false` stays `false`; this module never infers `true` from a
//! source name, a decoder or a third-party catalogue. In the local corpus all
//! 75,442 OEM brand entries are unverified (`verified: false` or absent) and
//! 528 of the 12,864 DTCs (all in `dtc-iso-15031.json`) are the only entries
//! carrying `verified: true`. `vin/wmi.json` has no per-entry flag and its
//! header says the entries are unverified against NHTSA vPIC, so every WMI
//! entry is exposed as `verified: false`.
//!
//! ## Upstream attribution / licences
//!
//! [`attributions_for`] recognises the upstream sources documented in
//! `catalogs/SOURCES.md`:
//!
//! * [`LICENSE_OBDB`] — OBDb signalsets, CC BY-SA 4.0
//! * [`LICENSE_PYTHON_OBD`] — python-OBD GPL-2.0-or-later tables
//! * [`LICENSE_WAL33D`] — Wal33D/dtc-database MIT DTC text
//! * [`LICENSE_VININFO`] — idlesign/vininfo BSD-3-Clause WMI additions
//!
//! Raw entry sources (or the catalogue `default_source` when an entry omits
//! `source`) are preserved alongside the recognised licence strings.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// OBDb signalsets / tables, CC BY-SA 4.0.
pub const LICENSE_OBDB: &str = "OBDb CC BY-SA 4.0";
/// python-OBD tables, GPL-2.0-or-later.
pub const LICENSE_PYTHON_OBD: &str = "python-OBD (GPL-2.0-or-later)";
/// Wal33D/dtc-database DTC text, MIT.
pub const LICENSE_WAL33D: &str = "Wal33D/dtc-database (MIT)";
/// idlesign/vininfo WMI additions, BSD-3-Clause.
pub const LICENSE_VININFO: &str = "vininfo (BSD-3-Clause)";

const LICENSE_ORDER: [&str; 4] = [
    LICENSE_OBDB,
    LICENSE_PYTHON_OBD,
    LICENSE_WAL33D,
    LICENSE_VININFO,
];

/// Recognise upstream attribution/licence strings mentioned in a raw source
/// text, header description or source URL. Order is fixed by [`LICENSE_ORDER`].
pub fn attributions_for(text: &str) -> Vec<&'static str> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    if lower.contains("obdb") {
        out.push(LICENSE_OBDB);
    }
    if lower.contains("python-obd") || lower.contains("python_obd") {
        out.push(LICENSE_PYTHON_OBD);
    }
    if lower.contains("wal33d") {
        out.push(LICENSE_WAL33D);
    }
    if lower.contains("vininfo") {
        out.push(LICENSE_VININFO);
    }
    out
}

fn add_licenses(target: &mut Vec<&'static str>, from: &[&'static str]) {
    for licence in from {
        if !target.contains(licence) {
            target.push(*licence);
        }
    }
}

fn ordered_licenses(licenses: &[&'static str]) -> Vec<&'static str> {
    LICENSE_ORDER
        .iter()
        .copied()
        .filter(|licence| licenses.contains(licence))
        .collect()
}

fn licenses_json(licenses: &[&'static str]) -> Json {
    Json::Array(
        ordered_licenses(licenses)
            .into_iter()
            .map(|licence| Json::String(licence.to_string()))
            .collect(),
    )
}

fn strings_json(items: &[String]) -> Json {
    Json::Array(items.iter().cloned().map(Json::String).collect())
}

fn opt_string_json(value: &Option<String>) -> Json {
    match value {
        Some(text) => Json::String(text.clone()),
        None => Json::Null,
    }
}

fn num_json(value: usize) -> Json {
    Json::Number(value as f64)
}

/// Provenance attached to one parsed catalogue entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiProvenance {
    /// Effective raw source: the entry's `source`, or the file's
    /// `default_source` / header description when the entry has none.
    pub source: String,
    /// Upstream attribution/licence strings recognised in `source`.
    pub licenses: Vec<&'static str>,
    /// Raw `verified` boolean as stored. Absent/false stays false.
    pub verified: bool,
}

impl DelphiProvenance {
    fn new(source: &str, verified: bool) -> Self {
        DelphiProvenance {
            source: source.trim().to_string(),
            licenses: attributions_for(source),
            verified,
        }
    }

    /// JSON form used by search result helpers.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("licenses".into(), licenses_json(&self.licenses)),
            ("verified".into(), Json::Bool(self.verified)),
        ])
    }
}

fn err(path: &str, msg: &str) -> Error {
    Error::Protocol(format!("{path}: {msg}"))
}

fn read_text(path: &str) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::Io(format!("{path}: {e}")))
}

fn parse_json_text(path: &str, text: &str) -> Result<Json> {
    json::parse(text).map_err(|e| Error::Protocol(format!("{path}: {e}")))
}

fn opt_string(obj: &Json, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Json::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn text_field(obj: &Json, key: &str) -> String {
    obj.get(key)
        .and_then(Json::as_str)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn require_string(path: &str, ctx: &str, obj: &Json, key: &str) -> Result<String> {
    match obj.get(key) {
        Some(Json::String(s)) => {
            let text = s.trim();
            if text.is_empty() {
                Err(err(path, &format!("{ctx}: '{key}' must not be empty")))
            } else {
                Ok(text.to_string())
            }
        }
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be a string"))),
        None => Err(err(path, &format!("{ctx}: missing required '{key}'"))),
    }
}

fn string_list_field(obj: &Json, key: &str) -> Vec<String> {
    obj.get(key)
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Json::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn array_items<'a>(path: &str, ctx: &str, obj: &'a Json, key: &str) -> Result<&'a [Json]> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(&[]),
        Some(Json::Array(items)) => Ok(items),
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be an array"))),
    }
}

fn require_array<'a>(path: &str, ctx: &str, obj: &'a Json, key: &str) -> Result<&'a [Json]> {
    match obj.get(key) {
        Some(Json::Array(items)) => Ok(items),
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be an array"))),
        None => Err(err(path, &format!("{ctx}: missing required '{key}'"))),
    }
}

fn parse_address_str(raw: &str) -> Option<u32> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        text.parse::<u32>().ok()
    }
}

fn parse_address_json(value: &Json) -> Option<u32> {
    match value {
        Json::Number(n)
            if n.is_finite() && *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 =>
        {
            Some(*n as u32)
        }
        Json::String(s) => parse_address_str(s),
        _ => None,
    }
}

fn require_u16(path: &str, ctx: &str, obj: &Json, key: &str) -> Result<u16> {
    let value = obj
        .get(key)
        .ok_or_else(|| err(path, &format!("{ctx}: missing required '{key}'")))?;
    let parsed = parse_address_json(value)
        .ok_or_else(|| err(path, &format!("{ctx}: invalid address in '{key}'")))?;
    u16::try_from(parsed)
        .map_err(|_| err(path, &format!("{ctx}: '{key}' exceeds 16-bit address range")))
}

fn opt_u16(path: &str, ctx: &str, obj: &Json, key: &str) -> Result<Option<u16>> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => {
            let parsed = parse_address_json(value)
                .ok_or_else(|| err(path, &format!("{ctx}: invalid address in '{key}'")))?;
            let narrowed = u16::try_from(parsed)
                .map_err(|_| err(path, &format!("{ctx}: '{key}' exceeds 16-bit address range")))?;
            Ok(Some(narrowed))
        }
    }
}

fn require_u32(path: &str, ctx: &str, obj: &Json, key: &str) -> Result<u32> {
    match obj.get(key) {
        Some(Json::Number(n))
            if n.is_finite() && *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 =>
        {
            Ok(*n as u32)
        }
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be a non-negative integer"))),
        None => Err(err(path, &format!("{ctx}: missing required '{key}'"))),
    }
}

fn opt_u32_field(obj: &Json, key: &str) -> Option<u32> {
    obj.get(key).and_then(Json::as_u32)
}

fn opt_f64_field(obj: &Json, key: &str) -> Option<f64> {
    obj.get(key).and_then(Json::as_f64)
}

fn opt_i64_field(obj: &Json, key: &str) -> Option<i64> {
    obj.get(key).and_then(|value| match value {
        Json::Number(n) if n.is_finite() && n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    })
}

fn opt_bool_field(obj: &Json, key: &str) -> Option<bool> {
    obj.get(key).and_then(|value| match value {
        Json::Bool(b) => Some(*b),
        _ => None,
    })
}

fn scalar_text(value: &Json) -> Option<String> {
    match value {
        Json::String(s) => Some(s.clone()),
        Json::Number(n) if n.is_finite() && n.fract() == 0.0 => Some(format!("{}", *n as i64)),
        Json::Number(n) => Some(n.to_string()),
        Json::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn raw_verified(obj: &Json) -> bool {
    matches!(obj.get("verified"), Some(Json::Bool(true)))
}

fn effective_source(obj: &Json, default_source: &str) -> String {
    opt_string(obj, "source").unwrap_or_else(|| default_source.trim().to_string())
}

fn path_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

fn path_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

// ---------------------------------------------------------------------------
// OEM brand catalogues
// ---------------------------------------------------------------------------

/// One decoded-field description inside a DID / live PID definition.
#[derive(Clone, Debug, PartialEq)]
pub struct DelphiDecoder {
    pub kind: String,
    pub unit: Option<String>,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub length: Option<u32>,
    /// Number of entries in an `enum`/`bitmask` `values` map.
    pub value_count: usize,
}

fn parse_decoder(path: &str, ctx: &str, value: Option<&Json>) -> Result<Option<DelphiDecoder>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if matches!(value, Json::Null) {
        return Ok(None);
    }
    if value.as_object().is_none() {
        return Err(err(path, &format!("{ctx}: decoder must be an object")));
    }
    let value_count = value
        .get("values")
        .and_then(Json::as_object)
        .map(|entries| entries.len())
        .unwrap_or(0);
    Ok(Some(DelphiDecoder {
        kind: opt_string(value, "kind").unwrap_or_default(),
        unit: opt_string(value, "unit"),
        scale: opt_f64_field(value, "scale"),
        offset: opt_f64_field(value, "offset"),
        length: opt_u32_field(value, "length"),
        value_count,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiEcu {
    pub address: u16,
    pub name: String,
    pub common_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiDid {
    pub did: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub decoder: Option<DelphiDecoder>,
    pub provenance: DelphiProvenance,
}

impl DelphiDid {
    pub fn did_hex(&self) -> String {
        format!("0x{:04X}", self.did)
    }

    /// Case-insensitive search match against DID hex/name/description/source/
    /// ECU address/decoder. `query_lower` must already be lowercase.
    pub fn matches(&self, query_lower: &str) -> bool {
        let q = query_lower;
        if q.is_empty() {
            return true;
        }
        if self.name.to_ascii_lowercase().contains(q)
            || self.description.to_ascii_lowercase().contains(q)
            || format!("0x{:04x}", self.did).contains(q)
            || format!("{:04x}", self.did).contains(q)
            || self.provenance.source.to_ascii_lowercase().contains(q)
            || self
                .provenance
                .licenses
                .iter()
                .any(|licence| licence.to_ascii_lowercase().contains(q))
        {
            return true;
        }
        if let Some(decoder) = &self.decoder {
            if decoder.kind.to_ascii_lowercase().contains(q)
                || decoder
                    .unit
                    .as_deref()
                    .is_some_and(|unit| unit.to_ascii_lowercase().contains(q))
            {
                return true;
            }
        }
        if let Some(ecu) = self.ecu_address {
            if format!("0x{ecu:02x}").contains(q) || format!("0x{ecu:x}").contains(q) {
                return true;
            }
        }
        if let Ok(decimal) = q.parse::<u32>() {
            if decimal == u32::from(self.did) {
                return true;
            }
        }
        false
    }

    pub fn to_json(&self) -> Json {
        let mut fields = vec![
            ("did".into(), Json::String(self.did_hex())),
            ("did_decimal".into(), Json::Number(self.did as f64)),
            ("name".into(), Json::String(self.name.clone())),
            ("description".into(), Json::String(self.description.clone())),
            ("source".into(), Json::String(self.provenance.source.clone())),
            (
                "licenses".into(),
                licenses_json(&self.provenance.licenses),
            ),
            ("verified".into(), Json::Bool(self.provenance.verified)),
        ];
        if let Some(ecu) = self.ecu_address {
            fields.push(("ecu_address".into(), Json::String(format!("0x{ecu:02X}"))));
        }
        if let Some(decoder) = &self.decoder {
            fields.push(("decoder_kind".into(), Json::String(decoder.kind.clone())));
            if let Some(unit) = &decoder.unit {
                fields.push(("unit".into(), Json::String(unit.clone())));
            }
            if let Some(scale) = decoder.scale {
                fields.push(("scale".into(), Json::Number(scale)));
            }
            if let Some(offset) = decoder.offset {
                fields.push(("offset".into(), Json::Number(offset)));
            }
        }
        Json::Object(fields)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiRoutine {
    pub id: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub provenance: DelphiProvenance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiCodingField {
    pub name: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub kind: String,
    pub byte_offset: u32,
    pub bit_offset: Option<u32>,
    pub bit_width: Option<u32>,
    pub default: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiCodingBlock {
    pub did: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub payload_size: u32,
    pub fields: Vec<DelphiCodingField>,
    pub provenance: DelphiProvenance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiAdaptation {
    pub channel: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub kind: String,
    pub default: Option<i64>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub unit: Option<String>,
    pub provenance: DelphiProvenance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiActuatorTest {
    pub id: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub duration_ms: Option<u32>,
    pub safety_warning: Option<String>,
    pub response_kind: Option<String>,
    pub response_label: Option<String>,
    pub provenance: DelphiProvenance,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiLivePid {
    pub mode: Option<String>,
    pub pid: u16,
    pub name: String,
    pub description: String,
    pub ecu_address: Option<u16>,
    pub frame_offset: Option<u32>,
    pub decoder: Option<DelphiDecoder>,
    pub provenance: DelphiProvenance,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiDtcExtendedData {
    pub code: String,
    pub record: u16,
    pub kind: Option<String>,
    pub description: String,
    pub decoder: Option<DelphiDecoder>,
    pub provenance: DelphiProvenance,
}

/// One parsed OEM v2 brand catalogue file.
#[derive(Clone, Debug, PartialEq)]
pub struct DelphiBrandCatalog {
    pub path: String,
    pub schema: String,
    pub version: Option<u32>,
    pub manufacturer_key: String,
    pub display_name: String,
    pub applicable_wmis: Vec<String>,
    pub default_source: String,
    pub extends: Option<String>,
    pub ecus: Vec<DelphiEcu>,
    pub dids: Vec<DelphiDid>,
    pub routines: Vec<DelphiRoutine>,
    pub coding_blocks: Vec<DelphiCodingBlock>,
    pub adaptations: Vec<DelphiAdaptation>,
    pub actuator_tests: Vec<DelphiActuatorTest>,
    pub live_pids: Vec<DelphiLivePid>,
    pub dtc_extended_data: Vec<DelphiDtcExtendedData>,
    /// Upstream attribution strings seen in the header or any entry source.
    pub licenses: Vec<&'static str>,
}

impl DelphiBrandCatalog {
    pub fn entry_count(&self) -> usize {
        self.ecus.len()
            + self.dids.len()
            + self.routines.len()
            + self.coding_blocks.len()
            + self.adaptations.len()
            + self.actuator_tests.len()
            + self.live_pids.len()
            + self.dtc_extended_data.len()
    }

    /// Count of entries whose raw `verified` flag is literally `true`.
    pub fn verified_count(&self) -> usize {
        self.dids
            .iter()
            .filter(|entry| entry.provenance.verified)
            .count()
            + self
                .routines
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
            + self
                .coding_blocks
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
            + self
                .adaptations
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
            + self
                .actuator_tests
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
            + self
                .live_pids
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
            + self
                .dtc_extended_data
                .iter()
                .filter(|entry| entry.provenance.verified)
                .count()
    }

    pub fn find_did(&self, did: u16) -> Option<&DelphiDid> {
        self.dids.iter().find(|entry| entry.did == did)
    }

    /// Search brand DIDs by hex/decimal DID, name, description, source,
    /// licence, ECU address or decoder kind/unit. `limit == 0` means unlimited.
    pub fn search_dids(&self, query: &str, limit: usize) -> Vec<&DelphiDid> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for did in &self.dids {
            if q.is_empty() || did.matches(&q) {
                out.push(did);
                if limit > 0 && out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("key".into(), Json::String(path_stem(&self.path))),
            (
                "manufacturer_key".into(),
                Json::String(self.manufacturer_key.clone()),
            ),
            ("display_name".into(), Json::String(self.display_name.clone())),
            (
                "applicable_wmis".into(),
                strings_json(&self.applicable_wmis),
            ),
            (
                "default_source".into(),
                Json::String(self.default_source.clone()),
            ),
            ("extends".into(), opt_string_json(&self.extends)),
            ("ecus".into(), num_json(self.ecus.len())),
            ("dids".into(), num_json(self.dids.len())),
            ("routines".into(), num_json(self.routines.len())),
            ("coding_blocks".into(), num_json(self.coding_blocks.len())),
            ("adaptations".into(), num_json(self.adaptations.len())),
            ("actuator_tests".into(), num_json(self.actuator_tests.len())),
            ("live_pids".into(), num_json(self.live_pids.len())),
            (
                "dtc_extended_data".into(),
                num_json(self.dtc_extended_data.len()),
            ),
            ("entries".into(), num_json(self.entry_count())),
            ("verified".into(), num_json(self.verified_count())),
            ("licenses".into(), licenses_json(&self.licenses)),
        ])
    }
}

/// Free-function alias for [`DelphiBrandCatalog::search_dids`].
pub fn search_dids<'a>(
    catalog: &'a DelphiBrandCatalog,
    query: &str,
    limit: usize,
) -> Vec<&'a DelphiDid> {
    catalog.search_dids(query, limit)
}

/// Read and parse one OEM brand catalogue (`<brand>.json`).
pub fn load_delphi_brand(path: &str) -> Result<DelphiBrandCatalog> {
    let text = read_text(path)?;
    parse_delphi_brand(path, &text)
}

/// Parse OEM brand catalogue JSON text (`path` is kept for diagnostics/JSON).
pub fn parse_delphi_brand(path: &str, text: &str) -> Result<DelphiBrandCatalog> {
    let root = parse_json_text(path, text)?;
    parse_delphi_brand_root(path, &root)
}

fn parse_delphi_brand_root(path: &str, root: &Json) -> Result<DelphiBrandCatalog> {
    if root.as_object().is_none() {
        return Err(err(path, "brand catalog: expected JSON object"));
    }
    let manufacturer_key = require_string(path, "brand catalog", root, "manufacturer_key")?;
    let schema = text_field(root, "$schema");
    let version = opt_u32_field(root, "version");
    let display_name = text_field(root, "display_name");
    let applicable_wmis = string_list_field(root, "applicable_wmis");
    let default_source = text_field(root, "default_source");
    let extends = opt_string(root, "extends");

    let mut licenses = Vec::new();
    add_licenses(&mut licenses, &attributions_for(&default_source));

    let mut ecus = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "ecus")?
        .iter()
        .enumerate()
    {
        let ctx = format!("ecus[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let address = require_u16(path, &ctx, item, "address")?;
        ecus.push(DelphiEcu {
            address,
            name: text_field(item, "name"),
            common_name: opt_string(item, "common_name"),
        });
    }

    let mut dids = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "dids")?
        .iter()
        .enumerate()
    {
        let ctx = format!("dids[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let did = require_u16(path, &ctx, item, "did")?;
        let name = require_string(path, &ctx, item, "name")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        dids.push(DelphiDid {
            did,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            decoder: parse_decoder(path, &ctx, item.get("decoder"))?,
            provenance,
        });
    }

    let mut routines = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "routines")?
        .iter()
        .enumerate()
    {
        let ctx = format!("routines[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let id = require_u16(path, &ctx, item, "id")?;
        let name = require_string(path, &ctx, item, "name")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        routines.push(DelphiRoutine {
            id,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            provenance,
        });
    }

    let mut coding_blocks = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "coding_blocks")?
        .iter()
        .enumerate()
    {
        let ctx = format!("coding_blocks[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let did = require_u16(path, &ctx, item, "did")?;
        let name = require_string(path, &ctx, item, "name")?;
        let payload_size = require_u32(path, &ctx, item, "payload_size")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        let mut fields = Vec::new();
        for (field_index, field) in require_array(path, &ctx, item, "fields")?
            .iter()
            .enumerate()
        {
            let field_ctx = format!("{ctx}.fields[{field_index}]");
            if field.as_object().is_none() {
                return Err(err(path, &format!("{field_ctx}: expected JSON object")));
            }
            let field_name = require_string(path, &field_ctx, field, "name")?;
            let kind = require_string(path, &field_ctx, field, "kind")?;
            let byte_offset = require_u32(path, &field_ctx, field, "byte_offset")?;
            fields.push(DelphiCodingField {
                name: field_name,
                label: opt_string(field, "label"),
                description: opt_string(field, "description"),
                kind,
                byte_offset,
                bit_offset: opt_u32_field(field, "bit_offset"),
                bit_width: opt_u32_field(field, "bit_width"),
                default: field.get("default").and_then(scalar_text),
                min: opt_i64_field(field, "min"),
                max: opt_i64_field(field, "max"),
            });
        }
        coding_blocks.push(DelphiCodingBlock {
            did,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            payload_size,
            fields,
            provenance,
        });
    }

    let mut adaptations = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "adaptations")?
        .iter()
        .enumerate()
    {
        let ctx = format!("adaptations[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let channel = require_u16(path, &ctx, item, "channel")?;
        let name = require_string(path, &ctx, item, "name")?;
        let kind = require_string(path, &ctx, item, "kind")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        adaptations.push(DelphiAdaptation {
            channel,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            kind,
            default: opt_i64_field(item, "default"),
            min: opt_i64_field(item, "min"),
            max: opt_i64_field(item, "max"),
            unit: opt_string(item, "unit"),
            provenance,
        });
    }

    let mut actuator_tests = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "actuator_tests")?
        .iter()
        .enumerate()
    {
        let ctx = format!("actuator_tests[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let id = require_u16(path, &ctx, item, "id")?;
        let name = require_string(path, &ctx, item, "name")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        actuator_tests.push(DelphiActuatorTest {
            id,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            duration_ms: opt_u32_field(item, "duration_ms"),
            safety_warning: opt_string(item, "safety_warning"),
            response_kind: opt_string(item, "response_kind"),
            response_label: opt_string(item, "response_label"),
            provenance,
        });
    }

    let mut live_pids = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "live_pids")?
        .iter()
        .enumerate()
    {
        let ctx = format!("live_pids[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let pid = require_u16(path, &ctx, item, "pid")?;
        let name = require_string(path, &ctx, item, "name")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        live_pids.push(DelphiLivePid {
            mode: opt_string(item, "mode"),
            pid,
            name,
            description: text_field(item, "description"),
            ecu_address: opt_u16(path, &ctx, item, "ecu_address")?,
            frame_offset: opt_u32_field(item, "frame_offset"),
            decoder: parse_decoder(path, &ctx, item.get("decoder"))?,
            provenance,
        });
    }

    let mut dtc_extended_data = Vec::new();
    for (index, item) in array_items(path, "brand catalog", root, "dtc_extended_data")?
        .iter()
        .enumerate()
    {
        let ctx = format!("dtc_extended_data[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let code = require_string(path, &ctx, item, "code")?;
        let record = require_u16(path, &ctx, item, "record")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        dtc_extended_data.push(DelphiDtcExtendedData {
            code,
            record,
            kind: opt_string(item, "kind"),
            description: text_field(item, "description"),
            decoder: parse_decoder(path, &ctx, item.get("decoder"))?,
            provenance,
        });
    }

    Ok(DelphiBrandCatalog {
        path: path.to_string(),
        schema,
        version,
        manufacturer_key,
        display_name,
        applicable_wmis,
        default_source,
        extends,
        ecus,
        dids,
        routines,
        coding_blocks,
        adaptations,
        actuator_tests,
        live_pids,
        dtc_extended_data,
        licenses,
    })
}

// ---------------------------------------------------------------------------
// DTC catalogues
// ---------------------------------------------------------------------------

/// One DTC record from a `dtc-*.json` catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiDtc {
    pub code: String,
    pub severity: Option<String>,
    pub description: String,
    pub possible_causes: Vec<String>,
    pub symptoms: Vec<String>,
    pub repair_guidance: Vec<String>,
    pub monitor_type: Option<String>,
    pub freeze_frame_relevant: Option<bool>,
    pub related_dids: Vec<String>,
    pub related_routines: Vec<String>,
    pub oem_bulletin: Option<String>,
    pub provenance: DelphiProvenance,
}

impl DelphiDtc {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("severity".into(), opt_string_json(&self.severity)),
            ("description".into(), Json::String(self.description.clone())),
            (
                "possible_causes".into(),
                strings_json(&self.possible_causes),
            ),
            ("symptoms".into(), strings_json(&self.symptoms)),
            (
                "repair_guidance".into(),
                strings_json(&self.repair_guidance),
            ),
            ("monitor_type".into(), opt_string_json(&self.monitor_type)),
            (
                "freeze_frame_relevant".into(),
                match self.freeze_frame_relevant {
                    Some(value) => Json::Bool(value),
                    None => Json::Null,
                },
            ),
            ("related_dids".into(), strings_json(&self.related_dids)),
            (
                "related_routines".into(),
                strings_json(&self.related_routines),
            ),
            ("oem_bulletin".into(), opt_string_json(&self.oem_bulletin)),
            ("source".into(), Json::String(self.provenance.source.clone())),
            (
                "licenses".into(),
                licenses_json(&self.provenance.licenses),
            ),
            ("verified".into(), Json::Bool(self.provenance.verified)),
        ])
    }
}

/// One parsed `dtc-<oem>.json` starter catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiDtcCatalog {
    pub path: String,
    /// File key derived from `dtc-<key>.json` (e.g. `bmw`, `iso-15031`).
    pub key: String,
    pub schema: String,
    pub version: Option<u32>,
    pub name: String,
    pub default_source: String,
    pub dtcs: Vec<DelphiDtc>,
    pub licenses: Vec<&'static str>,
}

impl DelphiDtcCatalog {
    pub fn verified_count(&self) -> usize {
        self.dtcs
            .iter()
            .filter(|dtc| dtc.provenance.verified)
            .count()
    }

    pub fn lookup(&self, code: &str) -> Option<&DelphiDtc> {
        let wanted = code.trim();
        if wanted.is_empty() {
            return None;
        }
        self.dtcs
            .iter()
            .find(|dtc| dtc.code.eq_ignore_ascii_case(wanted))
    }

    pub fn lookup_all(&self, code: &str) -> Vec<&DelphiDtc> {
        let wanted = code.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.dtcs
            .iter()
            .filter(|dtc| dtc.code.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Search code/description/severity/source. `limit == 0` means unlimited.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&DelphiDtc> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for dtc in &self.dtcs {
            if q.is_empty()
                || dtc.code.to_ascii_lowercase().contains(&q)
                || dtc.description.to_ascii_lowercase().contains(&q)
                || dtc
                    .severity
                    .as_deref()
                    .is_some_and(|severity| severity.to_ascii_lowercase().contains(&q))
                || dtc.provenance.source.to_ascii_lowercase().contains(&q)
                || dtc
                    .provenance
                    .licenses
                    .iter()
                    .any(|licence| licence.to_ascii_lowercase().contains(&q))
            {
                out.push(dtc);
                if limit > 0 && out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("key".into(), Json::String(self.key.clone())),
            ("file".into(), Json::String(path_file_name(&self.path))),
            ("name".into(), Json::String(self.name.clone())),
            (
                "default_source".into(),
                Json::String(self.default_source.clone()),
            ),
            ("dtcs".into(), num_json(self.dtcs.len())),
            ("verified".into(), num_json(self.verified_count())),
            ("licenses".into(), licenses_json(&self.licenses)),
        ])
    }
}

fn dtc_key_from_path(path: &str) -> String {
    let stem = path_stem(path);
    stem.strip_prefix("dtc-").unwrap_or(&stem).to_string()
}

/// Read and parse one DTC catalogue (`dtc-<oem>.json`).
pub fn load_delphi_dtcs(path: &str) -> Result<DelphiDtcCatalog> {
    let text = read_text(path)?;
    parse_delphi_dtcs(path, &text)
}

/// Parse DTC catalogue JSON text (`path` is kept for diagnostics/JSON).
pub fn parse_delphi_dtcs(path: &str, text: &str) -> Result<DelphiDtcCatalog> {
    let root = parse_json_text(path, text)?;
    parse_delphi_dtcs_root(path, &root)
}

fn parse_delphi_dtcs_root(path: &str, root: &Json) -> Result<DelphiDtcCatalog> {
    if root.as_object().is_none() {
        return Err(err(path, "DTC catalog: expected JSON object"));
    }
    let entries = require_array(path, "DTC catalog", root, "dtcs")?;
    let schema = text_field(root, "$schema");
    let version = opt_u32_field(root, "version");
    let name = opt_string(root, "name").unwrap_or_else(|| dtc_key_from_path(path));
    let default_source = text_field(root, "default_source");

    let mut licenses = Vec::new();
    add_licenses(&mut licenses, &attributions_for(&default_source));

    let mut dtcs = Vec::new();
    for (index, item) in entries.iter().enumerate() {
        let ctx = format!("dtcs[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let code = require_string(path, &ctx, item, "code")?;
        let description = require_string(path, &ctx, item, "description")?;
        let source = effective_source(item, &default_source);
        let provenance = DelphiProvenance::new(&source, raw_verified(item));
        add_licenses(&mut licenses, &provenance.licenses);
        dtcs.push(DelphiDtc {
            code,
            severity: opt_string(item, "severity"),
            description,
            possible_causes: string_list_field(item, "possible_causes"),
            symptoms: string_list_field(item, "symptoms"),
            repair_guidance: string_list_field(item, "repair_guidance"),
            monitor_type: opt_string(item, "monitor_type"),
            freeze_frame_relevant: opt_bool_field(item, "freeze_frame_relevant"),
            related_dids: string_list_field(item, "related_dids"),
            related_routines: string_list_field(item, "related_routines"),
            oem_bulletin: opt_string(item, "oem_bulletin"),
            provenance,
        });
    }

    Ok(DelphiDtcCatalog {
        path: path.to_string(),
        key: dtc_key_from_path(path),
        schema,
        version,
        name,
        default_source,
        dtcs,
        licenses,
    })
}

// ---------------------------------------------------------------------------
// VIN / WMI catalogue
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiWmiEntry {
    pub wmi: String,
    pub name: String,
    /// Always false: the WMI file has no per-entry verified flag and its
    /// header explicitly says the entries are unverified against NHTSA vPIC.
    pub verified: bool,
}

impl DelphiWmiEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("wmi".into(), Json::String(self.wmi.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("verified".into(), Json::Bool(self.verified)),
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelphiWmiMatchKind {
    /// Matched an exact 3-character WMI entry.
    Exact,
    /// Matched a catalogued 2-character prefix fallback entry.
    Prefix2,
}

impl DelphiWmiMatchKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DelphiWmiMatchKind::Exact => "exact",
            DelphiWmiMatchKind::Prefix2 => "prefix2",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiWmiMatch<'a> {
    pub entry: &'a DelphiWmiEntry,
    pub kind: DelphiWmiMatchKind,
}

impl<'a> DelphiWmiMatch<'a> {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("wmi".into(), Json::String(self.entry.wmi.clone())),
            ("name".into(), Json::String(self.entry.name.clone())),
            ("verified".into(), Json::Bool(self.entry.verified)),
            ("match".into(), Json::String(self.kind.as_str().to_string())),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiWmiCatalog {
    pub path: String,
    pub schema: String,
    pub schema_version: Option<u32>,
    pub spec: String,
    pub description: String,
    pub entries: Vec<DelphiWmiEntry>,
    pub licenses: Vec<&'static str>,
    pub provenance: DelphiProvenance,
}

impl DelphiWmiCatalog {
    pub fn exact3_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.wmi.len() == 3).count()
    }

    pub fn prefix2_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.wmi.len() == 2).count()
    }

    pub fn verified_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.verified).count()
    }

    /// Look up a 3-char WMI, 2-char prefix or full VIN (first 3 chars used).
    /// Exact 3-char WMI takes precedence over the 2-char prefix fallback.
    pub fn lookup(&self, input: &str) -> Option<DelphiWmiMatch<'_>> {
        let upper = input.trim().to_ascii_uppercase();
        let chars: Vec<char> = upper.chars().collect();
        if chars.len() < 2 {
            return None;
        }
        if chars.len() >= 3 {
            let exact: String = chars[..3].iter().collect();
            if let Some(entry) = self
                .entries
                .iter()
                .find(|entry| entry.wmi.len() == 3 && entry.wmi.eq_ignore_ascii_case(&exact))
            {
                return Some(DelphiWmiMatch {
                    entry,
                    kind: DelphiWmiMatchKind::Exact,
                });
            }
        }
        let prefix: String = chars[..2].iter().collect();
        self.entries
            .iter()
            .find(|entry| entry.wmi.len() == 2 && entry.wmi.eq_ignore_ascii_case(&prefix))
            .map(|entry| DelphiWmiMatch {
                entry,
                kind: DelphiWmiMatchKind::Prefix2,
            })
    }

    /// All entries whose `wmi` equals `wmi` case-insensitively (preserves
    /// duplicate source rows such as the two `YT9` records).
    pub fn lookup_all(&self, wmi: &str) -> Vec<&DelphiWmiEntry> {
        let wanted = wmi.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|entry| entry.wmi.eq_ignore_ascii_case(wanted))
            .collect()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&DelphiWmiEntry> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for entry in &self.entries {
            if q.is_empty()
                || entry.wmi.to_ascii_lowercase().contains(&q)
                || entry.name.to_ascii_lowercase().contains(&q)
            {
                out.push(entry);
                if limit > 0 && out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("entries".into(), num_json(self.entries.len())),
            ("exact3".into(), num_json(self.exact3_count())),
            ("prefix2".into(), num_json(self.prefix2_count())),
            ("verified".into(), num_json(self.verified_count())),
            ("spec".into(), Json::String(self.spec.clone())),
            ("description".into(), Json::String(self.description.clone())),
            ("licenses".into(), licenses_json(&self.licenses)),
        ])
    }
}

/// Free-function wrapper for [`DelphiWmiCatalog::lookup`].
pub fn lookup_wmi<'a>(
    catalog: &'a DelphiWmiCatalog,
    input: &str,
) -> Option<DelphiWmiMatch<'a>> {
    catalog.lookup(input)
}

/// Read and parse `vin/wmi.json`.
pub fn load_delphi_wmi(path: &str) -> Result<DelphiWmiCatalog> {
    let text = read_text(path)?;
    parse_delphi_wmi(path, &text)
}

/// Parse `vin/wmi.json` text (`path` is kept for diagnostics/JSON).
pub fn parse_delphi_wmi(path: &str, text: &str) -> Result<DelphiWmiCatalog> {
    let root = parse_json_text(path, text)?;
    if root.as_object().is_none() {
        return Err(err(path, "WMI catalog: expected JSON object"));
    }
    let entries = require_array(path, "WMI catalog", &root, "entries")?;
    let schema = text_field(&root, "$schema");
    let schema_version = opt_u32_field(&root, "schema_version");
    let spec = text_field(&root, "spec");
    let description = text_field(&root, "description");
    let mut wmi_entries = Vec::new();
    for (index, item) in entries.iter().enumerate() {
        let ctx = format!("entries[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{ctx}: expected JSON object")));
        }
        let wmi = require_string(path, &ctx, item, "wmi")?.to_ascii_uppercase();
        if !(wmi.len() == 2 || wmi.len() == 3)
            || !wmi.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Err(err(
                path,
                &format!("{ctx}: wmi '{wmi}' must be 2-3 uppercase alphanumerics"),
            ));
        }
        let name = require_string(path, &ctx, item, "name")?;
        // No per-entry verified field exists; never infer true.
        wmi_entries.push(DelphiWmiEntry {
            wmi,
            name,
            verified: false,
        });
    }
    let header_text = format!("{spec} {description}");
    let licenses = attributions_for(&header_text);
    let provenance_source = if description.is_empty() {
        spec.clone()
    } else {
        description.clone()
    };
    let provenance = DelphiProvenance::new(&provenance_source, false);
    Ok(DelphiWmiCatalog {
        path: path.to_string(),
        schema,
        schema_version,
        spec,
        description,
        entries: wmi_entries,
        licenses,
        provenance,
    })
}

// ---------------------------------------------------------------------------
// EV battery decoders
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiEvEcu {
    pub request_id: Option<u32>,
    pub response_id: Option<u32>,
    pub addressing: Option<String>,
    pub extended_target: Option<u8>,
    pub extended_tester: Option<u8>,
    pub notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiEvField {
    pub field: String,
    pub service_hex: Option<String>,
    pub service: Option<u8>,
    pub did_hex: Option<String>,
    pub did: Option<u16>,
    pub pid_hex: Option<String>,
    pub pid: Option<u8>,
    pub can_id_hex: Option<String>,
    pub can_id: Option<u32>,
    pub bit: bool,
    pub offset: Option<u32>,
    pub length: Option<u32>,
    pub scale: Option<f64>,
    pub offset_value: Option<f64>,
    pub unit: Option<String>,
    pub signed: bool,
    pub array: bool,
    pub element_size: Option<u32>,
    pub min_model_year: Option<u16>,
    pub max_model_year: Option<u16>,
    pub ecu_request_id: Option<u32>,
    pub ecu_response_id: Option<u32>,
    pub ecu_extended_target: Option<u8>,
    pub notes: Option<String>,
    pub provenance: DelphiProvenance,
}

impl DelphiEvField {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("field".into(), Json::String(self.field.clone())),
            ("service_hex".into(), opt_string_json(&self.service_hex)),
            (
                "did_hex".into(),
                opt_string_json(&self.did_hex),
            ),
            ("offset".into(), opt_u32_json(self.offset)),
            ("length".into(), opt_u32_json(self.length)),
            ("unit".into(), opt_string_json(&self.unit)),
            ("scale".into(), opt_f64_json(self.scale)),
            ("offset_value".into(), opt_f64_json(self.offset_value)),
            ("signed".into(), Json::Bool(self.signed)),
            ("array".into(), Json::Bool(self.array)),
            ("source".into(), Json::String(self.provenance.source.clone())),
            (
                "licenses".into(),
                licenses_json(&self.provenance.licenses),
            ),
            ("verified".into(), Json::Bool(self.provenance.verified)),
        ])
    }
}

fn opt_u32_json(value: Option<u32>) -> Json {
    match value {
        Some(v) => Json::Number(v as f64),
        None => Json::Null,
    }
}

fn opt_f64_json(value: Option<f64>) -> Json {
    match value {
        Some(v) => Json::Number(v),
        None => Json::Null,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiEvBattery {
    pub path: String,
    pub vendor: String,
    pub label: String,
    pub ecu: DelphiEvEcu,
    pub applicable_models: Vec<String>,
    pub notes: Option<String>,
    pub fields: Vec<DelphiEvField>,
    pub phase1_fields: Vec<DelphiEvField>,
    pub passive_can_fields: Vec<DelphiEvField>,
    pub unavailable_fields: Vec<(String, String)>,
    pub licenses: Vec<&'static str>,
}

impl DelphiEvBattery {
    /// Fields in the main `fields` table plus `phase1_fields` and
    /// `passive_can_fields`.
    pub fn all_fields(&self) -> impl Iterator<Item = &DelphiEvField> {
        self.fields
            .iter()
            .chain(self.phase1_fields.iter())
            .chain(self.passive_can_fields.iter())
    }

    pub fn verified_count(&self) -> usize {
        self.all_fields()
            .filter(|field| field.provenance.verified)
            .count()
    }

    pub fn field_named(&self, name: &str) -> Option<&DelphiEvField> {
        let wanted = name.trim();
        self.all_fields()
            .find(|field| field.field.eq_ignore_ascii_case(wanted))
    }

    pub fn fields_for_service(&self, service: u8) -> Vec<&DelphiEvField> {
        self.all_fields()
            .filter(|field| field.service == Some(service))
            .collect()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("vendor".into(), Json::String(self.vendor.clone())),
            ("label".into(), Json::String(self.label.clone())),
            ("fields".into(), num_json(self.fields.len())),
            ("phase1_fields".into(), num_json(self.phase1_fields.len())),
            (
                "passive_can_fields".into(),
                num_json(self.passive_can_fields.len()),
            ),
            (
                "unavailable_fields".into(),
                num_json(self.unavailable_fields.len()),
            ),
            (
                "request_id".into(),
                match self.ecu.request_id {
                    Some(id) => Json::String(format!("0x{id:X}")),
                    None => Json::Null,
                },
            ),
            (
                "response_id".into(),
                match self.ecu.response_id {
                    Some(id) => Json::String(format!("0x{id:X}")),
                    None => Json::Null,
                },
            ),
            (
                "addressing".into(),
                opt_string_json(&self.ecu.addressing),
            ),
            ("verified".into(), num_json(self.verified_count())),
            ("licenses".into(), licenses_json(&self.licenses)),
        ])
    }
}

fn opt_hex_u32(
    path: &str,
    ctx: &str,
    obj: &Json,
    key: &str,
) -> Result<(Option<String>, Option<u32>)> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok((None, None)),
        Some(Json::String(raw)) => {
            let parsed = parse_address_str(raw)
                .ok_or_else(|| err(path, &format!("{ctx}: invalid hex value '{raw}' in '{key}'")))?;
            Ok((Some(raw.trim().to_string()), Some(parsed)))
        }
        Some(Json::Number(_)) => {
            let value = obj
                .get(key)
                .and_then(parse_address_json)
                .ok_or_else(|| err(path, &format!("{ctx}: invalid numeric value in '{key}'")))?;
            Ok((None, Some(value)))
        }
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be a hex string"))),
    }
}

fn narrow_u8(path: &str, ctx: &str, key: &str, value: Option<u32>) -> Result<Option<u8>> {
    match value {
        None => Ok(None),
        Some(v) => u8::try_from(v)
            .map(Some)
            .map_err(|_| err(path, &format!("{ctx}: '{key}' exceeds 8-bit range"))),
    }
}

fn narrow_u16(path: &str, ctx: &str, key: &str, value: Option<u32>) -> Result<Option<u16>> {
    match value {
        None => Ok(None),
        Some(v) => u16::try_from(v)
            .map(Some)
            .map_err(|_| err(path, &format!("{ctx}: '{key}' exceeds 16-bit range"))),
    }
}

fn parse_ev_field(path: &str, ctx: &str, value: &Json) -> Result<DelphiEvField> {
    if value.as_object().is_none() {
        return Err(err(path, &format!("{ctx}: expected JSON object")));
    }
    let field = require_string(path, ctx, value, "field")?;
    let (service_hex, service_u32) = opt_hex_u32(path, ctx, value, "service_hex")?;
    let service_fallback = match value.get("service") {
        None | Some(Json::Null) => None,
        Some(v) => parse_address_json(v),
    };
    let service = narrow_u8(path, ctx, "service", service_u32.or(service_fallback))?;
    let (did_hex, did_u32) = opt_hex_u32(path, ctx, value, "did_hex")?;
    let did_fallback = match value.get("did") {
        None | Some(Json::Null) => None,
        Some(v) => parse_address_json(v),
    };
    let did = narrow_u16(path, ctx, "did", did_u32.or(did_fallback))?;
    let (pid_hex, pid_u32) = opt_hex_u32(path, ctx, value, "pid_hex")?;
    let pid_fallback = match value.get("pid") {
        None | Some(Json::Null) => None,
        Some(v) => parse_address_json(v),
    };
    let pid = narrow_u8(path, ctx, "pid", pid_u32.or(pid_fallback))?;
    let (can_id_hex, can_id) = opt_hex_u32(path, ctx, value, "can_id_hex")?;
    let ecu_request = opt_hex_u32(path, ctx, value, "ecu_request_id_hex")?.1;
    let ecu_response = opt_hex_u32(path, ctx, value, "ecu_response_id_hex")?.1;
    let ecu_target = narrow_u8(
        path,
        ctx,
        "ecu_extended_target_hex",
        opt_hex_u32(path, ctx, value, "ecu_extended_target_hex")?.1,
    )?;
    let min_model_year = opt_u32_field(value, "min_model_year")
        .map(|v| u16::try_from(v).map_err(|_| err(path, &format!("{ctx}: min_model_year out of range"))))
        .transpose()?;
    let max_model_year = opt_u32_field(value, "max_model_year")
        .map(|v| u16::try_from(v).map_err(|_| err(path, &format!("{ctx}: max_model_year out of range"))))
        .transpose()?;
    let source = opt_string(value, "source").unwrap_or_default();
    let provenance = DelphiProvenance::new(&source, false);
    Ok(DelphiEvField {
        field,
        service_hex,
        service,
        did_hex,
        did,
        pid_hex,
        pid,
        can_id_hex,
        can_id,
        bit: opt_bool_field(value, "bit").unwrap_or(false),
        offset: opt_u32_field(value, "offset"),
        length: opt_u32_field(value, "length"),
        scale: opt_f64_field(value, "scale"),
        offset_value: opt_f64_field(value, "offset_value"),
        unit: opt_string(value, "unit"),
        signed: opt_bool_field(value, "signed").unwrap_or(false),
        array: opt_bool_field(value, "array").unwrap_or(false),
        element_size: opt_u32_field(value, "element_size"),
        min_model_year,
        max_model_year,
        ecu_request_id: ecu_request,
        ecu_response_id: ecu_response,
        ecu_extended_target: ecu_target,
        notes: opt_string(value, "notes"),
        provenance,
    })
}

/// Read and parse one `ev-battery/<vendor>.json` file.
pub fn load_delphi_ev_battery(path: &str) -> Result<DelphiEvBattery> {
    let text = read_text(path)?;
    parse_delphi_ev_battery(path, &text)
}

/// Parse EV battery decoder JSON text (`path` is kept for diagnostics/JSON).
pub fn parse_delphi_ev_battery(path: &str, text: &str) -> Result<DelphiEvBattery> {
    let root = parse_json_text(path, text)?;
    if root.as_object().is_none() {
        return Err(err(path, "EV battery: expected JSON object"));
    }
    let vendor = require_string(path, "EV battery", &root, "vendor")?;
    let label = text_field(&root, "label");
    let ecu_value = root
        .get("ecu")
        .ok_or_else(|| err(path, "EV battery: missing required 'ecu'"))?;
    if ecu_value.as_object().is_none() {
        return Err(err(path, "EV battery: 'ecu' must be an object"));
    }
    let (_, request_id) = opt_hex_u32(path, "ecu", ecu_value, "request_id_hex")?;
    let request_fallback = match ecu_value.get("request_id") {
        None | Some(Json::Null) => None,
        Some(v) => parse_address_json(v),
    };
    let (_, response_id) = opt_hex_u32(path, "ecu", ecu_value, "response_id_hex")?;
    let response_fallback = match ecu_value.get("response_id") {
        None | Some(Json::Null) => None,
        Some(v) => parse_address_json(v),
    };
    let extended_target = narrow_u8(
        path,
        "ecu",
        "extended_target_hex",
        opt_hex_u32(path, "ecu", ecu_value, "extended_target_hex")?.1,
    )?;
    let extended_tester = narrow_u8(
        path,
        "ecu",
        "extended_tester_hex",
        opt_hex_u32(path, "ecu", ecu_value, "extended_tester_hex")?.1,
    )?;
    let ecu = DelphiEvEcu {
        request_id: request_id.or(request_fallback),
        response_id: response_id.or(response_fallback),
        addressing: opt_string(ecu_value, "addressing"),
        extended_target,
        extended_tester,
        notes: opt_string(ecu_value, "notes"),
    };
    let applicable_models = string_list_field(&root, "applicable_models");
    let notes = opt_string(&root, "notes");
    let mut licenses = Vec::new();

    let mut parse_table = |key: &str, required: bool| -> Result<Vec<DelphiEvField>> {
        let items: &[Json] = if required {
            require_array(path, "EV battery", &root, key)?
        } else {
            array_items(path, "EV battery", &root, key)?
        };
        let mut out = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let ctx = format!("{key}[{index}]");
            let field = parse_ev_field(path, &ctx, item)?;
            add_licenses(&mut licenses, &field.provenance.licenses);
            out.push(field);
        }
        Ok(out)
    };
    let fields = parse_table("fields", true)?;
    let phase1_fields = parse_table("phase1_fields", false)?;
    let passive_can_fields = parse_table("passive_can_fields", false)?;

    let mut unavailable_fields = Vec::new();
    match root.get("unavailable_fields") {
        None | Some(Json::Null) => {}
        Some(Json::Object(entries)) => {
            for (key, value) in entries {
                unavailable_fields.push((
                    key.clone(),
                    value.as_str().map(|s| s.trim().to_string()).unwrap_or_default(),
                ));
            }
        }
        Some(Json::Array(items)) => {
            for item in items {
                if let Some(text) = item.as_str() {
                    unavailable_fields.push((text.trim().to_string(), String::new()));
                }
            }
        }
        Some(_) => return Err(err(path, "EV battery: 'unavailable_fields' must be object")),
    }

    Ok(DelphiEvBattery {
        path: path.to_string(),
        vendor,
        label,
        ecu,
        applicable_models,
        notes,
        fields,
        phase1_fields,
        passive_can_fields,
        unavailable_fields,
        licenses,
    })
}

// ---------------------------------------------------------------------------
// VIN VDS rules (vin/vds-rules.json)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiVdsWmiRef {
    pub wmi: String,
    pub year_from: Option<u16>,
    pub year_to: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiVdsPattern {
    pub field: String,
    pub keys: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiVdsSchema {
    pub id: String,
    pub wmis: Vec<DelphiVdsWmiRef>,
    pub patterns: Vec<DelphiVdsPattern>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiVdsMatch<'a> {
    pub schema_id: &'a str,
    pub field: &'a str,
    pub value: &'a str,
    pub keys: &'a str,
}

impl<'a> DelphiVdsMatch<'a> {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("schema".into(), Json::String(self.schema_id.to_string())),
            ("field".into(), Json::String(self.field.to_string())),
            ("value".into(), Json::String(self.value.to_string())),
            ("keys".into(), Json::String(self.keys.to_string())),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiVdsRules {
    pub path: String,
    pub schema: String,
    pub version: String,
    pub source: String,
    pub schemas: Vec<DelphiVdsSchema>,
    pub licenses: Vec<&'static str>,
}

impl DelphiVdsRules {
    pub fn wmi_ref_count(&self) -> usize {
        self.schemas.iter().map(|schema| schema.wmis.len()).sum()
    }

    pub fn pattern_count(&self) -> usize {
        self.schemas.iter().map(|schema| schema.patterns.len()).sum()
    }

    /// Match vPIC SQL-wildcard keys against the 6-character VDS.
    /// `*` / `.` = one wildcard char, `[ABC]` / `[A-Z]` / `[^X]` = char class,
    /// any other char = literal. Keys shorter than the VDS leave trailing
    /// positions unconstrained.
    pub fn lookup(&self, wmi: &str, vds: &str, year: Option<u16>) -> Vec<DelphiVdsMatch<'_>> {
        let key = wmi.trim().to_ascii_uppercase();
        if key.is_empty() {
            return Vec::new();
        }
        self.lookup_keys(&[key], vds, year)
    }

    /// Decode a full 17-character VIN; low-volume WMIs ending in `9` also try
    /// the extended 6-character identifier (positions 1–3 + 12–14).
    pub fn lookup_vin(&self, vin: &str, year: Option<u16>) -> Vec<DelphiVdsMatch<'_>> {
        let upper: Vec<char> = vin.trim().to_ascii_uppercase().chars().collect();
        if upper.len() != 17 {
            return Vec::new();
        }
        let wmi: String = upper[0..3].iter().collect();
        let vds: String = upper[3..9].iter().collect();
        let resolved_year = year.or_else(|| crate::vin::model_year_for_char(upper[9]));
        let mut keys = vec![wmi.clone()];
        if upper[2] == '9' {
            let suffix: String = upper[11..14].iter().collect();
            keys.push(format!("{wmi}{suffix}"));
        }
        self.lookup_keys(&keys, &vds, resolved_year)
    }

    fn lookup_keys<'a>(
        &'a self,
        keys: &[String],
        vds: &str,
        year: Option<u16>,
    ) -> Vec<DelphiVdsMatch<'a>> {
        let vds_upper = vds.trim().to_ascii_uppercase();
        if vds_upper.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for schema in &self.schemas {
            let applies = schema.wmis.iter().any(|wmi_ref| {
                keys.iter().any(|key| wmi_ref.wmi.eq_ignore_ascii_case(key))
                    && match year {
                        Some(value) => {
                            wmi_ref.year_from.is_none_or(|from| value >= from)
                                && wmi_ref.year_to.is_none_or(|to| value <= to)
                        }
                        None => true,
                    }
            });
            if !applies {
                continue;
            }
            for pattern in &schema.patterns {
                if vds_keys_match(&pattern.keys, &vds_upper) {
                    out.push(DelphiVdsMatch {
                        schema_id: &schema.id,
                        field: &pattern.field,
                        value: &pattern.value,
                        keys: &pattern.keys,
                    });
                }
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("schemas".into(), num_json(self.schemas.len())),
            ("wmi_refs".into(), num_json(self.wmi_ref_count())),
            ("patterns".into(), num_json(self.pattern_count())),
            ("version".into(), Json::String(self.version.clone())),
            ("source".into(), Json::String(self.source.clone())),
            ("licenses".into(), licenses_json(&self.licenses)),
        ])
    }
}

fn char_matches_class(ch: char, class: &str) -> bool {
    let chars: Vec<char> = class.chars().collect();
    if chars.is_empty() {
        return true;
    }
    let (negate, body) = if chars[0] == '^' {
        (true, &chars[1..])
    } else {
        (false, &chars[..])
    };
    let mut hit = false;
    let mut index = 0;
    while index < body.len() {
        if index + 2 < body.len() && body[index + 1] == '-' {
            let low = body[index];
            let high = body[index + 2];
            if low <= ch && ch <= high {
                hit = true;
            }
            index += 3;
        } else {
            if body[index] == ch {
                hit = true;
            }
            index += 1;
        }
    }
    if negate {
        !hit
    } else {
        hit
    }
}

/// Grounded vPIC keys matcher (mirrors `TOBDVINDecoder.KeysMatchVDS`).
pub fn vds_keys_match(keys: &str, vds: &str) -> bool {
    let keys: Vec<char> = keys.chars().collect();
    let vds: Vec<char> = vds.chars().collect();
    let mut key_index = 0;
    let mut vds_index = 0;
    while key_index < keys.len() && vds_index < vds.len() {
        let key = keys[key_index];
        if key == '*' || key == '.' {
            key_index += 1;
            vds_index += 1;
            continue;
        }
        if key == '[' {
            let mut end = key_index + 1;
            while end < keys.len() && keys[end] != ']' {
                end += 1;
            }
            if end >= keys.len() {
                return false;
            }
            let class: String = keys[key_index + 1..end].iter().collect();
            if !char_matches_class(vds[vds_index], &class) {
                return false;
            }
            key_index = end + 1;
            vds_index += 1;
            continue;
        }
        if key != vds[vds_index] {
            return false;
        }
        key_index += 1;
        vds_index += 1;
    }
    key_index >= keys.len()
}

struct JsonCursor<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    fn new(text: &'a str) -> Self {
        JsonCursor {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn scan_err(&self, msg: &str) -> Error {
        Error::Protocol(format!("json scan at byte {}: {msg}", self.pos))
    }

    fn skip_ws(&mut self) {
        while matches!(
            self.bytes.get(self.pos),
            Some(b' ' | b'\n' | b'\r' | b'\t')
        ) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<()> {
        self.skip_ws();
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.scan_err(&format!("expected '{}'", byte as char)))
        }
    }

    fn skip_string(&mut self) -> Result<()> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return Err(self.scan_err("expected string"));
        }
        self.pos += 1;
        loop {
            match self.peek() {
                None => return Err(self.scan_err("unterminated string")),
                Some(b'\\') => {
                    self.pos += 1;
                    if self.pos >= self.bytes.len() {
                        return Err(self.scan_err("truncated escape"));
                    }
                    self.pos += 1;
                }
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        self.skip_ws();
        let start = self.pos;
        self.skip_string()?;
        let slice = &self.text[start..self.pos];
        let value = json::parse(slice)?;
        value
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| self.scan_err("expected string"))
    }

    fn skip_value(&mut self) -> Result<()> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => self.skip_string(),
            Some(b'{') | Some(b'[') => {
                let mut stack: Vec<u8> = Vec::new();
                loop {
                    match self.peek() {
                        None => return Err(self.scan_err("unterminated container")),
                        Some(b'"') => self.skip_string()?,
                        Some(b'{') => {
                            stack.push(b'}');
                            self.pos += 1;
                        }
                        Some(b'[') => {
                            stack.push(b']');
                            self.pos += 1;
                        }
                        Some(b'}') | Some(b']') => {
                            let Some(expected) = stack.pop() else {
                                return Err(self.scan_err("unexpected closing delimiter"));
                            };
                            if self.peek() != Some(expected) {
                                return Err(self.scan_err("mismatched closing delimiter"));
                            }
                            self.pos += 1;
                            if stack.is_empty() {
                                return Ok(());
                            }
                        }
                        Some(_) => self.pos += 1,
                    }
                }
            }
            Some(_) => {
                let start = self.pos;
                while let Some(byte) = self.peek() {
                    if matches!(byte, b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err(self.scan_err("empty value"));
                }
                Ok(())
            }
            None => Err(self.scan_err("unexpected end of input")),
        }
    }

    fn parse_value(&mut self) -> Result<Json> {
        self.skip_ws();
        let start = self.pos;
        self.skip_value()?;
        let slice = &self.text[start..self.pos];
        json::parse(slice).map_err(|e| Error::Protocol(format!("{e}")))
    }
}

fn opt_vds_year(path: &str, ctx: &str, obj: &Json, key: &str) -> Result<Option<u16>> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Number(n))
            if n.is_finite() && *n >= 0.0 && *n <= 65535.0 && n.fract() == 0.0 =>
        {
            Ok(Some(*n as u16))
        }
        Some(_) => Err(err(path, &format!("{ctx}: '{key}' must be an integer year"))),
    }
}

fn parse_vds_schema(path: &str, id: &str, root: &Json) -> Result<DelphiVdsSchema> {
    let ctx = format!("schema '{id}'");
    if root.as_object().is_none() {
        return Err(err(path, &format!("{ctx}: expected JSON object")));
    }
    let wmi_items = match root.get("wmis") {
        Some(Json::Array(items)) => items,
        _ => return Err(err(path, &format!("{ctx}: missing 'wmis' array"))),
    };
    let pattern_items = match root.get("patterns") {
        Some(Json::Array(items)) => items,
        _ => return Err(err(path, &format!("{ctx}: missing 'patterns' array"))),
    };
    let mut wmis = Vec::new();
    for (index, item) in wmi_items.iter().enumerate() {
        let wctx = format!("{ctx}.wmis[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{wctx}: expected JSON object")));
        }
        let wmi = require_string(path, &wctx, item, "wmi")?.to_ascii_uppercase();
        let year_from = opt_vds_year(path, &wctx, item, "yearFrom")?;
        let year_to = opt_vds_year(path, &wctx, item, "yearTo")?;
        wmis.push(DelphiVdsWmiRef {
            wmi,
            year_from,
            year_to,
        });
    }
    let mut patterns = Vec::new();
    for (index, item) in pattern_items.iter().enumerate() {
        let pctx = format!("{ctx}.patterns[{index}]");
        if item.as_object().is_none() {
            return Err(err(path, &format!("{pctx}: expected JSON object")));
        }
        let field = require_string(path, &pctx, item, "field")?;
        let keys = require_string(path, &pctx, item, "keys")?;
        let value = match item.get("value") {
            None | Some(Json::Null) => String::new(),
            Some(Json::String(text)) => text.clone(),
            Some(_) => return Err(err(path, &format!("{pctx}: 'value' must be a string"))),
        };
        patterns.push(DelphiVdsPattern {
            field,
            keys,
            value,
        });
    }
    Ok(DelphiVdsSchema {
        id: id.to_string(),
        wmis,
        patterns,
    })
}

/// Read and parse `vin/vds-rules.json`.
///
/// The file is ~29 MB; parsing scans each schema object individually instead
/// of materialising one huge generic JSON tree, and callers should load it
/// once per process/command.
pub fn load_delphi_vds_rules(path: &str) -> Result<DelphiVdsRules> {
    let text = read_text(path)?;
    parse_delphi_vds_rules(path, &text)
}

/// Parse `vin/vds-rules.json` text (`path` is kept for diagnostics/JSON).
pub fn parse_delphi_vds_rules(path: &str, text: &str) -> Result<DelphiVdsRules> {
    parse_delphi_vds_rules_inner(path, text).map_err(|e| match e {
        Error::Protocol(msg) if msg.starts_with(path) => Error::Protocol(msg),
        Error::Protocol(msg) => Error::Protocol(format!("{path}: {msg}")),
        other => other,
    })
}

fn parse_delphi_vds_rules_inner(path: &str, text: &str) -> Result<DelphiVdsRules> {
    let mut cursor = JsonCursor::new(text);
    cursor.expect(b'{')?;
    let mut schemas = Vec::new();
    let mut schema_uri = String::new();
    let mut version = String::new();
    let mut source = String::new();
    let mut saw_schemas = false;
    cursor.skip_ws();
    if cursor.peek() == Some(b'}') {
        cursor.pos += 1;
    } else {
        loop {
            let key = cursor.parse_string()?;
            cursor.expect(b':')?;
            if key == "schemas" {
                saw_schemas = true;
                cursor.expect(b'{')?;
                cursor.skip_ws();
                if cursor.peek() == Some(b'}') {
                    cursor.pos += 1;
                } else {
                    loop {
                        let id = cursor.parse_string()?;
                        cursor.expect(b':')?;
                        let schema_root = cursor.parse_value()?;
                        schemas.push(parse_vds_schema(path, &id, &schema_root)?);
                        cursor.skip_ws();
                        match cursor.peek() {
                            Some(b',') => {
                                cursor.pos += 1;
                            }
                            Some(b'}') => {
                                cursor.pos += 1;
                                break;
                            }
                            _ => return Err(cursor.scan_err("expected ',' or '}'")),
                        }
                    }
                }
            } else {
                let value = cursor.parse_value()?;
                match key.as_str() {
                    "$schema" => schema_uri = value.as_str().unwrap_or("").to_string(),
                    "version" => version = value.as_str().unwrap_or("").to_string(),
                    "source" => source = value.as_str().unwrap_or("").to_string(),
                    _ => {}
                }
            }
            cursor.skip_ws();
            match cursor.peek() {
                Some(b',') => {
                    cursor.pos += 1;
                }
                Some(b'}') => {
                    cursor.pos += 1;
                    break;
                }
                _ => return Err(cursor.scan_err("expected ',' or '}'")),
            }
        }
    }
    cursor.skip_ws();
    if cursor.pos != cursor.bytes.len() {
        return Err(cursor.scan_err("trailing characters after JSON value"));
    }
    if !saw_schemas {
        return Err(Error::Protocol("missing 'schemas' object".to_string()));
    }
    let licenses = attributions_for(&format!("{schema_uri} {version} {source}"));
    Ok(DelphiVdsRules {
        path: path.to_string(),
        schema: schema_uri,
        version,
        source,
        schemas,
        licenses,
    })
}

// ---------------------------------------------------------------------------
// Directory dataset, summaries and cross-catalog search
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct DelphiDidHit<'a> {
    pub catalog_key: &'a str,
    pub display_name: &'a str,
    pub universal: bool,
    pub did: &'a DelphiDid,
}

impl<'a> DelphiDidHit<'a> {
    pub fn to_json(&self) -> Json {
        let mut fields = vec![
            ("brand".into(), Json::String(self.catalog_key.to_string())),
            (
                "display_name".into(),
                Json::String(self.display_name.to_string()),
            ),
            ("universal".into(), Json::Bool(self.universal)),
        ];
        if let Json::Object(mut did_fields) = self.did.to_json() {
            fields.append(&mut did_fields);
        }
        Json::Object(fields)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelphiDtcHit<'a> {
    pub catalog_key: &'a str,
    pub catalog_name: &'a str,
    pub dtc: &'a DelphiDtc,
}

impl<'a> DelphiDtcHit<'a> {
    pub fn to_json(&self) -> Json {
        let mut fields = vec![
            ("catalog".into(), Json::String(self.catalog_key.to_string())),
            (
                "catalog_name".into(),
                Json::String(self.catalog_name.to_string()),
            ),
        ];
        if let Json::Object(mut dtc_fields) = self.dtc.to_json() {
            fields.append(&mut dtc_fields);
        }
        Json::Object(fields)
    }
}

/// Full parsed Delphi catalogue root (`catalogs/`).
#[derive(Clone, Debug, PartialEq)]
pub struct DelphiDataset {
    pub root: String,
    /// 81 vehicle-brand catalogues (cars/trucks + agricultural/marine/
    /// motorcycle/powersports), excluding shared bases and universal catalogs.
    pub brands: Vec<DelphiBrandCatalog>,
    /// `obd2-pids.json` and `uds-standard.json` (2 catalogues).
    pub universal: Vec<DelphiBrandCatalog>,
    /// 47 top-level `dtc-*.json` catalogues.
    pub dtc_catalogs: Vec<DelphiDtcCatalog>,
    /// 21 `ev-battery/<vendor>.json` files (underscore-prefixed metadata and
    /// fixture files such as `_manifest.json` / `_stub-test.json` skipped).
    pub ev_batteries: Vec<DelphiEvBattery>,
    pub wmi: Option<DelphiWmiCatalog>,
    /// Number of `_shared/*.json` base catalogues present.
    pub shared_bases: usize,
    /// `test-schema-v2.json` fixture was skipped.
    pub fixtures_skipped: usize,
    /// Whether `vin/vds-rules.json` exists (not parsed by the directory load;
    /// use [`load_delphi_vds_rules`] separately).
    pub vds_rules_present: bool,
}

impl DelphiDataset {
    pub fn brand_record_count(&self) -> usize {
        self.brands.iter().map(DelphiBrandCatalog::entry_count).sum()
    }

    pub fn brand_verified_count(&self) -> usize {
        self.brands
            .iter()
            .map(DelphiBrandCatalog::verified_count)
            .sum()
    }

    pub fn universal_record_count(&self) -> usize {
        self.universal
            .iter()
            .map(DelphiBrandCatalog::entry_count)
            .sum()
    }

    pub fn universal_verified_count(&self) -> usize {
        self.universal
            .iter()
            .map(DelphiBrandCatalog::verified_count)
            .sum()
    }

    pub fn dtc_count(&self) -> usize {
        self.dtc_catalogs.iter().map(|cat| cat.dtcs.len()).sum()
    }

    pub fn dtc_verified_count(&self) -> usize {
        self.dtc_catalogs
            .iter()
            .map(DelphiDtcCatalog::verified_count)
            .sum()
    }

    pub fn ev_field_count(&self) -> usize {
        self.ev_batteries.iter().map(|ev| ev.fields.len()).sum()
    }

    pub fn ev_phase1_field_count(&self) -> usize {
        self.ev_batteries
            .iter()
            .map(|ev| ev.phase1_fields.len())
            .sum()
    }

    pub fn ev_passive_field_count(&self) -> usize {
        self.ev_batteries
            .iter()
            .map(|ev| ev.passive_can_fields.len())
            .sum()
    }

    pub fn ev_unavailable_field_count(&self) -> usize {
        self.ev_batteries
            .iter()
            .map(|ev| ev.unavailable_fields.len())
            .sum()
    }

    pub fn ev_verified_count(&self) -> usize {
        self.ev_batteries
            .iter()
            .map(DelphiEvBattery::verified_count)
            .sum()
    }

    pub fn wmi_entry_count(&self) -> usize {
        self.wmi.as_ref().map(|wmi| wmi.entries.len()).unwrap_or(0)
    }

    pub fn licenses(&self) -> Vec<&'static str> {
        let mut licenses = Vec::new();
        for brand in self.brands.iter().chain(self.universal.iter()) {
            add_licenses(&mut licenses, &brand.licenses);
        }
        for catalog in &self.dtc_catalogs {
            add_licenses(&mut licenses, &catalog.licenses);
        }
        for ev in &self.ev_batteries {
            add_licenses(&mut licenses, &ev.licenses);
        }
        if let Some(wmi) = &self.wmi {
            add_licenses(&mut licenses, &wmi.licenses);
        }
        ordered_licenses(&licenses)
    }

    pub fn find_brand(&self, key: &str) -> Option<&DelphiBrandCatalog> {
        let wanted = key.trim();
        if wanted.is_empty() {
            return None;
        }
        self.brands.iter().find(|brand| {
            brand.manufacturer_key.eq_ignore_ascii_case(wanted)
                || path_stem(&brand.path).eq_ignore_ascii_case(wanted)
                || brand.display_name.eq_ignore_ascii_case(wanted)
        })
    }

    pub fn find_dtc(&self, key: &str) -> Option<&DelphiDtcCatalog> {
        let wanted = key.trim();
        if wanted.is_empty() {
            return None;
        }
        let lower = wanted.to_ascii_lowercase();
        let bare = lower.strip_prefix("dtc-").unwrap_or(&lower);
        self.dtc_catalogs.iter().find(|catalog| {
            catalog.key.eq_ignore_ascii_case(bare)
                || catalog.key.eq_ignore_ascii_case(&lower)
                || catalog.name.eq_ignore_ascii_case(wanted)
                || path_file_name(&catalog.path).eq_ignore_ascii_case(&format!("{lower}.json"))
        })
    }

    pub fn find_ev_battery(&self, vendor: &str) -> Option<&DelphiEvBattery> {
        let wanted = vendor.trim();
        if wanted.is_empty() {
            return None;
        }
        self.ev_batteries.iter().find(|ev| {
            ev.vendor.eq_ignore_ascii_case(wanted)
                || path_stem(&ev.path).eq_ignore_ascii_case(wanted)
        })
    }

    /// Search DIDs across the 81 brand catalogues, then the 2 universal
    /// catalogues. `limit == 0` means unlimited.
    pub fn search_dids(&self, query: &str, limit: usize) -> Vec<DelphiDidHit<'_>> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for (universal, catalogs) in [(false, &self.brands), (true, &self.universal)] {
            for brand in catalogs {
                for did in &brand.dids {
                    if q.is_empty() || did.matches(&q) {
                        out.push(DelphiDidHit {
                            catalog_key: &brand.manufacturer_key,
                            display_name: &brand.display_name,
                            universal,
                            did,
                        });
                        if limit > 0 && out.len() >= limit {
                            return out;
                        }
                    }
                }
            }
        }
        out
    }

    /// Search DIDs inside one brand selected by manufacturer key/file stem.
    pub fn search_brand_dids(&self, key: &str, query: &str, limit: usize) -> Vec<&DelphiDid> {
        match self.find_brand(key) {
            Some(brand) => brand.search_dids(query, limit),
            None => Vec::new(),
        }
    }

    /// Look up a DTC code across all 47 catalogues (deduplicated catalog
    /// hits; duplicate code rows within one catalogue are all returned).
    pub fn lookup_dtc(&self, code: &str) -> Vec<DelphiDtcHit<'_>> {
        let mut out = Vec::new();
        for catalog in &self.dtc_catalogs {
            for dtc in catalog.lookup_all(code) {
                out.push(DelphiDtcHit {
                    catalog_key: &catalog.key,
                    catalog_name: &catalog.name,
                    dtc,
                });
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        let brand_index = Json::Array(
            self.brands
                .iter()
                .map(DelphiBrandCatalog::summary_json)
                .collect(),
        );
        let dtc_index = Json::Array(
            self.dtc_catalogs
                .iter()
                .map(DelphiDtcCatalog::summary_json)
                .collect(),
        );
        Json::Object(vec![
            ("root".into(), Json::String(self.root.clone())),
            ("brands".into(), num_json(self.brands.len())),
            ("brand_records".into(), num_json(self.brand_record_count())),
            (
                "brand_records_verified".into(),
                num_json(self.brand_verified_count()),
            ),
            ("universal_catalogs".into(), num_json(self.universal.len())),
            (
                "universal_records".into(),
                num_json(self.universal_record_count()),
            ),
            (
                "universal_records_verified".into(),
                num_json(self.universal_verified_count()),
            ),
            ("dtc_catalogs".into(), num_json(self.dtc_catalogs.len())),
            ("dtcs".into(), num_json(self.dtc_count())),
            ("dtcs_verified".into(), num_json(self.dtc_verified_count())),
            ("ev_batteries".into(), num_json(self.ev_batteries.len())),
            ("ev_fields".into(), num_json(self.ev_field_count())),
            (
                "ev_phase1_fields".into(),
                num_json(self.ev_phase1_field_count()),
            ),
            (
                "ev_passive_can_fields".into(),
                num_json(self.ev_passive_field_count()),
            ),
            (
                "ev_unavailable_fields".into(),
                num_json(self.ev_unavailable_field_count()),
            ),
            ("ev_verified".into(), num_json(self.ev_verified_count())),
            ("wmi_entries".into(), num_json(self.wmi_entry_count())),
            ("shared_bases".into(), num_json(self.shared_bases)),
            ("fixtures_skipped".into(), num_json(self.fixtures_skipped)),
            (
                "vds_rules_present".into(),
                Json::Bool(self.vds_rules_present),
            ),
            ("licenses".into(), Json::Array(
                self.licenses()
                    .into_iter()
                    .map(|licence| Json::String(licence.to_string()))
                    .collect(),
            )),
            ("brand_index".into(), brand_index),
            ("dtc_index".into(), dtc_index),
        ])
    }
}

fn sorted_json_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn count_json_files(dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    sorted_json_files(dir).map(|files| files.len()).unwrap_or(0)
}

fn is_dtc_catalog_root(root: &Json) -> bool {
    root.get("dtcs")
        .and_then(Json::as_array)
        .is_some()
        && root
            .get("$schema")
            .and_then(Json::as_str)
            .is_some_and(|schema| schema.contains("dtc-catalog"))
}

/// Load the whole `catalogs/` directory: 81 brand catalogues, 2 universal
/// catalogues, 47 DTC catalogues, 21 EV battery files and `vin/wmi.json`.
/// Does not parse the 29 MB `vin/vds-rules.json`; see [`load_delphi_vds_rules`].
pub fn load_delphi_dataset(root: &str) -> Result<DelphiDataset> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("{root}: catalogs directory not found")));
    }
    let mut brands = Vec::new();
    let mut universal = Vec::new();
    let mut dtc_catalogs = Vec::new();
    let mut fixtures_skipped = 0usize;

    for path in sorted_json_files(base)? {
        let path_str = path.to_string_lossy().to_string();
        let text = read_text(&path_str)?;
        let root_json = parse_json_text(&path_str, &text)?;
        let file_name = path_file_name(&path_str);
        if is_dtc_catalog_root(&root_json) {
            dtc_catalogs.push(parse_delphi_dtcs_root(&path_str, &root_json)?);
            continue;
        }
        let Some(key) = root_json.get("manufacturer_key").and_then(Json::as_str) else {
            continue;
        };
        if file_name == "test-schema-v2.json" || key == "SCHEMA_V2_FIXTURE" {
            fixtures_skipped += 1;
            continue;
        }
        if file_name == "obd2-pids.json" || file_name == "uds-standard.json" || matches!(key, "OBD2" | "UDS") {
            universal.push(parse_delphi_brand_root(&path_str, &root_json)?);
            continue;
        }
        let is_oem_schema = root_json
            .get("$schema")
            .and_then(Json::as_str)
            .is_some_and(|schema| schema.contains("oem-catalog-v2"));
        if is_oem_schema || !file_name.starts_with("test-") {
            brands.push(parse_delphi_brand_root(&path_str, &root_json)?);
        }
    }

    for class_dir in ["agricultural", "marine", "motorcycle", "powersports"] {
        let dir = base.join(class_dir);
        if !dir.is_dir() {
            continue;
        }
        for path in sorted_json_files(&dir)? {
            let path_str = path.to_string_lossy().to_string();
            let text = read_text(&path_str)?;
            let root_json = parse_json_text(&path_str, &text)?;
            if root_json.get("manufacturer_key").and_then(Json::as_str).is_some() {
                brands.push(parse_delphi_brand_root(&path_str, &root_json)?);
            }
        }
    }

    let shared_bases = count_json_files(&base.join("_shared"));

    let mut ev_batteries = Vec::new();
    let ev_dir = base.join("ev-battery");
    if ev_dir.is_dir() {
        for path in sorted_json_files(&ev_dir)? {
            let file_name = path_file_name(&path.to_string_lossy());
            if file_name.starts_with('_') {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            ev_batteries.push(load_delphi_ev_battery(&path_str)?);
        }
    }

    let wmi_path = base.join("vin").join("wmi.json");
    let wmi = if wmi_path.is_file() {
        Some(load_delphi_wmi(&wmi_path.to_string_lossy())?)
    } else {
        None
    };
    let vds_rules_present = base.join("vin").join("vds-rules.json").is_file();

    Ok(DelphiDataset {
        root: root.to_string(),
        brands,
        universal,
        dtc_catalogs,
        ev_batteries,
        wmi,
        shared_bases,
        fixtures_skipped,
        vds_rules_present,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogs_dir() -> Option<String> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [
            manifest.join("../../data/global/erdesigns-delphi-obd/catalogs"),
            PathBuf::from("data/global/erdesigns-delphi-obd/catalogs"),
            PathBuf::from("../../data/global/erdesigns-delphi-obd/catalogs"),
        ]
        .into_iter()
        .find(|path| path.is_dir())
        .map(|path| path.to_string_lossy().to_string())
    }

    fn join(dir: &str, rel: &str) -> String {
        format!("{dir}/{rel}")
    }

    #[test]
    fn attributions_cover_required_upstream_licences() {
        assert_eq!(attributions_for("OBDb/BMW signalset (CC BY-SA 4.0)"), vec![LICENSE_OBDB]);
        assert_eq!(
            attributions_for("python-obd (GPL-2.0+) codes.py, SAE J2012 generic text"),
            vec![LICENSE_PYTHON_OBD]
        );
        assert_eq!(
            attributions_for("Wal33D/dtc-database (MIT) data/source-data/p_codes.txt"),
            vec![LICENSE_WAL33D]
        );
        assert_eq!(
            attributions_for("Additional entries merged from vininfo (BSD-3-Clause)"),
            vec![LICENSE_VININFO]
        );
        let all = attributions_for(
            "OBDb SAEJ1979 (CC BY-SA 4.0) + python-OBD + Wal33D/dtc-database + vininfo",
        );
        assert_eq!(
            all,
            vec![
                LICENSE_OBDB,
                LICENSE_PYTHON_OBD,
                LICENSE_WAL33D,
                LICENSE_VININFO
            ]
        );
        assert!(attributions_for("esys-community").is_empty());
    }

    #[test]
    fn real_brand_parser_counts_provenance_and_search() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        let bmw = load_delphi_brand(&join(&dir, "bmw.json")).expect("parse bmw brand");
        assert_eq!(bmw.manufacturer_key, "BMW");
        assert_eq!(bmw.display_name, "Bayerische Motoren Werke");
        assert_eq!(bmw.version, Some(2));
        assert_eq!(
            bmw.applicable_wmis,
            vec!["WBA", "WBS", "WBY", "WMW", "5UX", "4US"]
        );
        assert_eq!(bmw.extends.as_deref(), Some("_shared/dtc-extended-generic.json"));
        assert_eq!(bmw.default_source, "bimmer-utility / esys-community");
        assert_eq!(
            (
                bmw.ecus.len(),
                bmw.dids.len(),
                bmw.routines.len(),
                bmw.coding_blocks.len(),
                bmw.adaptations.len(),
                bmw.actuator_tests.len(),
                bmw.live_pids.len(),
                bmw.dtc_extended_data.len(),
            ),
            (140, 2177, 203, 43, 198, 151, 69, 3856)
        );
        assert_eq!(bmw.entry_count(), 6837);
        // Raw verified semantics: all 2,177 BMW DIDs carry verified:false.
        assert_eq!(bmw.verified_count(), 0);
        assert!(bmw.dids.iter().all(|did| !did.provenance.verified));
        assert_eq!(bmw.licenses, vec![LICENSE_OBDB]);

        let did = bmw.find_did(0xF100).expect("BMW 0xF100");
        assert_eq!(did.name, "i_stufe_werks");
        assert_eq!(did.description, "Factory I-Stufe (build version, ASCII)");
        assert_eq!(did.ecu_address, Some(0x10));
        assert_eq!(did.provenance.source, "esys-community");
        assert!(!did.provenance.verified);
        assert_eq!(
            did.decoder.as_ref().map(|decoder| decoder.kind.as_str()),
            Some("ascii")
        );
        assert!(did.matches("i_stufe_werks"));
        assert!(did.matches("f100"));

        // OBDb-sourced BMW DID stays unverified; licence is recognised.
        let odometer = bmw.find_did(0x1700).expect("BMW 0x1700");
        assert_eq!(odometer.name, "odometer_variant");
        assert_eq!(
            odometer.provenance.source,
            "OBDb/BMW signalset (CC BY-SA 4.0)"
        );
        assert!(odometer.provenance.licenses.contains(&LICENSE_OBDB));
        assert!(!odometer.provenance.verified);
        assert_eq!(
            bmw.dids
                .iter()
                .filter(|entry| entry.provenance.source.contains("OBDb/BMW"))
                .count(),
            109
        );

        let first_ecu = &bmw.ecus[0];
        assert_eq!((first_ecu.address, first_ecu.name.as_str()), (0x12, "dme"));
        assert_eq!(first_ecu.common_name.as_deref(), Some("DME — Engine ECU"));
        let routine = &bmw.routines[0];
        assert_eq!((routine.id, routine.name.as_str()), (0x0F03, "fa_write"));
        assert!(!routine.provenance.verified);
        let coding = &bmw.coding_blocks[0];
        assert_eq!((coding.did, coding.payload_size), (0xC100, 3));
        assert_eq!(coding.fields.len(), 13);
        assert_eq!(coding.fields[0].name, "window_one_touch_up");
        assert_eq!(coding.fields[0].kind, "bit");
        assert_eq!(coding.fields[0].byte_offset, 0);
        assert_eq!(coding.fields[0].bit_offset, Some(0));
        assert_eq!(coding.fields[0].default.as_deref(), Some("1"));
        let adaptation = &bmw.adaptations[0];
        assert_eq!(
            (adaptation.channel, adaptation.name.as_str(), adaptation.kind.as_str()),
            (0x0100, "dme_idle_target_rpm", "uint16_be")
        );
        assert_eq!(adaptation.min, Some(600));
        assert_eq!(adaptation.max, Some(1200));
        assert_eq!(adaptation.default, Some(800));
        assert_eq!(adaptation.unit.as_deref(), Some("rpm"));
        let actuator = &bmw.actuator_tests[0];
        assert_eq!((actuator.id, actuator.name.as_str()), (0x0300, "dme_throttle_motor"));
        assert_eq!(actuator.duration_ms, Some(5000));
        let live = &bmw.live_pids[0];
        assert_eq!((live.pid, live.name.as_str()), (0x4000, "live_engine_rpm"));
        assert_eq!(live.mode.as_deref(), Some("service22"));
        let extended = &bmw.dtc_extended_data[0];
        assert_eq!(
            (extended.code.as_str(), extended.record, extended.kind.as_deref()),
            ("B1044", 0x01, Some("occurrence_counter"))
        );
        assert!(!extended.provenance.verified);

        // Search helper smoke.
        let hits = bmw.search_dids("i_stufe", 10);
        assert!(hits.len() >= 2, "expected both i_stufe DIDs");
        assert_eq!(hits[0].did, 0xF100);
        assert_eq!(bmw.search_dids("i_stufe", 1).len(), 1);
        assert_eq!(bmw.search_dids("0xF100", 0).len(), 1);
        assert_eq!(bmw.search_dids("odometer_variant", 0).len(), 1);
        assert_eq!(bmw.search_dids("ascii", 0).len(), bmw.dids.iter().filter(|d| d.decoder.as_ref().is_some_and(|x| x.kind == "ascii")).count());
        assert_eq!(bmw.search_dids("", 3).len(), 3);
        assert_eq!(search_dids(&bmw, "i_stufe_werks", 5).first().map(|d| d.did), Some(0xF100));
        assert_eq!(bmw.search_dids("zzzz-no-such-did", 5).len(), 0);

        // Other real brands / classes and inheritance metadata.
        let vw = load_delphi_brand(&join(&dir, "vw.json")).expect("parse vw brand");
        assert_eq!(vw.manufacturer_key, "VAG");
        assert_eq!(vw.entry_count(), 9341);
        assert_eq!(vw.dids.len(), 4856);
        assert_eq!(vw.live_pids.len(), 437);
        assert_eq!(vw.dtc_extended_data.len(), 2310);
        assert_eq!(vw.verified_count(), 0);
        assert!(vw.licenses.contains(&LICENSE_OBDB));
        assert_eq!(vw.extends.as_deref(), Some("_shared/dtc-extended-generic.json"));

        let dacia = load_delphi_brand(&join(&dir, "dacia.json")).expect("parse dacia");
        assert_eq!(dacia.extends.as_deref(), Some("renault.json"));
        assert_eq!(dacia.entry_count(), 347);
        assert_eq!(dacia.dids.len(), 312);

        let mg = load_delphi_brand(&join(&dir, "mg.json")).expect("parse mg");
        assert_eq!(mg.manufacturer_key, "SAIC-MG");
        assert_eq!(mg.entry_count(), 145);
        assert!(mg.default_source.contains("OBDb/MG"));
        assert!(mg.licenses.contains(&LICENSE_OBDB));

        let agco = load_delphi_brand(&join(&dir, "agricultural/agco.json")).expect("parse agco");
        assert_eq!(agco.manufacturer_key, "AGCO");
        assert_eq!(agco.entry_count(), 101);
        assert_eq!(agco.ecus.len(), 1);
        assert_eq!(agco.dids.len(), 96);
        assert_eq!(agco.dtc_extended_data.len(), 4);

        let summary = bmw.summary_json();
        assert_eq!(summary.get("manufacturer_key").and_then(Json::as_str), Some("BMW"));
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(6837));
        assert_eq!(summary.get("verified").and_then(Json::as_u32), Some(0));
        assert!(summary.get("licenses").and_then(Json::as_array).is_some());
    }

    #[test]
    fn real_dtc_catalogs_preserve_verified_and_lookup() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        let bmw = load_delphi_dtcs(&join(&dir, "dtc-bmw.json")).expect("parse dtc-bmw");
        assert_eq!(bmw.key, "bmw");
        assert_eq!(bmw.dtcs.len(), 265);
        assert_eq!(bmw.verified_count(), 0);
        assert!(bmw.dtcs.iter().all(|dtc| !dtc.provenance.verified));
        let b7 = bmw.lookup("b7f8a").expect("B7F8A lookup case-insensitive");
        assert_eq!(b7.code, "B7F8A");
        assert_eq!(b7.severity.as_deref(), Some("warning"));
        assert!(b7.description.contains("Tire Pressure Indicator"));
        assert!(!b7.provenance.verified);
        // Entry omitted `source`, so effective source is default_source.
        assert_eq!(
            b7.provenance.source,
            "BMW E-Sys / NCS-Expert community DTCs"
        );
        assert!(bmw.licenses.contains(&LICENSE_WAL33D));
        let p0492 = bmw.lookup("P0492").expect("P0492");
        assert_eq!(p0492.possible_causes.len(), 2);
        assert_eq!(p0492.symptoms.len(), 2);
        assert_eq!(p0492.repair_guidance.len(), 5);
        assert_eq!(p0492.monitor_type.as_deref(), Some("continuous"));
        assert_eq!(p0492.freeze_frame_relevant, Some(true));
        assert!(!p0492.provenance.verified);
        assert_eq!(bmw.lookup("NO_SUCH_CODE"), None);
        assert_eq!(bmw.search("tire pressure", 5).len(), 1);
        assert_eq!(bmw.search("warning", 0).len(), bmw.dtcs.iter().filter(|d| d.severity.as_deref() == Some("warning")).count());

        let iso = load_delphi_dtcs(&join(&dir, "dtc-iso-15031.json")).expect("parse dtc-iso");
        assert_eq!(iso.key, "iso-15031");
        assert_eq!(iso.name, "ISO 15031-6 / SAE J2012 generic DTCs");
        assert_eq!(iso.dtcs.len(), 9076);
        assert_eq!(iso.verified_count(), 528);
        assert_eq!(iso.dtcs.len() - iso.verified_count(), 8548);
        assert!(iso.licenses.contains(&LICENSE_PYTHON_OBD));
        assert!(iso.licenses.contains(&LICENSE_WAL33D));
        let p0100 = iso.lookup("P0100").expect("P0100");
        assert!(p0100.provenance.verified, "raw verified:true preserved for P0100");
        assert!(p0100.description.contains("Mass Air Flow Sensor"));
        let p0101 = iso.lookup("P0101").expect("P0101");
        assert!(p0101.provenance.verified);
        // A Wal33D-sourced entry is unverified in the raw data.
        let wal_entry = iso
            .dtcs
            .iter()
            .find(|dtc| dtc.provenance.source.contains("Wal33D"))
            .expect("Wal33D-sourced entry");
        assert!(!wal_entry.provenance.verified);
        assert_eq!(
            iso.dtcs.iter().filter(|dtc| dtc.provenance.verified).count(),
            528
        );

        // Load all 47 DTC catalogues from the directory and verify totals.
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .expect("read catalogs dir")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("dtc-") && name.ends_with(".json"))
            })
            .collect();
        files.sort();
        assert_eq!(files.len(), 47);
        let mut total = 0usize;
        let mut verified = 0usize;
        let mut verified_outside_iso = 0usize;
        for path in files {
            let catalog = load_delphi_dtcs(&path.to_string_lossy()).expect("load dtc catalog");
            total += catalog.dtcs.len();
            verified += catalog.verified_count();
            if catalog.key != "iso-15031" {
                verified_outside_iso += catalog.verified_count();
            }
        }
        assert_eq!(total, 12_864);
        assert_eq!(verified, 528);
        assert_eq!(verified_outside_iso, 0);
    }

    #[test]
    fn real_wmi_catalog_lookup_and_vininfo_provenance() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        let wmi = load_delphi_wmi(&join(&dir, "vin/wmi.json")).expect("parse wmi.json");
        assert_eq!(wmi.entries.len(), 914);
        assert_eq!(wmi.exact3_count(), 853);
        assert_eq!(wmi.prefix2_count(), 61);
        assert_eq!(wmi.verified_count(), 0);
        assert!(wmi.entries.iter().all(|entry| !entry.verified));
        assert_eq!(wmi.spec, "ISO 3780 (WMI)");
        assert!(wmi.description.contains("vininfo"));
        assert!(wmi.description.contains("unverified against NHTSA vPIC"));
        assert_eq!(wmi.licenses, vec![LICENSE_VININFO]);
        assert!(wmi.provenance.source.contains("vininfo"));
        assert!(!wmi.provenance.verified);
        assert!(wmi.provenance.licenses.contains(&LICENSE_VININFO));

        let exact = lookup_wmi(&wmi, "WBA").expect("WBA");
        assert_eq!(exact.entry.wmi, "WBA");
        assert_eq!(exact.entry.name, "BMW");
        assert_eq!(exact.kind, DelphiWmiMatchKind::Exact);
        assert!(!exact.entry.verified);
        assert_eq!(exact.kind.as_str(), "exact");

        let from_vin = wmi.lookup("wba8e9g50gnt12345").expect("VIN prefix lookup");
        assert_eq!(from_vin.entry.name, "BMW");
        assert_eq!(from_vin.kind, DelphiWmiMatchKind::Exact);
        assert_eq!(wmi.lookup("WBS").map(|hit| hit.entry.name.as_str()), Some("BMW"));
        assert_eq!(wmi.lookup("VF1").map(|hit| hit.entry.name.as_str()), Some("Renault"));
        assert_eq!(wmi.lookup("UU1").map(|hit| hit.entry.name.as_str()), Some("Dacia"));
        assert_eq!(wmi.lookup("5YJ").map(|hit| hit.entry.name.as_str()), Some("Tesla"));
        assert_eq!(wmi.lookup("KMH").map(|hit| hit.entry.name.as_str()), Some("Genesis"));

        // Exact 3-char WMI takes precedence over 2-char prefix fallback.
        let honda = wmi.lookup("19X").expect("19X exact");
        assert_eq!(honda.entry.name, "Honda");
        assert_eq!(honda.kind, DelphiWmiMatchKind::Exact);
        let honda_vin = wmi.lookup("19XABC12345678901").expect("VIN 19X");
        assert_eq!(honda_vin.entry.name, "Honda");
        assert_eq!(honda_vin.kind, DelphiWmiMatchKind::Exact);
        let acura_prefix = wmi.lookup("19Z").expect("19Z falls back to 19 prefix");
        assert_eq!(acura_prefix.entry.wmi, "19");
        assert_eq!(acura_prefix.entry.name, "Acura");
        assert_eq!(acura_prefix.kind, DelphiWmiMatchKind::Prefix2);
        let prefix_query = wmi.lookup("19").expect("19 prefix");
        assert_eq!(prefix_query.entry.name, "Acura");
        assert_eq!(prefix_query.kind, DelphiWmiMatchKind::Prefix2);

        let dodge = wmi.lookup("1B9").expect("1B9 falls back to 1B");
        assert_eq!(dodge.entry.wmi, "1B");
        assert_eq!(dodge.entry.name, "Dodge");
        assert_eq!(dodge.kind, DelphiWmiMatchKind::Prefix2);
        let ford = wmi.lookup("1F").expect("1F prefix");
        assert_eq!(ford.entry.name, "Ford");
        assert_eq!(ford.kind, DelphiWmiMatchKind::Prefix2);

        assert!(wmi.lookup("").is_none());
        assert!(wmi.lookup("W").is_none());
        assert!(wmi.lookup("ZZZ").is_none());

        // Duplicate source rows are preserved in order.
        let all = wmi.lookup_all("YT9");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Koenigsegg");
        assert_eq!(all[1].name, "Carvia");
        assert_eq!(wmi.lookup("YT9").map(|hit| hit.entry.name.as_str()), Some("Koenigsegg"));
        assert_eq!(wmi.search("bmw", 0).len(), 17);
        assert_eq!(wmi.search("bmw", 1).len(), 1);

        let json = exact.to_json();
        assert_eq!(json.get("wmi").and_then(Json::as_str), Some("WBA"));
        assert_eq!(json.get("verified"), Some(&Json::Bool(false)));
        let summary = wmi.summary_json();
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(914));
        assert_eq!(summary.get("verified").and_then(Json::as_u32), Some(0));
    }

    #[test]
    fn real_ev_battery_and_simulator_smoke() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        let vw = load_delphi_ev_battery(&join(&dir, "ev-battery/vw.json")).expect("parse vw ev");
        assert_eq!(vw.vendor, "vw");
        assert!(vw.label.contains("VW e-Up"));
        assert_eq!(vw.ecu.request_id, Some(0x7E5));
        assert_eq!(vw.ecu.response_id, Some(0x7ED));
        assert_eq!(vw.ecu.addressing.as_deref(), Some("ISOTP_NORMAL"));
        assert_eq!(vw.fields.len(), 229);
        assert_eq!(vw.phase1_fields.len(), 0);
        assert_eq!(vw.passive_can_fields.len(), 0);
        assert_eq!(vw.verified_count(), 0);
        assert!(vw.all_fields().all(|field| !field.provenance.verified));
        assert_eq!(
            vw.all_fields().filter(|field| field.array).count(),
            217
        );

        let pack_voltage = vw.field_named("pack_voltage").expect("pack_voltage");
        assert_eq!(pack_voltage.service_hex.as_deref(), Some("0x22"));
        assert_eq!(pack_voltage.service, Some(0x22));
        assert_eq!(pack_voltage.did_hex.as_deref(), Some("0x1E3B"));
        assert_eq!(pack_voltage.did, Some(0x1E3B));
        assert_eq!(pack_voltage.offset, Some(0));
        assert_eq!(pack_voltage.length, Some(2));
        assert_eq!(pack_voltage.scale, Some(0.25));
        assert_eq!(pack_voltage.offset_value, Some(0.0));
        assert_eq!(pack_voltage.unit.as_deref(), Some("V"));
        assert!(pack_voltage.provenance.source.contains("OVMS"));
        let soc = vw.field_named("soc").expect("soc");
        assert_eq!(soc.did, Some(0x028C));
        assert_eq!(soc.scale, Some(0.4));
        let cell_voltages = vw.field_named("cell_voltages").expect("cell_voltages");
        assert!(cell_voltages.array);
        assert_eq!(cell_voltages.element_size, Some(2));
        assert_eq!(cell_voltages.min_model_year, Some(2013));
        assert_eq!(cell_voltages.max_model_year, Some(2019));
        assert_eq!(vw.fields_for_service(0x22).len(), 229);

        // Grounded simulator smoke: TX 0x7E5 / RX 0x7ED and DID 0x1E3B all
        // come from the parsed VW EV battery catalogue (not invented).
        let request_id = vw.ecu.request_id.expect("grounded VW EV request id");
        let response_id = vw.ecu.response_id.expect("grounded VW EV response id");
        let did = pack_voltage.did.expect("grounded VW EV DID");
        assert_eq!((request_id, response_id, did), (0x7E5, 0x7ED, 0x1E3B));
        let response = crate::ddt4all_ecu::simulate_read_did(request_id, response_id, did)
            .expect("simulate_read_did on grounded VW EV battery DID");
        assert!(!response.is_empty());
        let soc_response = crate::ddt4all_ecu::simulate_read_did(
            request_id,
            response_id,
            soc.did.expect("grounded soc DID"),
        )
        .expect("simulate_read_did on grounded VW soc DID");
        assert!(!soc_response.is_empty());

        // BMW EV catalogue: extended addressing and field-level ECU overrides.
        let bmw = load_delphi_ev_battery(&join(&dir, "ev-battery/bmw.json")).expect("parse bmw ev");
        assert_eq!(bmw.vendor, "bmw");
        assert_eq!(bmw.fields.len(), 9);
        assert_eq!(bmw.ecu.request_id, Some(0x6F1));
        assert_eq!(bmw.ecu.response_id, Some(0x607));
        assert_eq!(bmw.ecu.addressing.as_deref(), Some("ISOTP_EXTADR"));
        assert_eq!(bmw.ecu.extended_target, Some(0x07));
        assert_eq!(bmw.ecu.extended_tester, Some(0xF1));
        assert_eq!(bmw.unavailable_fields.len(), 3);
        assert_eq!(bmw.fields_for_service(0x22).len(), 9);
        let capacity = bmw.field_named("capacity_remaining_ah").expect("capacity");
        assert_eq!(capacity.did, Some(0x6335));
        assert_eq!(capacity.scale, Some(0.001));
        assert_eq!(capacity.unit.as_deref(), Some("Ah"));
        let range = bmw.field_named("range_km").expect("range_km");
        assert_eq!(range.did, Some(0x402B));
        assert_eq!(range.ecu_request_id, Some(0x6F1));
        assert_eq!(range.ecu_response_id, Some(0x612));
        assert_eq!(range.ecu_extended_target, Some(0x12));
        assert!(bmw.all_fields().all(|field| !field.provenance.verified));

        // MG fields cite OBDb source URLs -> OBDb attribution.
        let mg = load_delphi_ev_battery(&join(&dir, "ev-battery/mg.json")).expect("parse mg ev");
        assert_eq!(mg.vendor, "mg");
        assert_eq!(mg.fields.len(), 7);
        assert_eq!(mg.ecu.request_id, Some(0x781));
        assert_eq!(mg.ecu.response_id, Some(0x789));
        assert!(mg.licenses.contains(&LICENSE_OBDB));
        assert!(mg.all_fields().all(|field| !field.provenance.verified));

        let summary = vw.summary_json();
        assert_eq!(summary.get("vendor").and_then(Json::as_str), Some("vw"));
        assert_eq!(summary.get("fields").and_then(Json::as_u32), Some(229));
        assert_eq!(summary.get("verified").and_then(Json::as_u32), Some(0));
    }

    #[test]
    fn real_vds_rules_streaming_parse_and_lookup() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        // Load the 29 MB file once for this test.
        let rules = load_delphi_vds_rules(&join(&dir, "vin/vds-rules.json"))
            .expect("parse vds-rules.json");
        assert_eq!(rules.version, "vPIC_2026_04");
        assert!(rules.source.contains("NHTSA vPIC"));
        assert_eq!(rules.schemas.len(), 24_158);
        assert_eq!(rules.wmi_ref_count(), 38_460);
        assert_eq!(rules.pattern_count(), 398_670);
        assert_eq!(rules.schemas[0].id, "vPIC.VinSchema.10000");
        assert_eq!(
            rules.schemas[0].wmis[0],
            DelphiVdsWmiRef {
                wmi: "5WE".into(),
                year_from: Some(2014),
                year_to: Some(2014),
            }
        );
        assert_eq!(rules.schemas[0].patterns[0].keys, "AJ");

        let matches = rules.lookup("5WE", "AJ1234", Some(2014));
        assert!(!matches.is_empty());
        assert!(matches.iter().all(|m| m.schema_id == "vPIC.VinSchema.10000"));
        assert!(matches
            .iter()
            .any(|m| m.field == "BodyClass" && m.value == "Incomplete"));
        assert!(matches
            .iter()
            .any(|m| m.field == "DriveType" && m.value == "4x2"));

        // Year-range filter: same WMI/VDS under 2015 hits schema 10007, not 10000.
        let year_2015 = rules.lookup("5WE", "AJ1234", Some(2015));
        assert!(!year_2015.is_empty());
        assert!(year_2015
            .iter()
            .all(|m| m.schema_id != "vPIC.VinSchema.10000"));
        assert!(year_2015
            .iter()
            .all(|m| m.schema_id == "vPIC.VinSchema.10007"));

        // Char-class wildcard: 1HS / CD1234 / 2015 -> Truck-Tractor.
        let class_match = rules.lookup("1HS", "CD1234", Some(2015));
        assert!(class_match
            .iter()
            .any(|m| m.field == "BodyClass" && m.value == "Truck-Tractor"));

        // Full 17-char VIN path resolves year char 'E' (2014) to schema 10000.
        let vin_matches = rules.lookup_vin("5WEAJ1234E1123456", None);
        assert!(vin_matches
            .iter()
            .any(|m| m.schema_id == "vPIC.VinSchema.10000"
                && m.field == "BodyClass"
                && m.value == "Incomplete"));
        assert!(rules.lookup("1FA", "A12345", Some(2020)).is_empty());
        assert!(rules.lookup("", "AJ1234", None).is_empty());
        assert!(rules.lookup_vin("SHORT", None).is_empty());

        let summary = rules.summary_json();
        assert_eq!(summary.get("schemas").and_then(Json::as_u32), Some(24_158));
        assert_eq!(summary.get("patterns").and_then(Json::as_u32), Some(398_670));
        assert_eq!(summary.get("version").and_then(Json::as_str), Some("vPIC_2026_04"));
    }

    #[test]
    fn vds_wildcard_matcher_matches_pascal_semantics() {
        assert!(vds_keys_match("", "AJ1234"));
        assert!(vds_keys_match("AJ", "AJ1234"));
        assert!(!vds_keys_match("AK", "AJ1234"));
        assert!(vds_keys_match("******", "AJ1234"));
        assert!(vds_keys_match("***F", "ABCF12"));
        assert!(!vds_keys_match("***F", "ABCX12"));
        assert!(vds_keys_match("B[FMTZ]", "BM1234"));
        assert!(!vds_keys_match("B[FMTZ]", "BA1234"));
        assert!(vds_keys_match("C[DEHKNR-Z]", "CD1234"));
        assert!(vds_keys_match("C[DEHKNR-Z]", "CZ1234"));
        assert!(!vds_keys_match("C[DEHKNR-Z]", "CB1234"));
        assert!(vds_keys_match("[^A]", "B12345"));
        assert!(!vds_keys_match("[^A]", "A12345"));
        assert!(!vds_keys_match("AJ[", "AJ1234"));
        // Shorter VDS than keys fails; longer VDS with short keys is fine.
        assert!(!vds_keys_match("AJ12", "AJ1"));
        assert!(vds_keys_match("AJ", "AJ1234"));
    }

    #[test]
    fn real_dataset_counts_summary_search_and_dtcs() {
        let Some(dir) = catalogs_dir() else {
            return;
        };
        let dataset = load_delphi_dataset(&dir).expect("load delphi dataset");
        assert_eq!(dataset.brands.len(), 81);
        assert_eq!(dataset.universal.len(), 2);
        assert_eq!(dataset.dtc_catalogs.len(), 47);
        assert_eq!(dataset.ev_batteries.len(), 21);
        assert_eq!(dataset.shared_bases, 6);
        assert_eq!(dataset.fixtures_skipped, 1);
        assert!(dataset.vds_rules_present);
        assert_eq!(dataset.wmi_entry_count(), 914);
        assert_eq!(dataset.brand_record_count(), 75_442);
        assert_eq!(dataset.brand_verified_count(), 0);
        assert_eq!(dataset.universal_record_count(), 240);
        assert_eq!(dataset.universal_verified_count(), 112);
        assert_eq!(dataset.dtc_count(), 12_864);
        assert_eq!(dataset.dtc_verified_count(), 528);
        assert_eq!(dataset.ev_field_count(), 344);
        assert_eq!(dataset.ev_phase1_field_count(), 2);
        assert_eq!(dataset.ev_passive_field_count(), 2);
        assert_eq!(dataset.ev_unavailable_field_count(), 34);
        assert_eq!(dataset.ev_verified_count(), 0);
        assert_eq!(
            dataset.licenses(),
            vec![
                LICENSE_OBDB,
                LICENSE_PYTHON_OBD,
                LICENSE_WAL33D,
                LICENSE_VININFO
            ]
        );
        // Every brand entry across all 81 OEM catalogs is unverified.
        assert_eq!(
            dataset
                .brands
                .iter()
                .map(|brand| brand.dids.len())
                .sum::<usize>(),
            54_868
        );
        assert_eq!(
            dataset
                .brands
                .iter()
                .map(|brand| brand.routines.len())
                .sum::<usize>(),
            2_328
        );
        assert_eq!(
            dataset
                .brands
                .iter()
                .map(|brand| brand.ecus.len())
                .sum::<usize>(),
            2_975
        );

        let bmw = dataset.find_brand("BMW").expect("find BMW");
        assert_eq!(bmw.entry_count(), 6837);
        assert_eq!(dataset.find_brand("bmw").map(|b| b.manufacturer_key.as_str()), Some("BMW"));
        assert_eq!(dataset.find_brand("VAG").map(|b| b.manufacturer_key.as_str()), Some("VAG"));
        assert_eq!(dataset.find_brand("aston-martin").map(|b| b.manufacturer_key.as_str()), Some("ASTON_MARTIN"));
        assert_eq!(dataset.find_brand("agco").map(|b| b.manufacturer_key.as_str()), Some("AGCO"));
        assert!(dataset.find_brand("no-such-brand").is_none());

        let dtc_bmw = dataset.find_dtc("bmw").expect("find dtc bmw");
        assert_eq!(dtc_bmw.dtcs.len(), 265);
        assert_eq!(dataset.find_dtc("dtc-bmw").map(|c| c.key.as_str()), Some("bmw"));
        assert_eq!(dataset.find_dtc("ISO-15031").map(|c| c.key.as_str()), Some("iso-15031"));
        assert!(dataset.find_dtc("no-such-dtc").is_none());

        let ev_vw = dataset.find_ev_battery("vw").expect("find ev vw");
        assert_eq!(ev_vw.fields.len(), 229);
        assert_eq!(dataset.find_ev_battery("BMW").map(|e| e.vendor.as_str()), Some("bmw"));

        // Cross-catalog search and DTC lookup.
        let hits = dataset.search_dids("i_stufe_werks", 7);
        assert_eq!(hits.len(), 4);
        assert_eq!(dataset.search_dids("i_stufe_werks", 1).len(), 1);
        assert_eq!(hits[0].catalog_key, "BMW");
        assert_eq!(hits[0].did.name, "i_stufe_werks");
        assert!(!hits[0].universal);
        assert!(!hits[0].did.provenance.verified);
        assert_eq!(
            hits[0].to_json().get("verified"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            hits[0].to_json().get("brand").and_then(Json::as_str),
            Some("BMW")
        );
        // Universal catalog DIDs are searchable after brand catalogs.
        let universal_hits = dataset.search_dids("boot_software_identification", 5);
        assert!(universal_hits.iter().any(|hit| hit.universal));
        assert_eq!(dataset.search_brand_dids("BMW", "i_stufe", 5).len(), 5);
        assert_eq!(dataset.search_brand_dids("VAG", "i_stufe", 5).len(), 0);

        let dtc_hits = dataset.lookup_dtc("P0100");
        assert!(!dtc_hits.is_empty());
        assert!(dtc_hits.iter().any(|hit| hit.catalog_key == "iso-15031" && hit.dtc.provenance.verified));
        assert!(dtc_hits.iter().all(|hit| hit.dtc.code == "P0100"));
        assert_eq!(
            dtc_hits[0].to_json().get("catalog").and_then(Json::as_str),
            Some("iso-15031")
        );

        let summary = dataset.summary_json();
        assert_eq!(summary.get("brands").and_then(Json::as_u32), Some(81));
        assert_eq!(summary.get("brand_records").and_then(Json::as_u32), Some(75_442));
        assert_eq!(summary.get("brand_records_verified").and_then(Json::as_u32), Some(0));
        assert_eq!(summary.get("universal_catalogs").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("universal_records_verified").and_then(Json::as_u32), Some(112));
        assert_eq!(summary.get("dtc_catalogs").and_then(Json::as_u32), Some(47));
        assert_eq!(summary.get("dtcs").and_then(Json::as_u32), Some(12_864));
        assert_eq!(summary.get("dtcs_verified").and_then(Json::as_u32), Some(528));
        assert_eq!(summary.get("ev_batteries").and_then(Json::as_u32), Some(21));
        assert_eq!(summary.get("ev_fields").and_then(Json::as_u32), Some(344));
        assert_eq!(summary.get("ev_verified").and_then(Json::as_u32), Some(0));
        assert_eq!(summary.get("wmi_entries").and_then(Json::as_u32), Some(914));
        assert_eq!(summary.get("shared_bases").and_then(Json::as_u32), Some(6));
        assert_eq!(summary.get("vds_rules_present"), Some(&Json::Bool(true)));
        assert_eq!(
            summary.get("licenses").and_then(Json::as_array).map(|a| a.len()),
            Some(4)
        );
        assert_eq!(
            summary.get("brand_index").and_then(Json::as_array).map(|a| a.len()),
            Some(81)
        );
        assert_eq!(
            summary.get("dtc_index").and_then(Json::as_array).map(|a| a.len()),
            Some(47)
        );
    }

    #[test]
    fn malformed_inputs_return_errors() {
        assert!(parse_delphi_brand("bad.json", "not json").is_err());
        assert!(parse_delphi_brand("bad.json", "[]").is_err());
        assert!(parse_delphi_brand("bad.json", r#"{"version":2}"#).is_err());
        assert!(parse_delphi_brand(
            "bad.json",
            r#"{"manufacturer_key":"X","dids":[{"did":"zz","name":"bad"}]}"#
        )
        .is_err());
        assert!(parse_delphi_brand(
            "bad.json",
            r#"{"manufacturer_key":"X","dids":[{"did":"0x1000"}]}"#
        )
        .is_err());
        assert!(parse_delphi_brand(
            "bad.json",
            r#"{"manufacturer_key":"X","dids":[{"did":70000,"name":"too big"}]}"#
        )
        .is_err());
        assert!(parse_delphi_brand(
            "bad.json",
            r#"{"manufacturer_key":"X","dids":"nope"}"#
        )
        .is_err());
        assert!(parse_delphi_brand(
            "bad.json",
            r#"{"manufacturer_key":"X","coding_blocks":[{"did":"0x100","name":"c","payload_size":1,"fields":[{"name":"f"}]}]}"#
        )
        .is_err());
        assert!(load_delphi_brand("/no/such/delphi-brand.json").is_err());

        assert!(parse_delphi_dtcs("bad.json", "nope").is_err());
        assert!(parse_delphi_dtcs("bad.json", r#"{"name":"x"}"#).is_err());
        assert!(parse_delphi_dtcs("bad.json", r#"{"dtcs":"nope"}"#).is_err());
        assert!(parse_delphi_dtcs(
            "bad.json",
            r#"{"dtcs":[{"code":"P0001"}]}"#
        )
        .is_err());
        assert!(parse_delphi_dtcs(
            "bad.json",
            r#"{"dtcs":[{"code":"P0001","description":"ok","verified":"true"}]}"#
        )
        .is_ok());
        // A string "true" is not a boolean true and is never treated as verified.
        let weird = parse_delphi_dtcs(
            "bad.json",
            r#"{"dtcs":[{"code":"P0001","description":"ok","verified":"true"}]}"#,
        )
        .unwrap();
        assert!(!weird.dtcs[0].provenance.verified);
        assert!(load_delphi_dtcs("/no/such/dtc.json").is_err());

        assert!(parse_delphi_wmi("bad.json", r#"{}"#).is_err());
        assert!(parse_delphi_wmi("bad.json", r#"{"entries":{}}"#).is_err());
        assert!(parse_delphi_wmi(
            "bad.json",
            r#"{"entries":[{"wmi":"W","name":"short"}]}"#
        )
        .is_err());
        assert!(parse_delphi_wmi(
            "bad.json",
            r#"{"entries":[{"wmi":"WBA"}]}"#
        )
        .is_err());
        assert!(parse_delphi_wmi("bad.json", "[]").is_err());
        assert!(load_delphi_wmi("/no/such/wmi.json").is_err());

        assert!(parse_delphi_ev_battery("bad.json", r#"{"vendor":"vw"}"#).is_err());
        assert!(parse_delphi_ev_battery(
            "bad.json",
            r#"{"vendor":"vw","ecu":{},"fields":[{"field":"x","did_hex":"zz"}]}"#
        )
        .is_err());
        assert!(parse_delphi_ev_battery(
            "bad.json",
            r#"{"vendor":"vw","ecu":{},"fields":[{"field":"x","did_hex":"0x12345"}]}"#
        )
        .is_err());
        assert!(parse_delphi_ev_battery(
            "bad.json",
            r#"{"vendor":"vw","ecu":{},"fields":[]}"#
        )
        .is_ok());
        assert!(load_delphi_ev_battery("/no/such/ev.json").is_err());

        assert!(parse_delphi_vds_rules("bad.json", "not json").is_err());
        assert!(parse_delphi_vds_rules("bad.json", r#"{"version":"x"}"#).is_err());
        assert!(parse_delphi_vds_rules(
            "bad.json",
            r#"{"schemas":{"s1":{"wmis":[],"patterns":[]}}}"#
        )
        .is_ok());
        assert!(parse_delphi_vds_rules(
            "bad.json",
            r#"{"schemas":{"s1":{"wmis":[{"wmi":"WBA"}],"patterns":[{"field":"A","keys":"A"}]}}}"#
        )
        .is_ok());
        assert!(parse_delphi_vds_rules(
            "bad.json",
            r#"{"schemas":{"s1":{"wmis":[{"wmi":"WBA"}]}}}"#
        )
        .is_err());
        assert!(parse_delphi_vds_rules(
            "bad.json",
            r#"{"schemas":{"s1":{"wmis":[{"wmi":"WBA"}],"patterns":[{"field":"A","keys":"A"}]}}} trailing"#
        )
        .is_err());

        assert!(load_delphi_dataset("/no/such/delphi/catalogs").is_err());
    }
}
