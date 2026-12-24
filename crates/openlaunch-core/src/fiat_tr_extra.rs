//! WP10 lane `wp10-fiat-tr`: Fiat Turkey-group extra data parsers.
//!
//! All data is read from the local `data/stellantis/fiat_tr/` corpus only
//! (std-only Rust, no network, no new crates, no SQLite/binary parsing):
//!
//! * `parsed/fiat_fca_29bit_uds_pids.json` — 177 `danardi78` CSV PID rows
//!   (FCA 29-bit UDS headers `DA10F1` etc.), 51 `dixtone/GiuliaAndStelvioDPFMonitor`
//!   UDS/PID rows (`18DA10F1`, `18DA18F1`, `18DA60F1`, `18DA40F1`, `18DAC7F1`)
//!   and 55 `forum.clubalfa.it` raw `22xxxx` contexts.
//! * `parsed/fiat_proxi_bytes_verified.json` — 16 source-backed PROXI byte
//!   records (51, 65, 86, 107, 109, 115, 121, 123, 130, 132, 133, 136, 148,
//!   157, 160, 235); 8 `multi_source_confirmed` and 8 `forum_reported`.
//! * `parsed/opel_diesel_dpf_pids.json` — 5 Opel Astra J diesel DPF PID rows
//!   from `miery/ESP32-LGVL-OBD2-DPF-Monitor` (`ATSH7E0`).
//! * `ducato-x250-tr/docs/CAN_MESSAGES.md` — 6 markdown tables, 40 rows
//!   (2009 Ducato X250 bench-observed cluster frames).
//! * `ducato-2023-tr/docs/CAN_MESSAGES.md` — 12 markdown tables, 71 rows
//!   (2023 Ducato dual-bus 125k/500k bench-observed cluster frames).
//! * `dpf-monitor/compatibile_ecu.txt` — Bosch EDC16C39 CF4/EOBD 1.9/2.4
//!   compatibility list, 19 vehicle rows.
//! * `parsed/fiat_nuova_tipo_pdf_extracts.md` — 30 extracted blocks from
//!   the official Fiat Nuova Tipo / Egea (356) electronic systems manual.
//! * `parsed/marelli_kalkofen_ecus.txt` — 541 Magneti Marelli `MJD`/`IAW`
//!   catalog lines (54 MJD-only, 418 IAW-only, 69 both; 146 MJD tokens,
//!   655 IAW tokens).
//! * `suzuki-passthru-pro/suzuki_{models,identity,live,dtc}.generated.h` —
//!   grounded `D13A` / 1.3 MultiJet index summary: 1,633 model rows
//!   (25 D13A rows / 119 D13A occurrences in the actual local file),
//!   4,053 identity rows (31 D13A rows / 76 occurrences), 22 DPF live-data
//!   rows (out of 6,332 live specs) and 39 DPF DTC definitions (out of
//!   18,246 DTC definitions).
//!
//! ## Provenance contract
//!
//! Every parsed record and every JSON object returned by this module carries:
//! `source` (exact repo-relative file path or upstream identifier), `license`
//! (known repo/document license, else `"unspecified"`), `confidence` (one of
//! `oem_manual`, `multi_source_confirmed`, `forum_reported`,
//! `imported_unverified`) and `vehicle_verified: false` **always**. No record
//! is ever marked vehicle-verified; these are imported definitions only and
//! must still be tested on real Egea/Tipo/Doblo/Fiorino/Linea/Ducato vehicles.
//!
//! Conflicting/duplicate source rows (for example duplicate PID rows or the
//! 6 duplicate raw Marelli lines) are preserved in source order rather than
//! merged or silently deduplicated. Missing optional source fields (e.g. the
//! `223035` Opel row has no `unit`) stay `None` instead of being invented.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Source paths and licenses
// ---------------------------------------------------------------------------

/// Exact repo-relative source paths used in provenance records.
pub const SOURCE_FCA_PIDS_JSON: &str =
    "data/stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json";
pub const SOURCE_PROXI_JSON: &str =
    "data/stellantis/fiat_tr/parsed/fiat_proxi_bytes_verified.json";
pub const SOURCE_OPEL_DPF_JSON: &str =
    "data/stellantis/fiat_tr/parsed/opel_diesel_dpf_pids.json";
pub const SOURCE_DUCATO_X250_MD: &str =
    "data/stellantis/fiat_tr/ducato-x250-tr/docs/CAN_MESSAGES.md";
pub const SOURCE_DUCATO_2023_MD: &str =
    "data/stellantis/fiat_tr/ducato-2023-tr/docs/CAN_MESSAGES.md";
pub const SOURCE_EDC16C39_TXT: &str =
    "data/stellantis/fiat_tr/dpf-monitor/compatibile_ecu.txt";
pub const SOURCE_PDF_EXTRACTS_MD: &str =
    "data/stellantis/fiat_tr/parsed/fiat_nuova_tipo_pdf_extracts.md";
pub const SOURCE_MARELLI_TXT: &str =
    "data/stellantis/fiat_tr/parsed/marelli_kalkofen_ecus.txt";
pub const SOURCE_SUZUKI_MODELS_H: &str =
    "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_models.generated.h";
pub const SOURCE_SUZUKI_IDENTITY_H: &str =
    "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_identity.generated.h";
pub const SOURCE_SUZUKI_LIVE_H: &str =
    "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_live.generated.h";
pub const SOURCE_SUZUKI_DTC_H: &str =
    "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h";
pub const SOURCE_FIAT_TR_DIR: &str = "data/stellantis/fiat_tr";

/// License labels discovered from local LICENSE files / document notices.
pub const LICENSE_UNSPECIFIED: &str = "unspecified";
pub const LICENSE_MIT: &str = "MIT";
pub const LICENSE_POLYFORM_NONCOMMERCIAL: &str = "PolyForm-Noncommercial-1.0.0";
pub const LICENSE_PROPRIETARY: &str = "proprietary (all rights reserved)";

// ---------------------------------------------------------------------------
// Provenance / confidence
// ---------------------------------------------------------------------------

/// Allowed confidence labels (exact JSON spellings).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    OemManual,
    MultiSourceConfirmed,
    ForumReported,
    ImportedUnverified,
}

impl Confidence {
    pub const ALL: [Confidence; 4] = [
        Confidence::OemManual,
        Confidence::MultiSourceConfirmed,
        Confidence::ForumReported,
        Confidence::ImportedUnverified,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Confidence::OemManual => "oem_manual",
            Confidence::MultiSourceConfirmed => "multi_source_confirmed",
            Confidence::ForumReported => "forum_reported",
            Confidence::ImportedUnverified => "imported_unverified",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "oem_manual" => Some(Confidence::OemManual),
            "multi_source_confirmed" => Some(Confidence::MultiSourceConfirmed),
            "forum_reported" => Some(Confidence::ForumReported),
            "imported_unverified" => Some(Confidence::ImportedUnverified),
            _ => None,
        }
    }
}

/// Mandatory provenance attached to every record and JSON output.
///
/// `vehicle_verified` is private so it can only ever be constructed as
/// `false` through [`RecordProvenance::new`]; there is no setter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordProvenance {
    pub source: String,
    pub license: String,
    pub confidence: Confidence,
    vehicle_verified: bool,
}

impl RecordProvenance {
    pub fn new(
        source: impl Into<String>,
        license: impl Into<String>,
        confidence: Confidence,
    ) -> Self {
        Self {
            source: source.into(),
            license: license.into(),
            confidence,
            vehicle_verified: false,
        }
    }

    pub fn vehicle_verified(&self) -> bool {
        self.vehicle_verified
    }

    pub fn to_json(&self) -> Json {
        Json::Object(self.json_entries())
    }

    fn json_entries(&self) -> Vec<(String, Json)> {
        vec![
            ("source".to_string(), Json::String(self.source.clone())),
            ("license".to_string(), Json::String(self.license.clone())),
            (
                "confidence".to_string(),
                Json::String(self.confidence.as_str().to_string()),
            ),
            (
                "vehicle_verified".to_string(),
                Json::Bool(self.vehicle_verified),
            ),
        ]
    }
}

impl Default for RecordProvenance {
    fn default() -> Self {
        RecordProvenance::new(
            SOURCE_FIAT_TR_DIR,
            LICENSE_UNSPECIFIED,
            Confidence::ImportedUnverified,
        )
    }
}

// ---------------------------------------------------------------------------
// Small JSON / parsing helpers
// ---------------------------------------------------------------------------

fn jstr(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

fn jnum_u(value: usize) -> Json {
    Json::Number(value as f64)
}

fn jnum_i(value: i64) -> Json {
    Json::Number(value as f64)
}

fn jarray_strings(items: &[String]) -> Json {
    Json::Array(items.iter().cloned().map(Json::String).collect())
}

fn jobject_with_provenance(
    fields: Vec<(&str, Json)>,
    provenance: &RecordProvenance,
) -> Json {
    let mut entries = Vec::with_capacity(fields.len() + 4);
    for (key, value) in fields {
        entries.push((key.to_string(), value));
    }
    entries.extend(provenance.json_entries());
    Json::Object(entries)
}

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

fn req_field<'a>(obj: &'a Json, key: &str, ctx: &str) -> Result<&'a Json> {
    obj.get(key)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing field `{key}`")))
}

fn req_str(obj: &Json, key: &str, ctx: &str) -> Result<String> {
    obj.get(key)
        .and_then(Json::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected string field `{key}`")))
}

fn opt_str(obj: &Json, key: &str, ctx: &str) -> Result<Option<String>> {
    match obj.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| Error::Protocol(format!("{ctx}: expected string field `{key}`"))),
    }
}

fn req_bool(obj: &Json, key: &str, ctx: &str) -> Result<bool> {
    match obj.get(key) {
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => Err(Error::Protocol(format!(
            "{ctx}: expected boolean field `{key}`"
        ))),
        None => Err(Error::Protocol(format!("{ctx}: missing field `{key}`"))),
    }
}

fn req_u32(obj: &Json, key: &str, ctx: &str) -> Result<u32> {
    obj.get(key)
        .and_then(Json::as_u32)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected integer field `{key}`")))
}

fn req_array<'a>(obj: &'a Json, key: &str, ctx: &str) -> Result<&'a [Json]> {
    req_field(obj, key, ctx)?
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected array field `{key}`")))
}

fn str_array(value: &Json, ctx: &str) -> Result<Vec<String>> {
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected array of strings")))?;
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let text = item
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{ctx}[{index}]: expected string")))?;
        out.push(text.to_string());
    }
    Ok(out)
}

fn req_str_array(obj: &Json, key: &str, ctx: &str) -> Result<Vec<String>> {
    str_array(req_field(obj, key, ctx)?, &format!("{ctx}.{key}"))
}

fn is_hex_str(raw: &str) -> bool {
    !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_hex_u32(raw: &str, ctx: &str) -> Result<u32> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if !is_hex_str(hex) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid hex value {raw:?}"
        )));
    }
    u32::from_str_radix(hex, 16)
        .map_err(|e| Error::Protocol(format!("{ctx}: invalid hex value {raw:?}: {e}")))
}

fn parse_hex_u16(raw: &str, ctx: &str) -> Result<u16> {
    let value = parse_hex_u32(raw, ctx)?;
    u16::try_from(value)
        .map_err(|_| Error::Protocol(format!("{ctx}: hex value {raw:?} exceeds 16 bits")))
}

fn parse_hex_u8(raw: &str, ctx: &str) -> Result<u8> {
    let value = parse_hex_u32(raw, ctx)?;
    u8::try_from(value)
        .map_err(|_| Error::Protocol(format!("{ctx}: hex value {raw:?} exceeds 8 bits")))
}

fn validate_hex_command(command: &str, ctx: &str) -> Result<()> {
    if command.is_empty()
        || !command.len().is_multiple_of(2)
        || !command.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid hex command/byte string {command:?}"
        )));
    }
    Ok(())
}

fn did_from_command(command: &str) -> Option<u16> {
    if command.len() == 6 && command.starts_with("22") && is_hex_str(command) {
        u16::from_str_radix(&command[2..], 16).ok()
    } else {
        None
    }
}

fn canonical_header(raw: &str) -> String {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    if hex.len() == 6 {
        format!("18{hex}")
    } else {
        hex
    }
}

fn matches_filter(query: &str, fields: &[&str]) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    fields
        .iter()
        .any(|field| field.to_lowercase().contains(&needle))
}

fn matches_search(query: &str, fields: &[&str]) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return false;
    }
    fields
        .iter()
        .any(|field| field.to_lowercase().contains(&needle))
}

// ---------------------------------------------------------------------------
// 29-bit FCA UDS PIDs + Clubalfa contexts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanardiPid {
    pub name: String,
    pub short: String,
    pub header: String,
    pub command: String,
    pub did: Option<u16>,
    pub formula: String,
    pub unit: String,
    pub min: String,
    pub max: String,
    pub upstream_source: String,
    pub provenance: RecordProvenance,
}

impl DanardiPid {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("name", jstr(self.name.clone())),
                ("short", jstr(self.short.clone())),
                ("header", jstr(self.header.clone())),
                ("command", jstr(self.command.clone())),
                (
                    "did",
                    self.did
                        .map(|did| jstr(format!("0x{did:04X}")))
                        .unwrap_or(Json::Null),
                ),
                ("formula", jstr(self.formula.clone())),
                ("unit", jstr(self.unit.clone())),
                ("min", jstr(self.min.clone())),
                ("max", jstr(self.max.clone())),
                ("upstream_source", jstr(self.upstream_source.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DpfMonitorPid {
    pub group: String,
    pub name: String,
    pub active_default: bool,
    pub header: String,
    pub service: String,
    pub did: String,
    pub bytes: String,
    pub scale: String,
    pub offset: String,
    pub header_id: Option<u32>,
    pub service_id: Option<u8>,
    pub did_id: Option<u16>,
    pub bytes_len: Option<u8>,
    pub upstream_source: String,
    pub provenance: RecordProvenance,
}

impl DpfMonitorPid {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("group", jstr(self.group.clone())),
                ("name", jstr(self.name.clone())),
                ("active_default", Json::Bool(self.active_default)),
                ("header", jstr(self.header.clone())),
                ("service", jstr(self.service.clone())),
                ("did", jstr(self.did.clone())),
                ("bytes", jstr(self.bytes.clone())),
                ("scale", jstr(self.scale.clone())),
                ("offset", jstr(self.offset.clone())),
                (
                    "header_id",
                    self.header_id
                        .map(|value| jstr(format!("0x{value:08X}")))
                        .unwrap_or(Json::Null),
                ),
                (
                    "service_id",
                    self.service_id
                        .map(|value| jstr(format!("0x{value:02X}")))
                        .unwrap_or(Json::Null),
                ),
                (
                    "did_id",
                    self.did_id
                        .map(|value| jstr(format!("0x{value:04X}")))
                        .unwrap_or(Json::Null),
                ),
                (
                    "bytes_len",
                    self.bytes_len.map(|value| jnum_u(value as usize)).unwrap_or(Json::Null),
                ),
                ("upstream_source", jstr(self.upstream_source.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClubalfaContext {
    pub page: u32,
    pub text: String,
    pub commands: Vec<String>,
    pub provenance: RecordProvenance,
}

impl ClubalfaContext {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("page", Json::Number(self.page as f64)),
                ("text", jstr(self.text.clone())),
                ("commands", jarray_strings(&self.commands)),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedUdsPids {
    pub note: String,
    pub danardi_pids: Vec<DanardiPid>,
    pub dpf_monitor_pids: Vec<DpfMonitorPid>,
    pub clubalfa_contexts: Vec<ClubalfaContext>,
}

fn extract_22_commands(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 6 <= bytes.len() {
        let boundary_before = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let boundary_after =
            i + 6 == bytes.len() || !bytes[i + 6].is_ascii_alphanumeric();
        if boundary_before
            && boundary_after
            && bytes[i] == b'2'
            && bytes[i + 1] == b'2'
            && bytes[i + 2..i + 6]
                .iter()
                .all(|b| b.is_ascii_hexdigit())
        {
            out.push(text[i..i + 6].to_ascii_uppercase());
            i += 6;
        } else {
            i += 1;
        }
    }
    out
}

/// Parse `parsed/fiat_fca_29bit_uds_pids.json`.
pub fn parse_fiat_uds_pids_json(input: &str) -> Result<ParsedUdsPids> {
    let root = json::parse(input)?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "fiat 29-bit UDS PID JSON root must be an object".into(),
        ));
    }
    let ctx = "fiat_fca_29bit_uds_pids.json";
    let note = req_str(&root, "note", ctx)?;

    let danardi_items = req_array(&root, "danardi78_pids", ctx)?;
    let mut danardi_pids = Vec::with_capacity(danardi_items.len());
    for (index, item) in danardi_items.iter().enumerate() {
        let row_ctx = format!("{ctx}.danardi78_pids[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{row_ctx}: expected object"
            )));
        }
        let name = req_str(item, "name", &row_ctx)?;
        let short = req_str(item, "short", &row_ctx)?;
        let header = req_str(item, "header", &row_ctx)?;
        validate_hex_command(&header, &format!("{row_ctx}.header"))?;
        let command = req_str(item, "command", &row_ctx)?;
        validate_hex_command(&command, &format!("{row_ctx}.command"))?;
        let did = did_from_command(&command);
        let formula = req_str(item, "formula", &row_ctx)?;
        let unit = req_str(item, "unit", &row_ctx)?;
        let min = req_str(item, "min", &row_ctx)?;
        let max = req_str(item, "max", &row_ctx)?;
        let upstream_source = req_str(item, "source", &row_ctx)?;
        danardi_pids.push(DanardiPid {
            name,
            short,
            header,
            command,
            did,
            formula,
            unit,
            min,
            max,
            upstream_source,
            provenance: RecordProvenance::new(
                SOURCE_FCA_PIDS_JSON,
                LICENSE_UNSPECIFIED,
                Confidence::ImportedUnverified,
            ),
        });
    }
    if let Some(declared) = root.get("danardi78_csv_count") {
        let count = declared.as_u32().ok_or_else(|| {
            Error::Protocol(format!(
                "{ctx}: `danardi78_csv_count` must be a non-negative integer"
            ))
        })?;
        if count as usize != danardi_pids.len() {
            return Err(Error::Protocol(format!(
                "{ctx}: danardi78_csv_count={count} does not match {} parsed rows",
                danardi_pids.len()
            )));
        }
    }

    let monitor_items = req_array(&root, "dpf_monitor_pids", ctx)?;
    let mut dpf_monitor_pids = Vec::with_capacity(monitor_items.len());
    for (index, item) in monitor_items.iter().enumerate() {
        let row_ctx = format!("{ctx}.dpf_monitor_pids[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{row_ctx}: expected object"
            )));
        }
        let group = req_str(item, "group", &row_ctx)?;
        let name = req_str(item, "name", &row_ctx)?;
        let active_default = req_bool(item, "active_default", &row_ctx)?;
        let header = req_str(item, "header", &row_ctx)?;
        let service = req_str(item, "service", &row_ctx)?;
        let did = req_str(item, "did", &row_ctx)?;
        let bytes = req_str(item, "bytes", &row_ctx)?;
        let scale = req_str(item, "scale", &row_ctx)?;
        let offset = req_str(item, "offset", &row_ctx)?;
        let upstream_source = req_str(item, "source", &row_ctx)?;
        let header_num = parse_hex_u32(&header, &format!("{row_ctx}.header"))?;
        let service_num = parse_hex_u8(&service, &format!("{row_ctx}.service"))?;
        let did_num = parse_hex_u16(&did, &format!("{row_ctx}.did"))?;
        let bytes_num = parse_hex_u8(&bytes, &format!("{row_ctx}.bytes"))?;
        dpf_monitor_pids.push(DpfMonitorPid {
            group,
            name,
            active_default,
            header,
            service,
            did,
            bytes,
            scale,
            offset,
            header_id: Some(header_num),
            service_id: Some(service_num),
            did_id: Some(did_num),
            bytes_len: Some(bytes_num),
            upstream_source,
            provenance: RecordProvenance::new(
                SOURCE_FCA_PIDS_JSON,
                LICENSE_MIT,
                Confidence::ImportedUnverified,
            ),
        });
    }
    if let Some(declared) = root.get("dpf_monitor_count") {
        let count = declared.as_u32().ok_or_else(|| {
            Error::Protocol(format!(
                "{ctx}: `dpf_monitor_count` must be a non-negative integer"
            ))
        })?;
        if count as usize != dpf_monitor_pids.len() {
            return Err(Error::Protocol(format!(
                "{ctx}: dpf_monitor_count={count} does not match {} parsed rows",
                dpf_monitor_pids.len()
            )));
        }
    }

    let club_items = req_array(&root, "clubalfa_verified_raw_contexts", ctx)?;
    let mut clubalfa_contexts = Vec::with_capacity(club_items.len());
    for (index, item) in club_items.iter().enumerate() {
        let row_ctx = format!("{ctx}.clubalfa_verified_raw_contexts[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{row_ctx}: expected object"
            )));
        }
        let page = req_u32(item, "page", &row_ctx)?;
        let text = req_str(item, "text", &row_ctx)?;
        let commands = extract_22_commands(&text);
        clubalfa_contexts.push(ClubalfaContext {
            page,
            text,
            commands,
            provenance: RecordProvenance::new(
                SOURCE_FCA_PIDS_JSON,
                LICENSE_UNSPECIFIED,
                Confidence::ForumReported,
            ),
        });
    }

    Ok(ParsedUdsPids {
        note,
        danardi_pids,
        dpf_monitor_pids,
        clubalfa_contexts,
    })
}

// ---------------------------------------------------------------------------
// PROXI bytes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxiByte {
    pub byte_index: u16,
    pub platforms: Vec<String>,
    pub feature: String,
    /// Preserves source key/value order.
    pub values: Vec<(String, String)>,
    pub sources: Vec<String>,
    pub provenance: RecordProvenance,
}

impl ProxiByte {
    pub fn value(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    pub fn to_json(&self) -> Json {
        let values = Json::Object(
            self.values
                .iter()
                .map(|(key, value)| (key.clone(), Json::String(value.clone())))
                .collect(),
        );
        jobject_with_provenance(
            vec![
                ("byte_index", jnum_u(self.byte_index as usize)),
                ("platforms", jarray_strings(&self.platforms)),
                ("feature", jstr(self.feature.clone())),
                ("values", values),
                ("sources", jarray_strings(&self.sources)),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxiDataset {
    pub disclaimer: String,
    pub bytes: Vec<ProxiByte>,
    pub notes: Vec<String>,
}

/// Parse `parsed/fiat_proxi_bytes_verified.json`.
pub fn parse_proxi_json(input: &str) -> Result<ProxiDataset> {
    let root = json::parse(input)?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "PROXI JSON root must be an object".into(),
        ));
    }
    let ctx = "fiat_proxi_bytes_verified.json";
    let disclaimer = req_str(&root, "disclaimer", ctx)?;
    let items = req_array(&root, "bytes", ctx)?;
    let mut bytes = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let row_ctx = format!("{ctx}.bytes[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{row_ctx}: expected object"
            )));
        }
        let raw_index = req_u32(item, "byte_index", &row_ctx)?;
        if !(1..=255).contains(&raw_index) {
            return Err(Error::Protocol(format!(
                "{row_ctx}: byte_index {raw_index} out of 1..=255 range"
            )));
        }
        let platforms = req_str_array(item, "platforms", &row_ctx)?;
        let feature = req_str(item, "feature", &row_ctx)?;
        let values_obj = req_field(item, "values", &row_ctx)?
            .as_object()
            .ok_or_else(|| {
                Error::Protocol(format!("{row_ctx}: expected object field `values`"))
            })?;
        let mut values = Vec::with_capacity(values_obj.len());
        for (key, value) in values_obj {
            let text = value.as_str().ok_or_else(|| {
                Error::Protocol(format!(
                    "{row_ctx}.values[{key}]: expected string value"
                ))
            })?;
            values.push((key.clone(), text.to_string()));
        }
        let confidence_raw = req_str(item, "confidence", &row_ctx)?;
        let confidence = Confidence::parse(&confidence_raw).ok_or_else(|| {
            Error::Protocol(format!(
                "{row_ctx}: invalid confidence {confidence_raw:?}"
            ))
        })?;
        let sources = req_str_array(item, "sources", &row_ctx)?;
        bytes.push(ProxiByte {
            byte_index: raw_index as u16,
            platforms,
            feature,
            values,
            sources,
            provenance: RecordProvenance::new(
                SOURCE_PROXI_JSON,
                LICENSE_UNSPECIFIED,
                confidence,
            ),
        });
    }
    let notes = match root.get("notes") {
        None | Some(Json::Null) => Vec::new(),
        Some(value) => str_array(value, &format!("{ctx}.notes"))?,
    };
    Ok(ProxiDataset {
        disclaimer,
        bytes,
        notes,
    })
}

// ---------------------------------------------------------------------------
// Opel diesel DPF PIDs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpelDpfPid {
    pub command: String,
    pub name: String,
    pub unit: Option<String>,
    pub did: Option<u16>,
    pub provenance: RecordProvenance,
}

impl OpelDpfPid {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("command", jstr(self.command.clone())),
                ("name", jstr(self.name.clone())),
                (
                    "unit",
                    self.unit
                        .as_ref()
                        .map(|unit| jstr(unit.clone()))
                        .unwrap_or(Json::Null),
                ),
                (
                    "did",
                    self.did
                        .map(|did| jstr(format!("0x{did:04X}")))
                        .unwrap_or(Json::Null),
                ),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpelDpfDataset {
    pub upstream_source: String,
    pub header: String,
    pub pids: Vec<OpelDpfPid>,
    pub raw_22_tokens_in_code: Vec<String>,
    pub provenance: RecordProvenance,
}

/// Parse `parsed/opel_diesel_dpf_pids.json`.
pub fn parse_opel_dpf_json(input: &str) -> Result<OpelDpfDataset> {
    let root = json::parse(input)?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "Opel DPF PID JSON root must be an object".into(),
        ));
    }
    let ctx = "opel_diesel_dpf_pids.json";
    let upstream_source = req_str(&root, "source", ctx)?;
    let header = req_str(&root, "header", ctx)?;
    if !is_hex_str(header.trim_start_matches("0x").trim_start_matches("0X")) {
        return Err(Error::Protocol(format!(
            "{ctx}.header: invalid hex id {header:?}"
        )));
    }
    let items = req_array(&root, "pids", ctx)?;
    let mut pids = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let row_ctx = format!("{ctx}.pids[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{row_ctx}: expected object"
            )));
        }
        let command = req_str(item, "command", &row_ctx)?;
        validate_hex_command(&command, &format!("{row_ctx}.command"))?;
        let name = req_str(item, "name", &row_ctx)?;
        let unit = opt_str(item, "unit", &row_ctx)?;
        pids.push(OpelDpfPid {
            did: did_from_command(&command),
            command,
            name,
            unit,
            provenance: RecordProvenance::new(
                SOURCE_OPEL_DPF_JSON,
                LICENSE_MIT,
                Confidence::ImportedUnverified,
            ),
        });
    }
    let raw_22_tokens_in_code = match root.get("raw_22_tokens_in_code") {
        None | Some(Json::Null) => Vec::new(),
        Some(value) => str_array(value, &format!("{ctx}.raw_22_tokens_in_code"))?,
    };
    Ok(OpelDpfDataset {
        upstream_source,
        header,
        pids,
        raw_22_tokens_in_code,
        provenance: RecordProvenance::new(
            SOURCE_OPEL_DPF_JSON,
            LICENSE_MIT,
            Confidence::ImportedUnverified,
        ),
    })
}

// ---------------------------------------------------------------------------
// Fiat Nuova Tipo PDF extracts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfExtract {
    pub line: u32,
    pub text: String,
    pub provenance: RecordProvenance,
}

impl PdfExtract {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("line", Json::Number(self.line as f64)),
                ("text", jstr(self.text.clone())),
            ],
            &self.provenance,
        )
    }
}

/// Parse `parsed/fiat_nuova_tipo_pdf_extracts.md`.
pub fn parse_pdf_extracts(input: &str) -> Result<Vec<PdfExtract>> {
    let lines: Vec<&str> = input.lines().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("## Line ") {
            let line_no: u32 = rest.trim().parse().map_err(|_| {
                Error::Protocol(format!(
                    "fiat_nuova_tipo_pdf_extracts.md: invalid line heading {trimmed:?}"
                ))
            })?;
            i += 1;
            if i >= lines.len() || !lines[i].trim_start().starts_with("```") {
                return Err(Error::Protocol(format!(
                    "fiat_nuova_tipo_pdf_extracts.md: missing code fence after line {line_no}"
                )));
            }
            i += 1;
            let mut block = Vec::new();
            let mut closed = false;
            while i < lines.len() {
                if lines[i].trim_start().starts_with("```") {
                    closed = true;
                    i += 1;
                    break;
                }
                block.push(lines[i]);
                i += 1;
            }
            if !closed {
                return Err(Error::Protocol(format!(
                    "fiat_nuova_tipo_pdf_extracts.md: unterminated code fence for line {line_no}"
                )));
            }
            out.push(PdfExtract {
                line: line_no,
                text: block.join("\n"),
                provenance: RecordProvenance::new(
                    SOURCE_PDF_EXTRACTS_MD,
                    LICENSE_PROPRIETARY,
                    Confidence::OemManual,
                ),
            });
        } else {
            i += 1;
        }
    }
    if out.is_empty() {
        return Err(Error::Protocol(
            "fiat_nuova_tipo_pdf_extracts.md: no `## Line <n>` extract blocks found".into(),
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Ducato CAN markdown tables
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanTableRow {
    pub cells: Vec<String>,
    pub provenance: RecordProvenance,
}

impl CanTableRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![("cells", jarray_strings(&self.cells))],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanTable {
    pub section: String,
    pub headers: Vec<String>,
    pub rows: Vec<CanTableRow>,
    pub provenance: RecordProvenance,
}

impl CanTable {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("section", jstr(self.section.clone())),
                ("headers", jarray_strings(&self.headers)),
                ("row_count", jnum_u(self.rows.len())),
                (
                    "rows",
                    Json::Array(self.rows.iter().map(CanTableRow::to_json).collect()),
                ),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DucatoCanDoc {
    pub title: String,
    pub provenance: RecordProvenance,
    pub tables: Vec<CanTable>,
}

impl DucatoCanDoc {
    pub fn table_count(&self) -> usize {
        self.tables.len()
    }

    pub fn row_count(&self) -> usize {
        self.tables.iter().map(|table| table.rows.len()).sum()
    }

    /// Rows whose section heading starts with `id` or whose cells contain an
    /// exact CAN-ID token matching `id` (comma-separated ID lists are split).
    pub fn lookup_rows(&self, id: &str) -> Vec<&CanTableRow> {
        let wanted = normalize_can_id(id);
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for table in &self.tables {
            let heading_id = table
                .section
                .split(|c: char| c.is_whitespace() || c == '-' || c == ':')
                .next()
                .map(normalize_can_id)
                .unwrap_or_default();
            let section_match = heading_id == wanted;
            for row in &table.rows {
                if section_match
                    || row
                        .cells
                        .iter()
                        .any(|cell| cell_contains_can_id(cell, &wanted))
                {
                    out.push(row);
                }
            }
        }
        out
    }

    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("title", jstr(self.title.clone())),
                ("table_count", jnum_u(self.table_count())),
                ("row_count", jnum_u(self.row_count())),
                (
                    "tables",
                    Json::Array(self.tables.iter().map(CanTable::to_json).collect()),
                ),
            ],
            &self.provenance,
        )
    }
}

fn normalize_can_id(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches(|c| matches!(c, '`' | '*' | '"' | '\''));
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        String::new()
    } else {
        hex.to_ascii_uppercase()
    }
}

fn cell_contains_can_id(cell: &str, wanted: &str) -> bool {
    cell.split([',', '/', ';']).any(|part| {
        let cleaned = part.trim().trim_matches(|c| matches!(c, '`' | '*'));
        normalize_can_id(cleaned) == wanted
    })
}

fn split_markdown_row(line: &str, ctx: &str) -> Result<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') {
        return Err(Error::Protocol(format!(
            "{ctx}: malformed markdown table row {trimmed:?}"
        )));
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    Ok(inner.split('|').map(|cell| cell.trim().to_string()).collect())
}

fn is_markdown_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') {
        return false;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let cells: Vec<&str> = inner.split('|').collect();
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let c = cell.trim();
            let c = c.strip_prefix(':').unwrap_or(c);
            let c = c.strip_suffix(':').unwrap_or(c);
            !c.is_empty() && c.bytes().all(|b| b == b'-')
        })
}

/// Parse a Ducato `docs/CAN_MESSAGES.md` markdown document into tables.
///
/// The parser accepts every Markdown pipe table in source order and attaches
/// the current heading as `section`; a table header must be followed by a
/// separator row and every row must match the header column count.
pub fn parse_can_messages_markdown(
    input: &str,
    doc_source: &str,
    license: &str,
) -> Result<DucatoCanDoc> {
    let lines: Vec<&str> = input.lines().collect();
    let provenance =
        RecordProvenance::new(doc_source, license, Confidence::ImportedUnverified);
    let mut title = String::new();
    let mut section = String::new();
    let mut tables = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let heading = rest.trim_start_matches('#').trim();
            if !heading.is_empty() {
                if title.is_empty() {
                    title = heading.to_string();
                }
                section = heading.to_string();
            }
            i += 1;
            continue;
        }
        if trimmed.starts_with('|') {
            if i + 1 < lines.len() && is_markdown_separator(lines[i + 1]) {
                let headers = split_markdown_row(line, doc_source)?;
                let separators = split_markdown_row(lines[i + 1], doc_source)?;
                if headers.is_empty() || headers.iter().any(|header| header.is_empty()) {
                    return Err(Error::Protocol(format!(
                        "{doc_source}: line {}: table has an empty header cell",
                        i + 1
                    )));
                }
                if separators.len() != headers.len() {
                    return Err(Error::Protocol(format!(
                        "{doc_source}: line {}: separator has {} cells, expected {}",
                        i + 2,
                        separators.len(),
                        headers.len()
                    )));
                }
                let mut rows = Vec::new();
                let mut j = i + 2;
                while j < lines.len() && lines[j].trim_start().starts_with('|') {
                    let cells = split_markdown_row(lines[j], doc_source)?;
                    if cells.len() != headers.len() {
                        return Err(Error::Protocol(format!(
                            "{doc_source}: line {}: row has {} cells, expected {}",
                            j + 1,
                            cells.len(),
                            headers.len()
                        )));
                    }
                    rows.push(CanTableRow {
                        cells,
                        provenance: provenance.clone(),
                    });
                    j += 1;
                }
                tables.push(CanTable {
                    section: section.clone(),
                    headers,
                    rows,
                    provenance: provenance.clone(),
                });
                i = j;
                continue;
            } else if i + 1 < lines.len() && lines[i + 1].trim_start().starts_with('|') {
                return Err(Error::Protocol(format!(
                    "{doc_source}: line {}: table header is not followed by a separator row",
                    i + 1
                )));
            }
        }
        i += 1;
    }
    if tables.is_empty() {
        return Err(Error::Protocol(format!(
            "{doc_source}: no markdown tables found"
        )));
    }
    if title.is_empty() {
        title = section;
    }
    Ok(DucatoCanDoc {
        title,
        provenance,
        tables,
    })
}

// ---------------------------------------------------------------------------
// EDC16C39 compatibility list
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edc16c39Entry {
    pub make: String,
    pub model: String,
    pub engine: String,
    pub raw_line: String,
    pub provenance: RecordProvenance,
}

impl Edc16c39Entry {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("make", jstr(self.make.clone())),
                ("model", jstr(self.model.clone())),
                ("engine", jstr(self.engine.clone())),
                ("raw_line", jstr(self.raw_line.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edc16c39Compat {
    pub ecu_header: String,
    pub entries: Vec<Edc16c39Entry>,
    pub provenance: RecordProvenance,
}

/// Parse `dpf-monitor/compatibile_ecu.txt`.
pub fn parse_edc16c39_compat(input: &str) -> Result<Edc16c39Compat> {
    let provenance = RecordProvenance::new(
        SOURCE_EDC16C39_TXT,
        LICENSE_UNSPECIFIED,
        Confidence::ImportedUnverified,
    );
    let mut header: Option<String> = None;
    let mut entries = Vec::new();
    for (index, line) in input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if header.is_none() {
            if !trimmed.contains("EDC16C39") {
                return Err(Error::Protocol(format!(
                    "compatibile_ecu.txt: line {}: expected EDC16C39 header, got {trimmed:?}",
                    index + 1
                )));
            }
            header = Some(trimmed.to_string());
            continue;
        }
        let parts: Vec<&str> = trimmed.splitn(3, ',').collect();
        if parts.len() != 3 || parts.iter().any(|part| part.trim().is_empty()) {
            return Err(Error::Protocol(format!(
                "compatibile_ecu.txt: line {}: expected `MAKE, MODEL, ENGINE`, got {trimmed:?}",
                index + 1
            )));
        }
        entries.push(Edc16c39Entry {
            make: parts[0].trim().to_string(),
            model: parts[1].trim().to_string(),
            engine: parts[2].trim().to_string(),
            raw_line: trimmed.to_string(),
            provenance: provenance.clone(),
        });
    }
    let Some(ecu_header) = header else {
        return Err(Error::Protocol(
            "compatibile_ecu.txt: empty file (missing EDC16C39 header)".into(),
        ));
    };
    if entries.is_empty() {
        return Err(Error::Protocol(
            "compatibile_ecu.txt: no compatibility rows found".into(),
        ));
    }
    Ok(Edc16c39Compat {
        ecu_header,
        entries,
        provenance,
    })
}

// ---------------------------------------------------------------------------
// Marelli MJD / IAW catalog rows
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarelliRow {
    pub line_no: usize,
    pub raw: String,
    pub mjd_codes: Vec<String>,
    pub iaw_codes: Vec<String>,
    pub provenance: RecordProvenance,
}

impl MarelliRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("line_no", jnum_u(self.line_no)),
                ("raw", jstr(self.raw.clone())),
                ("mjd_codes", jarray_strings(&self.mjd_codes)),
                ("iaw_codes", jarray_strings(&self.iaw_codes)),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarelliCatalog {
    pub rows: Vec<MarelliRow>,
    pub provenance: RecordProvenance,
}

fn is_marelli_token_boundary(byte: u8) -> bool {
    !(byte.is_ascii_alphanumeric() || byte == b'_')
}

fn is_marelli_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'/' | b'-')
}

fn extract_marelli_tokens(line: &str) -> (Vec<String>, Vec<String>) {
    let bytes = line.as_bytes();
    let mut mjd = Vec::new();
    let mut iaw = Vec::new();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        let boundary = i == 0 || is_marelli_token_boundary(bytes[i - 1]);
        let prefix = &bytes[i..i + 3];
        if boundary
            && (prefix == b"MJD" || prefix == b"IAW")
            && is_marelli_token_byte(bytes[i + 3])
        {
            let start = i;
            i += 3;
            while i < bytes.len() && is_marelli_token_byte(bytes[i]) {
                i += 1;
            }
            let token = line[start..i].to_string();
            if token.starts_with("MJD") {
                mjd.push(token);
            } else {
                iaw.push(token);
            }
        } else {
            i += 1;
        }
    }
    (mjd, iaw)
}

/// Parse `parsed/marelli_kalkofen_ecus.txt` line-by-line.
pub fn parse_marelli_catalog(input: &str) -> Result<MarelliCatalog> {
    let provenance = RecordProvenance::new(
        SOURCE_MARELLI_TXT,
        LICENSE_UNSPECIFIED,
        Confidence::ImportedUnverified,
    );
    let mut rows = Vec::new();
    for (index, line) in input.lines().enumerate() {
        let raw = line.trim();
        if raw.is_empty() {
            return Err(Error::Protocol(format!(
                "marelli_kalkofen_ecus.txt: line {} is empty",
                index + 1
            )));
        }
        let (mjd_codes, iaw_codes) = extract_marelli_tokens(raw);
        if mjd_codes.is_empty() && iaw_codes.is_empty() {
            return Err(Error::Protocol(format!(
                "marelli_kalkofen_ecus.txt: line {} has no MJD/IAW token: {raw:?}",
                index + 1
            )));
        }
        rows.push(MarelliRow {
            line_no: index + 1,
            raw: raw.to_string(),
            mjd_codes,
            iaw_codes,
            provenance: provenance.clone(),
        });
    }
    if rows.is_empty() {
        return Err(Error::Protocol(
            "marelli_kalkofen_ecus.txt: no rows found".into(),
        ));
    }
    Ok(MarelliCatalog { rows, provenance })
}

impl MarelliCatalog {
    pub fn filter(&self, query: &str) -> Vec<&MarelliRow> {
        self.rows
            .iter()
            .filter(|row| {
                let codes_joined = format!(
                    "{} {}",
                    row.mjd_codes.join(" "),
                    row.iaw_codes.join(" ")
                );
                matches_filter(query, &[row.raw.as_str(), codes_joined.as_str()])
            })
            .collect()
    }

    pub fn lookup_code(&self, code: &str) -> Vec<&MarelliRow> {
        let wanted = code.trim().to_ascii_uppercase();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.rows
            .iter()
            .filter(|row| {
                row.mjd_codes
                    .iter()
                    .chain(row.iaw_codes.iter())
                    .any(|token| token.eq_ignore_ascii_case(&wanted))
            })
            .collect()
    }

    pub fn mjd_only_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| !row.mjd_codes.is_empty() && row.iaw_codes.is_empty())
            .count()
    }

    pub fn iaw_only_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.mjd_codes.is_empty() && !row.iaw_codes.is_empty())
            .count()
    }

    pub fn both_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| !row.mjd_codes.is_empty() && !row.iaw_codes.is_empty())
            .count()
    }

    pub fn mjd_token_count(&self) -> usize {
        self.rows.iter().map(|row| row.mjd_codes.len()).sum()
    }

    pub fn iaw_token_count(&self) -> usize {
        self.rows.iter().map(|row| row.iaw_codes.len()).sum()
    }

    pub fn unique_mjd_count(&self) -> usize {
        let mut set = BTreeSet::new();
        for row in &self.rows {
            for code in &row.mjd_codes {
                set.insert(code.as_str());
            }
        }
        set.len()
    }

    pub fn unique_iaw_count(&self) -> usize {
        let mut set = BTreeSet::new();
        for row in &self.rows {
            for code in &row.iaw_codes {
                set.insert(code.as_str());
            }
        }
        set.len()
    }

    pub fn unique_raw_line_count(&self) -> usize {
        self.rows
            .iter()
            .map(|row| row.raw.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn summary_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("rows", jnum_u(self.rows.len())),
                ("mjd_only", jnum_u(self.mjd_only_count())),
                ("iaw_only", jnum_u(self.iaw_only_count())),
                ("both", jnum_u(self.both_count())),
                ("mjd_tokens", jnum_u(self.mjd_token_count())),
                ("iaw_tokens", jnum_u(self.iaw_token_count())),
                ("unique_mjd_codes", jnum_u(self.unique_mjd_count())),
                ("unique_iaw_codes", jnum_u(self.unique_iaw_count())),
                ("unique_raw_lines", jnum_u(self.unique_raw_line_count())),
            ],
            &self.provenance,
        )
    }
}

// ---------------------------------------------------------------------------
// Suzuki passthru D13A / DPF summary
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuzukiModelRow {
    pub model_id: i64,
    pub base_id: i64,
    pub cid: String,
    pub part_number: String,
    pub manufacturer: String,
    pub short_names: Vec<String>,
    pub d13a_occurrences: usize,
    pub provenance: RecordProvenance,
}

impl SuzukiModelRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("model_id", jnum_i(self.model_id)),
                ("base_id", jnum_i(self.base_id)),
                ("cid", jstr(self.cid.clone())),
                ("part_number", jstr(self.part_number.clone())),
                ("manufacturer", jstr(self.manufacturer.clone())),
                ("short_names", jarray_strings(&self.short_names)),
                (
                    "d13a_occurrences",
                    jnum_u(self.d13a_occurrences),
                ),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuzukiIdentityRow {
    pub base_id: i64,
    pub variant_id: i64,
    pub cid: String,
    pub name: String,
    pub model: String,
    pub attributes: String,
    pub part_number: String,
    pub provenance: RecordProvenance,
}

impl SuzukiIdentityRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("base_id", jnum_i(self.base_id)),
                ("variant_id", jnum_i(self.variant_id)),
                ("cid", jstr(self.cid.clone())),
                ("name", jstr(self.name.clone())),
                ("model", jstr(self.model.clone())),
                ("attributes", jstr(self.attributes.clone())),
                ("part_number", jstr(self.part_number.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuzukiDpfLiveRow {
    pub spec_id: i64,
    pub lid: i64,
    pub offset: i64,
    pub width: i64,
    pub mask: u64,
    pub label: String,
    pub unit: String,
    pub provenance: RecordProvenance,
}

impl SuzukiDpfLiveRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("spec_id", jnum_i(self.spec_id)),
                ("lid", jnum_i(self.lid)),
                ("offset", jnum_i(self.offset)),
                ("width", jnum_i(self.width)),
                ("mask", Json::Number(self.mask as f64)),
                ("label", jstr(self.label.clone())),
                ("unit", jstr(self.unit.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuzukiDpfDtcRow {
    pub dtc_id: i64,
    pub code: String,
    pub tr: String,
    pub en: String,
    pub provenance: RecordProvenance,
}

impl SuzukiDpfDtcRow {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("dtc_id", jnum_i(self.dtc_id)),
                ("code", jstr(self.code.clone())),
                ("tr", jstr(self.tr.clone())),
                ("en", jstr(self.en.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuzukiD13aSummary {
    pub models_total_rows: usize,
    pub d13a_model_rows: Vec<SuzukiModelRow>,
    pub d13a_model_occurrences: usize,
    pub engine_1_3_model_rows: usize,
    pub identity_total_rows: usize,
    pub d13a_identity_rows: Vec<SuzukiIdentityRow>,
    pub d13a_identity_occurrences: usize,
    pub engine_1_3_identity_rows: usize,
    pub live_total_specs: usize,
    pub live_dpf_rows: Vec<SuzukiDpfLiveRow>,
    pub dtc_total_definitions: usize,
    pub dtc_dpf_rows: Vec<SuzukiDpfDtcRow>,
    pub provenance: RecordProvenance,
}

impl SuzukiD13aSummary {
    pub fn counts_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("models_total_rows", jnum_u(self.models_total_rows)),
                ("d13a_model_rows", jnum_u(self.d13a_model_rows.len())),
                (
                    "d13a_model_occurrences",
                    jnum_u(self.d13a_model_occurrences),
                ),
                ("engine_1_3_model_rows", jnum_u(self.engine_1_3_model_rows)),
                (
                    "identity_total_rows",
                    jnum_u(self.identity_total_rows),
                ),
                (
                    "d13a_identity_rows",
                    jnum_u(self.d13a_identity_rows.len()),
                ),
                (
                    "d13a_identity_occurrences",
                    jnum_u(self.d13a_identity_occurrences),
                ),
                (
                    "engine_1_3_identity_rows",
                    jnum_u(self.engine_1_3_identity_rows),
                ),
                ("live_total_specs", jnum_u(self.live_total_specs)),
                ("live_dpf_rows", jnum_u(self.live_dpf_rows.len())),
                (
                    "dtc_total_definitions",
                    jnum_u(self.dtc_total_definitions),
                ),
                ("dtc_dpf_rows", jnum_u(self.dtc_dpf_rows.len())),
            ],
            &self.provenance,
        )
    }

    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("counts", self.counts_json()),
                (
                    "d13a_models",
                    Json::Array(
                        self.d13a_model_rows
                            .iter()
                            .map(SuzukiModelRow::to_json)
                            .collect(),
                    ),
                ),
                (
                    "d13a_identities",
                    Json::Array(
                        self.d13a_identity_rows
                            .iter()
                            .map(SuzukiIdentityRow::to_json)
                            .collect(),
                    ),
                ),
                (
                    "dpf_live_rows",
                    Json::Array(
                        self.live_dpf_rows
                            .iter()
                            .map(SuzukiDpfLiveRow::to_json)
                            .collect(),
                    ),
                ),
                (
                    "dpf_dtc_rows",
                    Json::Array(
                        self.dtc_dpf_rows
                            .iter()
                            .map(SuzukiDpfDtcRow::to_json)
                            .collect(),
                    ),
                ),
            ],
            &self.provenance,
        )
    }
}

enum CppField {
    Int(i64),
    Str(String),
}

fn strip_cpp_record<'a>(line: &'a str, ctx: &str) -> Result<&'a str> {
    let trimmed = line.trim();
    let mut body = trimmed
        .strip_prefix('{')
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected '{{' record start")))?;
    if let Some(rest) = body.strip_suffix("},") {
        body = rest;
    } else if let Some(rest) = body.strip_suffix('}') {
        body = rest;
    } else {
        return Err(Error::Protocol(format!(
            "{ctx}: expected '}}' record end"
        )));
    }
    Ok(body)
}

fn parse_cpp_int_at(body: &str, i: &mut usize, ctx: &str) -> Result<i64> {
    let bytes = body.as_bytes();
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
    let start = *i;
    if *i < bytes.len() && (bytes[*i] == b'-' || bytes[*i] == b'+') {
        *i += 1;
    }
    let digits_start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i == digits_start {
        return Err(Error::Protocol(format!(
            "{ctx}: expected integer field at byte {start}"
        )));
    }
    body[start..*i]
        .parse::<i64>()
        .map_err(|e| Error::Protocol(format!("{ctx}: invalid integer field: {e}")))
}

fn parse_cpp_string_at(body: &str, i: &mut usize, ctx: &str) -> Result<String> {
    let bytes = body.as_bytes();
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
    if bytes.get(*i) != Some(&b'"') {
        return Err(Error::Protocol(format!(
            "{ctx}: expected string field at byte {i}"
        )));
    }
    *i += 1;
    let mut out = String::new();
    let mut closed = false;
    while *i < bytes.len() {
        let byte = bytes[*i];
        if byte == b'\\' {
            *i += 1;
            if *i >= bytes.len() {
                return Err(Error::Protocol(format!("{ctx}: truncated escape")));
            }
            match bytes[*i] {
                b'n' => {
                    out.push('\n');
                    *i += 1;
                }
                b't' => {
                    out.push('\t');
                    *i += 1;
                }
                b'r' => {
                    out.push('\r');
                    *i += 1;
                }
                b'"' => {
                    out.push('"');
                    *i += 1;
                }
                b'\\' => {
                    out.push('\\');
                    *i += 1;
                }
                b'0' => {
                    out.push('\0');
                    *i += 1;
                }
                _ => {
                    let ch = body[*i..].chars().next().ok_or_else(|| {
                        Error::Protocol(format!("{ctx}: invalid UTF-8 escape"))
                    })?;
                    out.push(ch);
                    *i += ch.len_utf8();
                }
            }
        } else if byte == b'"' {
            *i += 1;
            closed = true;
            break;
        } else {
            let ch = body[*i..]
                .chars()
                .next()
                .ok_or_else(|| Error::Protocol(format!("{ctx}: invalid UTF-8 string")))?;
            out.push(ch);
            *i += ch.len_utf8();
        }
    }
    if !closed {
        return Err(Error::Protocol(format!(
            "{ctx}: unterminated string field"
        )));
    }
    Ok(out)
}

fn parse_cpp_fields(body: &str, ctx: &str) -> Result<Vec<CppField>> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut fields = Vec::new();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'"' {
            fields.push(CppField::Str(parse_cpp_string_at(body, &mut i, ctx)?));
        } else {
            fields.push(CppField::Int(parse_cpp_int_at(body, &mut i, ctx)?));
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() {
            if bytes[i] == b',' {
                i += 1;
            } else {
                return Err(Error::Protocol(format!(
                    "{ctx}: expected ',' between fields at byte {i}"
                )));
            }
        } else {
            break;
        }
    }
    Ok(fields)
}

fn cpp_int(fields: &[CppField], index: usize, ctx: &str) -> Result<i64> {
    match fields.get(index) {
        Some(CppField::Int(value)) => Ok(*value),
        Some(CppField::Str(_)) => Err(Error::Protocol(format!(
            "{ctx}: field {index} must be integer, got string"
        ))),
        None => Err(Error::Protocol(format!(
            "{ctx}: missing field {index}"
        ))),
    }
}

fn cpp_string(fields: &[CppField], index: usize, ctx: &str) -> Result<String> {
    match fields.get(index) {
        Some(CppField::Str(value)) => Ok(value.clone()),
        Some(CppField::Int(_)) => Err(Error::Protocol(format!(
            "{ctx}: field {index} must be string, got integer"
        ))),
        None => Err(Error::Protocol(format!(
            "{ctx}: missing field {index}"
        ))),
    }
}

fn suzuki_table_rows<'a>(text: &'a str, marker: &str, ctx: &str) -> Result<Vec<&'a str>> {
    let mut rows = Vec::new();
    let mut state = 0u8;
    for line in text.lines() {
        let trimmed = line.trim();
        match state {
            0 => {
                if trimmed.starts_with(marker)
                    && trimmed.contains('[')
                    && trimmed.contains('=')
                {
                    if trimmed.ends_with('{') {
                        state = 1;
                    } else {
                        return Err(Error::Protocol(format!(
                            "{ctx}: table `{marker}` does not open with '{{'"
                        )));
                    }
                }
            }
            1 => {
                if trimmed == "};" {
                    state = 2;
                } else if trimmed.starts_with('{') {
                    rows.push(line);
                } else if !trimmed.is_empty() && !trimmed.starts_with("//") {
                    return Err(Error::Protocol(format!(
                        "{ctx}: unexpected line inside `{marker}` table: {trimmed:?}"
                    )));
                }
            }
            _ => {}
        }
    }
    if state == 0 {
        return Err(Error::Protocol(format!(
            "{ctx}: missing table `{marker}`"
        )));
    }
    if state == 1 {
        return Err(Error::Protocol(format!(
            "{ctx}: unterminated table `{marker}`"
        )));
    }
    Ok(rows)
}

fn parse_suzuki_model_row(line: &str, ctx: &str) -> Result<(i64, i64, String, String, String)> {
    let body = strip_cpp_record(line, ctx)?;
    let fields = parse_cpp_fields(body, ctx)?;
    if fields.len() != 5 {
        return Err(Error::Protocol(format!(
            "{ctx}: expected 5 model fields, got {}",
            fields.len()
        )));
    }
    Ok((
        cpp_int(&fields, 0, ctx)?,
        cpp_int(&fields, 1, ctx)?,
        cpp_string(&fields, 2, ctx)?,
        cpp_string(&fields, 3, ctx)?,
        cpp_string(&fields, 4, ctx)?,
    ))
}

fn parse_suzuki_identity_row(line: &str, ctx: &str) -> Result<SuzukiIdentityRow> {
    let body = strip_cpp_record(line, ctx)?;
    let fields = parse_cpp_fields(body, ctx)?;
    if fields.len() != 7 {
        return Err(Error::Protocol(format!(
            "{ctx}: expected 7 identity fields, got {}",
            fields.len()
        )));
    }
    Ok(SuzukiIdentityRow {
        base_id: cpp_int(&fields, 0, ctx)?,
        variant_id: cpp_int(&fields, 1, ctx)?,
        cid: cpp_string(&fields, 2, ctx)?,
        name: cpp_string(&fields, 3, ctx)?,
        model: cpp_string(&fields, 4, ctx)?,
        attributes: cpp_string(&fields, 5, ctx)?,
        part_number: cpp_string(&fields, 6, ctx)?,
        provenance: RecordProvenance::new(
            SOURCE_SUZUKI_IDENTITY_H,
            LICENSE_PROPRIETARY,
            Confidence::ImportedUnverified,
        ),
    })
}

fn parse_suzuki_live_dpf_row(line: &str, ctx: &str) -> Result<SuzukiDpfLiveRow> {
    let body = strip_cpp_record(line, ctx)?;
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut ints = [0i64; 5];
    for slot in &mut ints {
        *slot = parse_cpp_int_at(body, &mut i, ctx)?;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b',' {
            return Err(Error::Protocol(format!(
                "{ctx}: expected ',' after integer field"
            )));
        }
        i += 1;
    }
    let label = parse_cpp_string_at(body, &mut i, ctx)?;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b',' {
        return Err(Error::Protocol(format!(
            "{ctx}: expected ',' after label"
        )));
    }
    i += 1;
    let unit = parse_cpp_string_at(body, &mut i, ctx)?;
    let mask = u64::try_from(ints[4])
        .map_err(|_| Error::Protocol(format!("{ctx}: negative mask value {}", ints[4])))?;
    Ok(SuzukiDpfLiveRow {
        spec_id: ints[0],
        lid: ints[1],
        offset: ints[2],
        width: ints[3],
        mask,
        label,
        unit,
        provenance: RecordProvenance::new(
            SOURCE_SUZUKI_LIVE_H,
            LICENSE_PROPRIETARY,
            Confidence::ImportedUnverified,
        ),
    })
}

fn parse_suzuki_dtc_definition_row(
    line: &str,
    ctx: &str,
) -> Result<(i64, String, String, String)> {
    let body = strip_cpp_record(line, ctx)?;
    let fields = parse_cpp_fields(body, ctx)?;
    if fields.len() != 4 {
        return Err(Error::Protocol(format!(
            "{ctx}: expected 4 DTC definition fields, got {}",
            fields.len()
        )));
    }
    Ok((
        cpp_int(&fields, 0, ctx)?,
        cpp_string(&fields, 1, ctx)?,
        cpp_string(&fields, 2, ctx)?,
        cpp_string(&fields, 3, ctx)?,
    ))
}

fn extract_model_labels(detail_json: &str, ctx: &str) -> Result<(String, Vec<String>)> {
    let value = json::parse(detail_json)?;
    let manufacturer = value
        .get("manufacturer")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    let mut short_names = Vec::new();
    if let Some(attributes) = value.get("attributes").and_then(Json::as_array) {
        for attribute in attributes {
            if let Some(name) = attribute.get("short_name").and_then(Json::as_str) {
                short_names.push(name.to_string());
            }
        }
    } else {
        return Err(Error::Protocol(format!(
            "{ctx}: model detail JSON missing `attributes` array"
        )));
    }
    Ok((manufacturer, short_names))
}

/// Parse the four Suzuki generated headers into a D13A/DPF summary.
pub fn parse_suzuki_summary(
    models_text: &str,
    identity_text: &str,
    live_text: &str,
    dtc_text: &str,
) -> Result<SuzukiD13aSummary> {
    let model_lines = suzuki_table_rows(
        models_text,
        "static const DbModelRecord kDbModels[]",
        "suzuki_models.generated.h",
    )?;
    let mut d13a_model_rows = Vec::new();
    let mut engine_1_3_model_rows = 0usize;
    for (index, line) in model_lines.iter().enumerate() {
        let ctx = format!("suzuki_models.generated.h row {}", index + 1);
        let (model_id, base_id, cid, part_number, detail) =
            parse_suzuki_model_row(line, &ctx)?;
        if detail.contains("ENGINE TYPE.1.3L DIESEL") {
            engine_1_3_model_rows += 1;
        }
        if line.contains("D13A") {
            let (manufacturer, short_names) = extract_model_labels(&detail, &ctx)?;
            d13a_model_rows.push(SuzukiModelRow {
                model_id,
                base_id,
                cid,
                part_number,
                manufacturer,
                short_names,
                d13a_occurrences: line.matches("D13A").count(),
                provenance: RecordProvenance::new(
                    SOURCE_SUZUKI_MODELS_H,
                    LICENSE_PROPRIETARY,
                    Confidence::ImportedUnverified,
                ),
            });
        }
    }

    let identity_lines = suzuki_table_rows(
        identity_text,
        "static const DbIdentityRecord kDbIdentities[]",
        "suzuki_identity.generated.h",
    )?;
    let mut d13a_identity_rows = Vec::new();
    let mut engine_1_3_identity_rows = 0usize;
    for (index, line) in identity_lines.iter().enumerate() {
        let ctx = format!("suzuki_identity.generated.h row {}", index + 1);
        let row = parse_suzuki_identity_row(line, &ctx)?;
        if row.attributes.contains("ENGINE TYPE.1.3L DIESEL") {
            engine_1_3_identity_rows += 1;
        }
        if line.contains("D13A") {
            d13a_identity_rows.push(row);
        }
    }

    let live_lines = suzuki_table_rows(
        live_text,
        "static const DbLiveSpec kDbLiveSpecs[]",
        "suzuki_live.generated.h",
    )?;
    let mut live_dpf_rows = Vec::new();
    for (index, line) in live_lines.iter().enumerate() {
        if line.contains("DPF") {
            let ctx = format!("suzuki_live.generated.h row {}", index + 1);
            live_dpf_rows.push(parse_suzuki_live_dpf_row(line, &ctx)?);
        }
    }

    let dtc_lines = suzuki_table_rows(
        dtc_text,
        "static const DbDtcDefinition kDbDtcDefinitions[]",
        "suzuki_dtc.generated.h",
    )?;
    let mut dtc_dpf_rows = Vec::new();
    for (index, line) in dtc_lines.iter().enumerate() {
        let ctx = format!("suzuki_dtc.generated.h row {}", index + 1);
        let (dtc_id, code, tr, en) = parse_suzuki_dtc_definition_row(line, &ctx)?;
        if code.contains("DPF")
            || tr.contains("DPF")
            || en.contains("DPF")
            || en.contains("Diesel Particulate Filter")
        {
            dtc_dpf_rows.push(SuzukiDpfDtcRow {
                dtc_id,
                code,
                tr,
                en,
                provenance: RecordProvenance::new(
                    SOURCE_SUZUKI_DTC_H,
                    LICENSE_PROPRIETARY,
                    Confidence::ImportedUnverified,
                ),
            });
        }
    }

    Ok(SuzukiD13aSummary {
        models_total_rows: model_lines.len(),
        d13a_model_rows,
        d13a_model_occurrences: models_text.matches("D13A").count(),
        engine_1_3_model_rows,
        identity_total_rows: identity_lines.len(),
        d13a_identity_rows,
        d13a_identity_occurrences: identity_text.matches("D13A").count(),
        engine_1_3_identity_rows,
        live_total_specs: live_lines.len(),
        live_dpf_rows,
        dtc_total_definitions: dtc_lines.len(),
        dtc_dpf_rows,
        provenance: RecordProvenance::new(
            "data/stellantis/fiat_tr/suzuki-passthru-pro",
            LICENSE_PROPRIETARY,
            Confidence::ImportedUnverified,
        ),
    })
}

// ---------------------------------------------------------------------------
// Aggregate dataset
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiatTrDataset {
    pub note: String,
    pub danardi_pids: Vec<DanardiPid>,
    pub dpf_monitor_pids: Vec<DpfMonitorPid>,
    pub clubalfa_contexts: Vec<ClubalfaContext>,
    pub opel_dpf: OpelDpfDataset,
    pub proxi_disclaimer: String,
    pub proxi_bytes: Vec<ProxiByte>,
    pub proxi_notes: Vec<String>,
    pub ducato_x250: DucatoCanDoc,
    pub ducato_2023: DucatoCanDoc,
    pub edc16c39: Edc16c39Compat,
    pub pdf_extracts: Vec<PdfExtract>,
    pub marelli: MarelliCatalog,
    pub suzuki: SuzukiD13aSummary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PidLookupHit {
    pub dataset: &'static str,
    pub header: String,
    pub did: u16,
    pub name: String,
    pub provenance: RecordProvenance,
}

impl PidLookupHit {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("dataset", jstr(self.dataset)),
                ("header", jstr(self.header.clone())),
                ("did", jstr(format!("0x{:04X}", self.did))),
                ("name", jstr(self.name.clone())),
            ],
            &self.provenance,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: &'static str,
    pub label: String,
    pub detail: String,
    pub provenance: RecordProvenance,
}

impl SearchHit {
    pub fn to_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("kind", jstr(self.kind)),
                ("label", jstr(self.label.clone())),
                ("detail", jstr(self.detail.clone())),
            ],
            &self.provenance,
        )
    }
}

fn resolve_fiat_dir(dir: &Path) -> PathBuf {
    let candidates = [
        dir.to_path_buf(),
        dir.join("stellantis/fiat_tr"),
        dir.join("data/stellantis/fiat_tr"),
    ];
    for candidate in candidates {
        if candidate
            .join("parsed/fiat_fca_29bit_uds_pids.json")
            .is_file()
        {
            return candidate;
        }
    }
    dir.to_path_buf()
}

impl FiatTrDataset {
    /// Load every source file from `dir` (accepts `data/stellantis/fiat_tr`,
    /// `data`, or a repository root containing `data/`).
    pub fn load(dir: &str) -> Result<Self> {
        Self::load_path(Path::new(dir))
    }

    pub fn load_path(dir: &Path) -> Result<Self> {
        let base = resolve_fiat_dir(dir);
        let parsed = base.join("parsed");
        let pids = parse_fiat_uds_pids_json(&read_text(
            &parsed.join("fiat_fca_29bit_uds_pids.json"),
        )?)?;
        let proxi =
            parse_proxi_json(&read_text(&parsed.join("fiat_proxi_bytes_verified.json"))?)?;
        let opel =
            parse_opel_dpf_json(&read_text(&parsed.join("opel_diesel_dpf_pids.json"))?)?;
        let ducato_x250 = parse_can_messages_markdown(
            &read_text(
                &base.join("ducato-x250-tr/docs/CAN_MESSAGES.md"),
            )?,
            SOURCE_DUCATO_X250_MD,
            LICENSE_POLYFORM_NONCOMMERCIAL,
        )?;
        let ducato_2023 = parse_can_messages_markdown(
            &read_text(
                &base.join("ducato-2023-tr/docs/CAN_MESSAGES.md"),
            )?,
            SOURCE_DUCATO_2023_MD,
            LICENSE_POLYFORM_NONCOMMERCIAL,
        )?;
        let edc16c39 = parse_edc16c39_compat(&read_text(
            &base.join("dpf-monitor/compatibile_ecu.txt"),
        )?)?;
        let pdf_extracts = parse_pdf_extracts(&read_text(
            &parsed.join("fiat_nuova_tipo_pdf_extracts.md"),
        )?)?;
        let marelli =
            parse_marelli_catalog(&read_text(&parsed.join("marelli_kalkofen_ecus.txt"))?)?;
        let suzuki_dir = base.join("suzuki-passthru-pro");
        let suzuki = parse_suzuki_summary(
            &read_text(&suzuki_dir.join("suzuki_models.generated.h"))?,
            &read_text(&suzuki_dir.join("suzuki_identity.generated.h"))?,
            &read_text(&suzuki_dir.join("suzuki_live.generated.h"))?,
            &read_text(&suzuki_dir.join("suzuki_dtc.generated.h"))?,
        )?;
        Ok(FiatTrDataset {
            note: pids.note,
            danardi_pids: pids.danardi_pids,
            dpf_monitor_pids: pids.dpf_monitor_pids,
            clubalfa_contexts: pids.clubalfa_contexts,
            opel_dpf: opel,
            proxi_disclaimer: proxi.disclaimer,
            proxi_bytes: proxi.bytes,
            proxi_notes: proxi.notes,
            ducato_x250,
            ducato_2023,
            edc16c39,
            pdf_extracts,
            marelli,
            suzuki,
        })
    }

    pub fn total_pids(&self) -> usize {
        self.danardi_pids.len()
            + self.dpf_monitor_pids.len()
            + self.clubalfa_contexts.len()
            + self.opel_dpf.pids.len()
    }

    pub fn filter_danardi(&self, filter: &str) -> Vec<&DanardiPid> {
        self.danardi_pids
            .iter()
            .filter(|pid| {
                matches_filter(
                    filter,
                    &[
                        &pid.name,
                        &pid.short,
                        &pid.header,
                        &pid.command,
                        &pid.formula,
                        &pid.unit,
                        &pid.upstream_source,
                    ],
                )
            })
            .collect()
    }

    pub fn filter_dpf_monitor(&self, filter: &str) -> Vec<&DpfMonitorPid> {
        self.dpf_monitor_pids
            .iter()
            .filter(|pid| {
                matches_filter(
                    filter,
                    &[
                        &pid.group,
                        &pid.name,
                        &pid.header,
                        &pid.service,
                        &pid.did,
                        &pid.bytes,
                        &pid.scale,
                        &pid.offset,
                        &pid.upstream_source,
                    ],
                )
            })
            .collect()
    }

    pub fn filter_clubalfa(&self, filter: &str) -> Vec<&ClubalfaContext> {
        self.clubalfa_contexts
            .iter()
            .filter(|context| {
                let commands = context.commands.join(" ");
                let page = context.page.to_string();
                matches_filter(
                    filter,
                    &[&context.text, &commands, &page],
                )
            })
            .collect()
    }

    pub fn filter_opel(&self, filter: &str) -> Vec<&OpelDpfPid> {
        self.opel_dpf
            .pids
            .iter()
            .filter(|pid| {
                matches_filter(
                    filter,
                    &[
                        &pid.command,
                        &pid.name,
                        pid.unit.as_deref().unwrap_or(""),
                        &self.opel_dpf.header,
                        &self.opel_dpf.upstream_source,
                    ],
                )
            })
            .collect()
    }

    pub fn filter_proxi(&self, filter: &str) -> Vec<&ProxiByte> {
        self.proxi_bytes
            .iter()
            .filter(|byte| {
                let mut fields = vec![
                    byte.byte_index.to_string(),
                    byte.feature.clone(),
                    byte.platforms.join(" "),
                    byte.sources.join(" "),
                    byte.provenance.confidence.as_str().to_string(),
                ];
                for (key, value) in &byte.values {
                    fields.push(format!("{key} {value}"));
                }
                let refs: Vec<&str> = fields.iter().map(String::as_str).collect();
                matches_filter(filter, &refs)
            })
            .collect()
    }

    pub fn filter_edc16c39(&self, filter: &str) -> Vec<&Edc16c39Entry> {
        self.edc16c39
            .entries
            .iter()
            .filter(|entry| {
                matches_filter(
                    filter,
                    &[&entry.make, &entry.model, &entry.engine, &entry.raw_line],
                )
            })
            .collect()
    }

    pub fn filter_marelli(&self, filter: &str) -> Vec<&MarelliRow> {
        self.marelli.filter(filter)
    }

    pub fn lookup_marelli_code(&self, code: &str) -> Vec<&MarelliRow> {
        self.marelli.lookup_code(code)
    }

    pub fn proxi_byte(&self, byte: u16) -> Option<&ProxiByte> {
        self.proxi_bytes
            .iter()
            .find(|record| record.byte_index == byte)
    }

    /// Look up grounded 0x22 DID readers for an FCA header (accepts `18DA10F1`
    /// or the 6-digit shorthand `DA10F1`) and DID.
    pub fn lookup_did(&self, header: &str, did: u16) -> Vec<PidLookupHit> {
        let wanted = canonical_header(header);
        let mut out = Vec::new();
        for pid in &self.danardi_pids {
            if canonical_header(&pid.header) == wanted && pid.did == Some(did) {
                out.push(PidLookupHit {
                    dataset: "danardi78",
                    header: pid.header.clone(),
                    did,
                    name: pid.name.clone(),
                    provenance: pid.provenance.clone(),
                });
            }
        }
        for pid in &self.dpf_monitor_pids {
            if canonical_header(&pid.header) == wanted
                && pid.service_id == Some(0x22)
                && pid.did_id == Some(did)
            {
                out.push(PidLookupHit {
                    dataset: "dpf_monitor",
                    header: pid.header.clone(),
                    did,
                    name: pid.name.clone(),
                    provenance: pid.provenance.clone(),
                });
            }
        }
        out
    }

    pub fn confidence_breakdown(&self) -> BTreeMap<&'static str, usize> {
        let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        for confidence in Confidence::ALL {
            counts.insert(confidence.as_str(), 0);
        }
        let mut bump = |confidence: Confidence| {
            *counts.entry(confidence.as_str()).or_insert(0) += 1;
        };
        for pid in &self.danardi_pids {
            bump(pid.provenance.confidence);
        }
        for pid in &self.dpf_monitor_pids {
            bump(pid.provenance.confidence);
        }
        for context in &self.clubalfa_contexts {
            bump(context.provenance.confidence);
        }
        for pid in &self.opel_dpf.pids {
            bump(pid.provenance.confidence);
        }
        for proxi in &self.proxi_bytes {
            bump(proxi.provenance.confidence);
        }
        for table in &self.ducato_x250.tables {
            for row in &table.rows {
                bump(row.provenance.confidence);
            }
        }
        for table in &self.ducato_2023.tables {
            for row in &table.rows {
                bump(row.provenance.confidence);
            }
        }
        for entry in &self.edc16c39.entries {
            bump(entry.provenance.confidence);
        }
        for row in &self.marelli.rows {
            bump(row.provenance.confidence);
        }
        for extract in &self.pdf_extracts {
            bump(extract.provenance.confidence);
        }
        for row in &self.suzuki.d13a_model_rows {
            bump(row.provenance.confidence);
        }
        for row in &self.suzuki.d13a_identity_rows {
            bump(row.provenance.confidence);
        }
        for row in &self.suzuki.live_dpf_rows {
            bump(row.provenance.confidence);
        }
        for row in &self.suzuki.dtc_dpf_rows {
            bump(row.provenance.confidence);
        }
        counts
    }

    fn counts_json(&self) -> Json {
        Json::Object(vec![
            (
                "danardi78_pids".to_string(),
                jnum_u(self.danardi_pids.len()),
            ),
            (
                "dpf_monitor_pids".to_string(),
                jnum_u(self.dpf_monitor_pids.len()),
            ),
            (
                "clubalfa_contexts".to_string(),
                jnum_u(self.clubalfa_contexts.len()),
            ),
            (
                "opel_dpf_pids".to_string(),
                jnum_u(self.opel_dpf.pids.len()),
            ),
            ("proxi_bytes".to_string(), jnum_u(self.proxi_bytes.len())),
            (
                "ducato_x250_tables".to_string(),
                jnum_u(self.ducato_x250.table_count()),
            ),
            (
                "ducato_x250_rows".to_string(),
                jnum_u(self.ducato_x250.row_count()),
            ),
            (
                "ducato_2023_tables".to_string(),
                jnum_u(self.ducato_2023.table_count()),
            ),
            (
                "ducato_2023_rows".to_string(),
                jnum_u(self.ducato_2023.row_count()),
            ),
            (
                "edc16c39_vehicles".to_string(),
                jnum_u(self.edc16c39.entries.len()),
            ),
            ("pdf_extracts".to_string(), jnum_u(self.pdf_extracts.len())),
            ("marelli_rows".to_string(), jnum_u(self.marelli.rows.len())),
            (
                "suzuki_models_total_rows".to_string(),
                jnum_u(self.suzuki.models_total_rows),
            ),
            (
                "suzuki_d13a_model_rows".to_string(),
                jnum_u(self.suzuki.d13a_model_rows.len()),
            ),
            (
                "suzuki_d13a_model_occurrences".to_string(),
                jnum_u(self.suzuki.d13a_model_occurrences),
            ),
            (
                "suzuki_identity_total_rows".to_string(),
                jnum_u(self.suzuki.identity_total_rows),
            ),
            (
                "suzuki_d13a_identity_rows".to_string(),
                jnum_u(self.suzuki.d13a_identity_rows.len()),
            ),
            (
                "suzuki_d13a_identity_occurrences".to_string(),
                jnum_u(self.suzuki.d13a_identity_occurrences),
            ),
            (
                "suzuki_live_total_specs".to_string(),
                jnum_u(self.suzuki.live_total_specs),
            ),
            (
                "suzuki_live_dpf_rows".to_string(),
                jnum_u(self.suzuki.live_dpf_rows.len()),
            ),
            (
                "suzuki_dtc_total_definitions".to_string(),
                jnum_u(self.suzuki.dtc_total_definitions),
            ),
            (
                "suzuki_dtc_dpf_rows".to_string(),
                jnum_u(self.suzuki.dtc_dpf_rows.len()),
            ),
            ("total_records".to_string(), jnum_u(self.leaf_record_count())),
        ])
    }

    fn leaf_record_count(&self) -> usize {
        self.danardi_pids.len()
            + self.dpf_monitor_pids.len()
            + self.clubalfa_contexts.len()
            + self.opel_dpf.pids.len()
            + self.proxi_bytes.len()
            + self.ducato_x250.row_count()
            + self.ducato_2023.row_count()
            + self.edc16c39.entries.len()
            + self.marelli.rows.len()
            + self.pdf_extracts.len()
            + self.suzuki.d13a_model_rows.len()
            + self.suzuki.d13a_identity_rows.len()
            + self.suzuki.live_dpf_rows.len()
            + self.suzuki.dtc_dpf_rows.len()
    }

    fn aggregate_provenance() -> RecordProvenance {
        RecordProvenance::new(
            SOURCE_FIAT_TR_DIR,
            LICENSE_UNSPECIFIED,
            Confidence::ImportedUnverified,
        )
    }

    pub fn summary_json(&self) -> Json {
        let breakdown: Vec<(&str, Json)> = self
            .confidence_breakdown()
            .into_iter()
            .map(|(key, count)| (key, jnum_u(count)))
            .collect();
        let mut fields = vec![
            ("counts", self.counts_json()),
            ("confidence_breakdown", Json::Object(
                breakdown
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), value))
                    .collect(),
            )),
            (
                "proxi_byte_indices",
                Json::Array(
                    self.proxi_bytes
                        .iter()
                        .map(|b| jnum_u(b.byte_index as usize))
                        .collect(),
                ),
            ),
            ("marelli_summary", self.marelli.summary_json()),
            ("suzuki_summary", self.suzuki.counts_json()),
            ("note", jstr(self.note.clone())),
            ("proxi_disclaimer", jstr(self.proxi_disclaimer.clone())),
        ];
        let mut entries: Vec<(String, Json)> = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(Self::aggregate_provenance().json_entries());
        Json::Object(entries)
    }

    pub fn summary_json_string(&self) -> String {
        json::stringify(&self.summary_json())
    }

    pub fn pids_json(&self, filter: Option<&str>) -> Json {
        let query = filter.unwrap_or("");
        let danardi = self.filter_danardi(query);
        let dpf_monitor = self.filter_dpf_monitor(query);
        let clubalfa = self.filter_clubalfa(query);
        let opel = self.filter_opel(query);
        let total = danardi.len() + dpf_monitor.len() + clubalfa.len() + opel.len();
        let mut fields = vec![
            (
                "filter",
                filter
                    .map(jstr)
                    .unwrap_or(Json::Null),
            ),
            ("count", jnum_u(total)),
            ("danardi78_count", jnum_u(danardi.len())),
            ("dpf_monitor_count", jnum_u(dpf_monitor.len())),
            ("clubalfa_count", jnum_u(clubalfa.len())),
            ("opel_dpf_count", jnum_u(opel.len())),
            (
                "danardi78",
                Json::Array(danardi.iter().map(|pid| pid.to_json()).collect()),
            ),
            (
                "dpf_monitor",
                Json::Array(dpf_monitor.iter().map(|pid| pid.to_json()).collect()),
            ),
            (
                "clubalfa",
                Json::Array(clubalfa.iter().map(|ctx| ctx.to_json()).collect()),
            ),
            (
                "opel_dpf",
                Json::Array(opel.iter().map(|pid| pid.to_json()).collect()),
            ),
        ];
        let mut entries = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(Self::aggregate_provenance().json_entries());
        Json::Object(entries)
    }

    pub fn pids_json_string(&self, filter: Option<&str>) -> String {
        json::stringify(&self.pids_json(filter))
    }

    pub fn proxi_json(&self, byte: Option<u16>) -> Json {
        let matches: Vec<&ProxiByte> = self
            .proxi_bytes
            .iter()
            .filter(|record| byte.is_none_or(|wanted| record.byte_index == wanted))
            .collect();
        let mut fields = vec![
            (
                "byte",
                byte.map(|value| jnum_u(value as usize))
                    .unwrap_or(Json::Null),
            ),
            ("count", jnum_u(matches.len())),
            ("disclaimer", jstr(self.proxi_disclaimer.clone())),
            ("notes", jarray_strings(&self.proxi_notes)),
            (
                "bytes",
                Json::Array(matches.iter().map(|record| record.to_json()).collect()),
            ),
        ];
        let mut entries = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(Self::aggregate_provenance().json_entries());
        Json::Object(entries)
    }

    pub fn proxi_json_string(&self, byte: Option<u16>) -> String {
        json::stringify(&self.proxi_json(byte))
    }

    pub fn ducato_json(&self) -> Json {
        let mut fields = vec![
            (
                "x250_tables",
                jnum_u(self.ducato_x250.table_count()),
            ),
            (
                "x250_rows",
                jnum_u(self.ducato_x250.row_count()),
            ),
            (
                "ducato_2023_tables",
                jnum_u(self.ducato_2023.table_count()),
            ),
            (
                "ducato_2023_rows",
                jnum_u(self.ducato_2023.row_count()),
            ),
            ("ducato_x250", self.ducato_x250.to_json()),
            ("ducato_2023", self.ducato_2023.to_json()),
        ];
        let mut entries = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(Self::aggregate_provenance().json_entries());
        Json::Object(entries)
    }

    pub fn ducato_json_string(&self) -> String {
        json::stringify(&self.ducato_json())
    }

    pub fn marelli_json(&self, filter: Option<&str>) -> Json {
        let query = filter.unwrap_or("");
        let rows = self.filter_marelli(query);
        let mut fields = vec![
            (
                "filter",
                filter
                    .map(jstr)
                    .unwrap_or(Json::Null),
            ),
            ("count", jnum_u(rows.len())),
            ("total", jnum_u(self.marelli.rows.len())),
            ("summary", self.marelli.summary_json()),
            (
                "rows",
                Json::Array(rows.iter().map(|row| row.to_json()).collect()),
            ),
        ];
        let mut entries = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(
            RecordProvenance::new(
                SOURCE_MARELLI_TXT,
                LICENSE_UNSPECIFIED,
                Confidence::ImportedUnverified,
            )
            .json_entries(),
        );
        Json::Object(entries)
    }

    pub fn marelli_json_string(&self, filter: Option<&str>) -> String {
        json::stringify(&self.marelli_json(filter))
    }

    pub fn edc16c39_json(&self) -> Json {
        jobject_with_provenance(
            vec![
                ("ecu_header", jstr(self.edc16c39.ecu_header.clone())),
                ("count", jnum_u(self.edc16c39.entries.len())),
                (
                    "entries",
                    Json::Array(
                        self.edc16c39
                            .entries
                            .iter()
                            .map(Edc16c39Entry::to_json)
                            .collect(),
                    ),
                ),
            ],
            &self.edc16c39.provenance,
        )
    }

    pub fn pdf_extracts_json(&self) -> Json {
        let provenance = RecordProvenance::new(
            SOURCE_PDF_EXTRACTS_MD,
            LICENSE_PROPRIETARY,
            Confidence::OemManual,
        );
        jobject_with_provenance(
            vec![
                ("count", jnum_u(self.pdf_extracts.len())),
                (
                    "extracts",
                    Json::Array(
                        self.pdf_extracts
                            .iter()
                            .map(PdfExtract::to_json)
                            .collect(),
                    ),
                ),
            ],
            &provenance,
        )
    }

    pub fn suzuki_json(&self) -> Json {
        self.suzuki.to_json()
    }

    /// Case-insensitive substring search across all parsed record groups.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let push = |kind: &'static str,
                        label: String,
                        detail: String,
                        provenance: RecordProvenance,
                        hits: &mut Vec<SearchHit>| {
            if hits.len() < limit {
                hits.push(SearchHit {
                    kind,
                    label,
                    detail,
                    provenance,
                });
            }
        };
        for pid in &self.danardi_pids {
            if hits.len() >= limit {
                break;
            }
            if matches_search(
                query,
                &[
                    &pid.name,
                    &pid.short,
                    &pid.header,
                    &pid.command,
                    &pid.formula,
                    &pid.unit,
                    &pid.upstream_source,
                ],
            ) {
                push(
                    "danardi78_pid",
                    pid.name.clone(),
                    format!("{} {} ({})", pid.header, pid.command, pid.formula),
                    pid.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for pid in &self.dpf_monitor_pids {
            if hits.len() >= limit {
                break;
            }
            if matches_search(
                query,
                &[
                    &pid.group,
                    &pid.name,
                    &pid.header,
                    &pid.service,
                    &pid.did,
                    &pid.bytes,
                    &pid.scale,
                    &pid.offset,
                    &pid.upstream_source,
                ],
            ) {
                push(
                    "dpf_monitor_pid",
                    pid.name.clone(),
                    format!(
                        "{} svc {} did {} bytes {}",
                        pid.header, pid.service, pid.did, pid.bytes
                    ),
                    pid.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for context in &self.clubalfa_contexts {
            if hits.len() >= limit {
                break;
            }
            let commands = context.commands.join(" ");
            let page = context.page.to_string();
            if matches_search(query, &[&context.text, &commands, &page]) {
                push(
                    "clubalfa_context",
                    format!("page {}", context.page),
                    context.text.clone(),
                    context.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for pid in &self.opel_dpf.pids {
            if hits.len() >= limit {
                break;
            }
            if matches_search(
                query,
                &[
                    &pid.command,
                    &pid.name,
                    pid.unit.as_deref().unwrap_or(""),
                    &self.opel_dpf.header,
                    &self.opel_dpf.upstream_source,
                ],
            ) {
                push(
                    "opel_dpf_pid",
                    pid.name.clone(),
                    format!("{} {}", self.opel_dpf.header, pid.command),
                    pid.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for proxi in &self.proxi_bytes {
            if hits.len() >= limit {
                break;
            }
            let mut fields = vec![
                proxi.byte_index.to_string(),
                proxi.feature.clone(),
                proxi.platforms.join(" "),
                proxi.sources.join(" "),
                proxi.provenance.confidence.as_str().to_string(),
            ];
            for (key, value) in &proxi.values {
                fields.push(format!("{key} {value}"));
            }
            let refs: Vec<&str> = fields.iter().map(String::as_str).collect();
            if matches_search(query, &refs) {
                push(
                    "proxi_byte",
                    format!("byte {}", proxi.byte_index),
                    proxi.feature.clone(),
                    proxi.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for doc in [&self.ducato_x250, &self.ducato_2023] {
            for table in &doc.tables {
                for row in &table.rows {
                    if hits.len() >= limit {
                        break;
                    }
                    let cells_joined = row.cells.join(" | ");
                    let cells: Vec<&str> =
                        row.cells.iter().map(String::as_str).collect();
                    if matches_search(query, &[&table.section, &cells_joined])
                        || matches_search(query, &cells)
                    {
                        push(
                            "ducato_can_row",
                            table.section.clone(),
                            cells_joined,
                            row.provenance.clone(),
                            &mut hits,
                        );
                    }
                }
            }
        }
        for entry in &self.edc16c39.entries {
            if hits.len() >= limit {
                break;
            }
            if matches_search(
                query,
                &[&entry.make, &entry.model, &entry.engine, &entry.raw_line],
            ) {
                push(
                    "edc16c39_vehicle",
                    format!("{} {} {}", entry.make, entry.model, entry.engine),
                    entry.raw_line.clone(),
                    entry.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for row in &self.marelli.rows {
            if hits.len() >= limit {
                break;
            }
            let codes = format!(
                "{} {}",
                row.mjd_codes.join(" "),
                row.iaw_codes.join(" ")
            );
            if matches_search(query, &[&row.raw, &codes]) {
                push(
                    "marelli_row",
                    format!("line {}", row.line_no),
                    row.raw.clone(),
                    row.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for extract in &self.pdf_extracts {
            if hits.len() >= limit {
                break;
            }
            if matches_search(query, &[&extract.text]) {
                push(
                    "pdf_extract",
                    format!("line {}", extract.line),
                    extract.text.lines().next().unwrap_or("").to_string(),
                    extract.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for row in &self.suzuki.d13a_model_rows {
            if hits.len() >= limit {
                break;
            }
            let names = row.short_names.join(" ");
            if matches_search(query, &[&names, &row.cid, &row.part_number, &row.manufacturer]) {
                push(
                    "suzuki_d13a_model",
                    format!("model {}", row.model_id),
                    names,
                    row.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for row in &self.suzuki.d13a_identity_rows {
            if hits.len() >= limit {
                break;
            }
            if matches_search(
                query,
                &[
                    &row.name,
                    &row.model,
                    &row.attributes,
                    &row.cid,
                    &row.part_number,
                ],
            ) {
                push(
                    "suzuki_d13a_identity",
                    row.name.clone(),
                    format!("{} | {}", row.model, row.attributes),
                    row.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for row in &self.suzuki.live_dpf_rows {
            if hits.len() >= limit {
                break;
            }
            if matches_search(query, &[&row.label, &row.unit]) {
                push(
                    "suzuki_dpf_live",
                    row.label.clone(),
                    format!("spec {} lid {} offset {} width {}", row.spec_id, row.lid, row.offset, row.width),
                    row.provenance.clone(),
                    &mut hits,
                );
            }
        }
        for row in &self.suzuki.dtc_dpf_rows {
            if hits.len() >= limit {
                break;
            }
            if matches_search(query, &[&row.code, &row.tr, &row.en]) {
                push(
                    "suzuki_dpf_dtc",
                    row.code.clone(),
                    format!("{} / {}", row.tr, row.en),
                    row.provenance.clone(),
                    &mut hits,
                );
            }
        }
        hits
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        let hits = self.search(query, limit);
        let mut fields = vec![
            ("query", jstr(query)),
            ("limit", jnum_u(limit)),
            ("count", jnum_u(hits.len())),
            (
                "hits",
                Json::Array(hits.iter().map(SearchHit::to_json).collect()),
            ),
        ];
        let mut entries = Vec::new();
        for (key, value) in fields.drain(..) {
            entries.push((key.to_string(), value));
        }
        entries.extend(Self::aggregate_provenance().json_entries());
        Json::Object(entries)
    }

    /// JSON helper for the future CLI:
    /// `fiat-tr <dir> summary|pids [filter]|proxi [byte]|ducato|marelli [filter]`.
    pub fn cli_json(&self, subcommand: &str, arg: Option<&str>) -> Result<String> {
        match subcommand.trim() {
            "summary" => Ok(self.summary_json_string()),
            "pids" => Ok(self.pids_json_string(arg)),
            "proxi" => {
                let byte = match arg.map(str::trim).filter(|s| !s.is_empty()) {
                    None => None,
                    Some(raw) => Some(parse_proxi_byte_arg(raw)?),
                };
                Ok(self.proxi_json_string(byte))
            }
            "ducato" => Ok(self.ducato_json_string()),
            "marelli" => Ok(self.marelli_json_string(arg)),
            other => Err(Error::Protocol(format!(
                "unknown fiat-tr subcommand {other:?} (expected summary|pids|proxi|ducato|marelli)"
            ))),
        }
    }
}

fn parse_proxi_byte_arg(raw: &str) -> Result<u16> {
    let trimmed = raw.trim();
    let value = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u16::from_str_radix(hex, 16)
            .map_err(|e| Error::Protocol(format!("invalid proxi byte {raw:?}: {e}")))?
    } else {
        trimmed
            .parse::<u16>()
            .map_err(|e| Error::Protocol(format!("invalid proxi byte {raw:?}: {e}")))?
    };
    if value > 255 {
        return Err(Error::Protocol(format!(
            "proxi byte {value} out of 0..=255 range"
        )));
    }
    Ok(value)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands;
    use crate::ddt4all_ecu::{simulate_read_did, EcuDatabase, ImportedTransport};
    use crate::json;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::collections::BTreeMap;
    use std::sync::OnceLock;

    fn data_root() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [
            manifest.join("../../data"),
            PathBuf::from("data"),
            PathBuf::from("../../../data"),
        ]
        .into_iter()
        .find(|candidate| {
            candidate
                .join("stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json")
                .is_file()
        })
    }

    fn real_dataset() -> Option<&'static FiatTrDataset> {
        let root = data_root()?;
        static CACHE: OnceLock<FiatTrDataset> = OnceLock::new();
        Some(CACHE.get_or_init(|| {
            FiatTrDataset::load_path(&root.join("stellantis/fiat_tr"))
                .expect("load real Fiat TR data")
        }))
    }

    fn assert_provenance_contract(value: &Json, path: &str) {
        match value {
            Json::Object(entries) => {
                let has_any = entries.iter().any(|(key, _)| {
                    matches!(
                        key.as_str(),
                        "source" | "license" | "confidence" | "vehicle_verified"
                    )
                });
                if has_any {
                    for key in ["source", "license", "confidence", "vehicle_verified"] {
                        assert!(
                            entries.iter().any(|(k, _)| k == key),
                            "{path}: object with provenance fields is missing `{key}`"
                        );
                    }
                    let source = value.get("source").and_then(Json::as_str).unwrap();
                    assert!(!source.is_empty(), "{path}: empty source");
                    let license = value.get("license").and_then(Json::as_str).unwrap();
                    assert!(!license.is_empty(), "{path}: empty license");
                    let confidence = value.get("confidence").and_then(Json::as_str).unwrap();
                    assert!(
                        Confidence::parse(confidence).is_some(),
                        "{path}: invalid confidence {confidence:?}"
                    );
                    assert_eq!(
                        value.get("vehicle_verified"),
                        Some(&Json::Bool(false)),
                        "{path}: vehicle_verified must always be false"
                    );
                }
                for (key, child) in entries {
                    assert_provenance_contract(child, &format!("{path}.{key}"));
                }
            }
            Json::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    assert_provenance_contract(item, &format!("{path}[{index}]"));
                }
            }
            _ => {}
        }
    }

    #[test]
    fn fiat_uds_pids_real_counts_lookup_and_search() {
        let Some(ds) = real_dataset() else {
            return;
        };
        assert_eq!(ds.danardi_pids.len(), 177);
        assert_eq!(ds.dpf_monitor_pids.len(), 51);
        assert_eq!(ds.clubalfa_contexts.len(), 55);
        assert_eq!(ds.opel_dpf.pids.len(), 5);
        assert_eq!(ds.total_pids(), 288);

        let mut danardi_headers: BTreeMap<&str, usize> = BTreeMap::new();
        for pid in &ds.danardi_pids {
            *danardi_headers.entry(pid.header.as_str()).or_insert(0) += 1;
        }
        assert_eq!(danardi_headers.get("DA10F1"), Some(&129));
        assert_eq!(danardi_headers.get("DABAF1"), Some(&15));
        assert_eq!(danardi_headers.get("DB33F1"), Some(&11));
        assert_eq!(danardi_headers.get("DAC7F1"), Some(&8));
        assert_eq!(danardi_headers.get("DA40F1"), Some(&7));
        assert_eq!(danardi_headers.get("DA18F1"), Some(&5));
        assert_eq!(danardi_headers.get("DA2AF1"), Some(&1));
        assert_eq!(danardi_headers.get("DA60F1"), Some(&1));
        assert_eq!(
            ds.danardi_pids
                .iter()
                .filter(|pid| pid.command.starts_with("22"))
                .count(),
            166
        );
        assert_eq!(
            ds.danardi_pids
                .iter()
                .filter(|pid| pid.command.starts_with("01"))
                .count(),
            11
        );
        assert_eq!(
            ds.danardi_pids
                .iter()
                .filter(|pid| pid.did.is_some())
                .count(),
            151
        );

        let first = &ds.danardi_pids[0];
        assert_eq!(first.name, "DPF clogging (DA10F1)");
        assert_eq!(first.short, "DPF");
        assert_eq!(first.header, "DA10F1");
        assert_eq!(first.command, "2218E4");
        assert_eq!(first.did, Some(0x18E4));
        assert_eq!(first.formula, "((A*256)+B)*1000/65535");
        assert_eq!(first.unit, "%");
        assert_eq!(first.min, "0.0");
        assert_eq!(first.max, "100.0");
        assert_eq!(
            first.upstream_source,
            "danardi78/Alfaromeo-Giulia-Stelvio-PIDs/custompids.csv"
        );
        assert_eq!(first.provenance.source, SOURCE_FCA_PIDS_JSON);
        assert_eq!(first.provenance.license, LICENSE_UNSPECIFIED);
        assert_eq!(first.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!first.provenance.vehicle_verified());

        let monitor_first = &ds.dpf_monitor_pids[0];
        assert_eq!(monitor_first.group, "STANDARD_PIDS");
        assert_eq!(monitor_first.name, "RPM");
        assert!(monitor_first.active_default);
        assert_eq!(monitor_first.header, "0x18daf1fa");
        assert_eq!(monitor_first.header_id, Some(0x18DAF1FA));
        assert_eq!(monitor_first.service_id, Some(0x01));
        assert_eq!(monitor_first.did_id, Some(0x000C));
        assert_eq!(monitor_first.bytes_len, Some(2));
        assert_eq!(monitor_first.provenance.license, LICENSE_MIT);
        assert_eq!(monitor_first.provenance.source, SOURCE_FCA_PIDS_JSON);

        let clogging = ds
            .dpf_monitor_pids
            .iter()
            .find(|pid| pid.name == "DPF_CLOGGING")
            .expect("DPF_CLOGGING row");
        assert_eq!(clogging.header, "0x18DA10F1");
        assert_eq!(clogging.header_id, Some(0x18DA10F1));
        assert_eq!(clogging.service_id, Some(0x22));
        assert_eq!(clogging.did, "0x18E4");
        assert_eq!(clogging.did_id, Some(0x18E4));
        assert_eq!(clogging.bytes, "0x02");
        assert!(!clogging.active_default);
        assert_eq!(clogging.scale, "1000.0/65535.0");
        assert_eq!(
            clogging.upstream_source,
            "dixtone/GiuliaAndStelvioDPFMonitor/src/myApplication.cpp"
        );

        let mut monitor_groups: BTreeMap<&str, usize> = BTreeMap::new();
        for pid in &ds.dpf_monitor_pids {
            *monitor_groups.entry(pid.group.as_str()).or_insert(0) += 1;
        }
        assert_eq!(monitor_groups.get("MAIN_PIDS"), Some(&19));
        assert_eq!(monitor_groups.get("ENG_PIDS"), Some(&8));
        assert_eq!(monitor_groups.get("TIRES_PIDS"), Some(&8));
        assert_eq!(monitor_groups.get("SERVICE_PIDS"), Some(&7));
        assert_eq!(monitor_groups.get("BATTERY_PIDS"), Some(&3));
        assert_eq!(monitor_groups.get("GAS_PIDS"), Some(&3));
        assert_eq!(monitor_groups.get("REMOTEKEY_PIDS"), Some(&2));
        assert_eq!(monitor_groups.get("STANDARD_PIDS"), Some(&1));

        let club_first = &ds.clubalfa_contexts[0];
        assert_eq!(club_first.page, 9);
        assert_eq!(club_first.text, "-> request = 221302");
        assert_eq!(club_first.commands, vec!["221302".to_string()]);
        assert_eq!(club_first.provenance.confidence, Confidence::ForumReported);
        let mut pages: BTreeMap<u32, usize> = BTreeMap::new();
        let mut all_commands = Vec::new();
        for context in &ds.clubalfa_contexts {
            *pages.entry(context.page).or_insert(0) += 1;
            assert!(!context.commands.is_empty());
            all_commands.extend(context.commands.iter().cloned());
        }
        assert_eq!(pages.get(&9), Some(&30));
        assert_eq!(pages.get(&10), Some(&15));
        assert_eq!(pages.get(&11), Some(&4));
        assert_eq!(pages.get(&13), Some(&4));
        assert_eq!(pages.get(&14), Some(&2));
        assert_eq!(all_commands.len(), 55);
        assert_eq!(
            all_commands
                .iter()
                .collect::<BTreeSet<&String>>()
                .len(),
            15
        );
        assert_eq!(
            ds.clubalfa_contexts[54].text,
            "OBD Mode&PID -- 221018"
        );

        assert_eq!(ds.opel_dpf.header, "7E0");
        assert_eq!(
            ds.opel_dpf.upstream_source,
            "miery/ESP32-LGVL-OBD2-DPF-Monitor (Opel Astra J A17DTJ diesel, ATSH7E0)"
        );
        assert_eq!(ds.opel_dpf.pids.len(), 5);
        assert_eq!(
            ds.opel_dpf.raw_22_tokens_in_code,
            vec![
                "220005".to_string(),
                "223035".to_string(),
                "223274".to_string(),
                "223275".to_string(),
                "223277".to_string()
            ]
        );
        let opel_first = &ds.opel_dpf.pids[0];
        assert_eq!(opel_first.command, "223275");
        assert_eq!(opel_first.name, "DPF Soot Level");
        assert_eq!(opel_first.unit.as_deref(), Some("%"));
        assert_eq!(opel_first.did, Some(0x3275));
        assert_eq!(opel_first.provenance.license, LICENSE_MIT);
        let opel_no_unit = &ds.opel_dpf.pids[2];
        assert_eq!(opel_no_unit.command, "223035");
        assert_eq!(opel_no_unit.name, "DPF Differential Pressure");
        assert_eq!(opel_no_unit.unit, None);
        let opel_last = &ds.opel_dpf.pids[4];
        assert_eq!(opel_last.command, "220005");
        assert_eq!(opel_last.name, "Engine Coolant Temperature (ECT)");
        assert_eq!(opel_last.unit.as_deref(), Some("C"));
        assert_eq!(opel_last.did, Some(0x0005));

        assert_eq!(ds.filter_danardi("DPF").len(), 22);
        assert_eq!(ds.filter_danardi("DA10F1").len(), 129);
        assert_eq!(ds.filter_danardi("2218E4").len(), 1);
        assert_eq!(ds.filter_danardi("18DA10F1").len(), 0);
        assert_eq!(ds.filter_dpf_monitor("DPF").len(), 51);
        assert_eq!(ds.filter_clubalfa("221308").len(), 2);
        assert_eq!(ds.filter_opel("DPF").len(), 5);

        let lookup = ds.lookup_did("18DA10F1", 0x18E4);
        assert_eq!(lookup.len(), 2);
        assert!(lookup.iter().any(|hit| hit.dataset == "danardi78"
            && hit.name == "DPF clogging (DA10F1)"));
        assert!(lookup.iter().any(|hit| hit.dataset == "dpf_monitor"
            && hit.name == "DPF_CLOGGING"));
        assert_eq!(ds.lookup_did("DA10F1", 0x18E4).len(), 2);
        assert_eq!(ds.lookup_did("18DA18F1", 0x18E4).len(), 0);
        assert!(!lookup[0].provenance.vehicle_verified());

        let filtered = ds.pids_json(Some("DPF_CLOGGING"));
        assert_eq!(filtered.get("count").and_then(Json::as_u32), Some(1));
        assert_eq!(
            filtered.get("dpf_monitor_count").and_then(Json::as_u32),
            Some(1)
        );
        assert_provenance_contract(&filtered, "pids_json");
        let all = ds.pids_json(None);
        assert_eq!(all.get("count").and_then(Json::as_u32), Some(288));
        assert_provenance_contract(&all, "pids_json_all");
    }

    #[test]
    fn fiat_proxi_real_counts_lookup_and_search() {
        let Some(ds) = real_dataset() else {
            return;
        };
        assert_eq!(ds.proxi_bytes.len(), 16);
        let indices: Vec<u16> = ds.proxi_bytes.iter().map(|b| b.byte_index).collect();
        assert_eq!(
            indices,
            vec![
                51, 65, 86, 107, 109, 115, 121, 123, 130, 132, 133, 136, 148, 157, 160,
                235
            ]
        );
        let mut confidence_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for byte in &ds.proxi_bytes {
            *confidence_counts
                .entry(byte.provenance.confidence.as_str())
                .or_insert(0) += 1;
            assert_eq!(byte.provenance.source, SOURCE_PROXI_JSON);
            assert_eq!(byte.provenance.license, LICENSE_UNSPECIFIED);
            assert!(!byte.provenance.vehicle_verified());
            assert!(!byte.platforms.is_empty());
            assert!(!byte.sources.is_empty());
        }
        assert_eq!(
            confidence_counts.get("multi_source_confirmed"),
            Some(&8)
        );
        assert_eq!(confidence_counts.get("forum_reported"), Some(&8));

        let carplay = ds.proxi_byte(157).expect("PROXI byte 157");
        assert_eq!(carplay.platforms.len(), 1);
        assert_eq!(
            carplay.platforms[0],
            "Fiat Tipo/Egea 356 (2015+) / 500 / 500L / 500X / Abarth 595"
        );
        assert!(carplay.feature.contains("Apple CarPlay"));
        assert_eq!(
            carplay.values,
            vec![
                ("0x00".to_string(), "Disabled".to_string()),
                ("0x01".to_string(), "Enabled".to_string())
            ]
        );
        assert_eq!(carplay.value("0x01"), Some("Enabled"));
        assert_eq!(carplay.sources.len(), 4);
        assert_eq!(
            carplay.provenance.confidence,
            Confidence::MultiSourceConfirmed
        );

        let tft = ds.proxi_byte(65).expect("PROXI byte 65");
        assert!(tft.values.is_empty());
        assert_eq!(
            tft.provenance.confidence,
            Confidence::ForumReported
        );
        let terminator = ds.proxi_byte(235).expect("PROXI byte 235");
        assert_eq!(terminator.value("0x80"), Some("Extended 235-byte PROXI active"));
        assert_eq!(
            terminator.provenance.confidence,
            Confidence::MultiSourceConfirmed
        );
        assert_eq!(ds.proxi_byte(158), None);

        assert_eq!(ds.filter_proxi("CarPlay").len(), 6);
        assert_eq!(ds.filter_proxi("Abarth").len(), 7);
        assert_eq!(ds.filter_proxi("0x01").len(), 5);
        assert_eq!(ds.filter_proxi("navi").len(), 1);

        let one = ds.proxi_json(Some(157));
        assert_eq!(one.get("count").and_then(Json::as_u32), Some(1));
        assert_provenance_contract(&one, "proxi_json");
        let all = ds.proxi_json(None);
        assert_eq!(all.get("count").and_then(Json::as_u32), Some(16));
        assert_eq!(
            all.get("notes").and_then(Json::as_array).map(|a| a.len()),
            Some(2)
        );
        assert_provenance_contract(&all, "proxi_json_all");
    }

    #[test]
    fn ducato_can_tables_real_counts_and_lookup() {
        let Some(ds) = real_dataset() else {
            return;
        };
        let x250 = &ds.ducato_x250;
        assert_eq!(
            x250.title,
            "CAN message reference - tested 2009 Ducato X250 cluster"
        );
        assert_eq!(x250.provenance.source, SOURCE_DUCATO_X250_MD);
        assert_eq!(x250.provenance.license, LICENSE_POLYFORM_NONCOMMERCIAL);
        assert_eq!(x250.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!x250.provenance.vehicle_verified());
        assert_eq!(x250.table_count(), 6);
        assert_eq!(x250.row_count(), 40);
        let x250_row_counts: Vec<usize> = x250
            .tables
            .iter()
            .map(|table| table.rows.len())
            .collect();
        assert_eq!(x250_row_counts, vec![7, 10, 5, 9, 6, 3]);
        assert_eq!(
            x250.tables[0].section,
            "Frames used by the game firmware"
        );
        assert_eq!(
            x250.tables[0].headers,
            vec!["ID", "DLC", "Period (ms)", "Purpose"]
        );
        assert_eq!(
            x250.tables[0].rows[0].cells,
            vec![
                "281",
                "8",
                "50",
                "RPM, temperature, engine warnings, cruise"
            ]
        );
        assert_eq!(
            x250.tables[0].rows[6].cells,
            vec![
                "3C0",
                "8",
                "250",
                "Battery indicator (tested DLC8; captures elsewhere use DLC4)"
            ]
        );
        assert!(x250.tables[1]
            .section
            .starts_with("281 - baseline `00 00 80 38 01 00 00 00`"));
        assert_eq!(
            x250.tables[1].rows[0].cells[0],
            "b5 low, b6 high"
        );
        assert!(x250
            .tables
            .iter()
            .flat_map(|table| table.rows.iter())
            .all(|row| row.provenance.source == SOURCE_DUCATO_X250_MD
                && row.provenance.license == LICENSE_POLYFORM_NONCOMMERCIAL
                && row.provenance.confidence == Confidence::ImportedUnverified
                && !row.provenance.vehicle_verified()));
        assert_eq!(x250.lookup_rows("281").len(), 11);
        assert_eq!(x250.lookup_rows("3C0").len(), 1);
        assert!(x250.lookup_rows("999").is_empty());

        let y2023 = &ds.ducato_2023;
        assert_eq!(
            y2023.title,
            "CAN message reference - tested 2023 Ducato cluster"
        );
        assert_eq!(y2023.provenance.source, SOURCE_DUCATO_2023_MD);
        assert_eq!(
            y2023.provenance.license,
            LICENSE_POLYFORM_NONCOMMERCIAL
        );
        assert_eq!(y2023.table_count(), 12);
        assert_eq!(y2023.row_count(), 71);
        let y2023_row_counts: Vec<usize> = y2023
            .tables
            .iter()
            .map(|table| table.rows.len())
            .collect();
        assert_eq!(
            y2023_row_counts,
            vec![2, 10, 4, 2, 5, 7, 8, 4, 6, 8, 6, 9]
        );
        assert_eq!(
            y2023.tables[0].headers,
            vec!["Bus", "Speed", "Cluster pins", "What lives there"]
        );
        assert_eq!(
            y2023.tables[0].rows[0].cells,
            vec![
                "Body CAN",
                "**125 kbit/s**",
                "5 / 6 (same positions as the 2009 X250)",
                "Body status 356"
            ]
        );
        assert_eq!(
            y2023.tables[1].headers,
            vec!["Bus", "ID", "DLC", "Rate", "Notes"]
        );
        assert_eq!(
            y2023.tables[1].rows[0].cells,
            vec!["125k", "0E0", "4", "10 Hz", ""]
        );
        assert_eq!(
            y2023.tables[1].rows[9].cells[0],
            "500k"
        );
        assert_eq!(y2023.tables[1].rows[9].cells[1], "1E360003");
        assert_eq!(
            y2023.tables[10].headers,
            vec!["ID", "Reaction"]
        );
        assert_eq!(
            y2023.tables[10].rows[0].cells[0],
            "0DE"
        );
        assert_eq!(
            y2023.tables[10].rows[0].cells[1],
            "Steering / EPS. Present: lamp off. Missing: \"Have steering checked\""
        );
        assert_eq!(y2023.lookup_rows("0FC").len(), 4);
        assert_eq!(y2023.lookup_rows("0E0").len(), 2);
        assert_eq!(y2023.lookup_rows("356").len(), 9);
        assert!(y2023.lookup_rows("0x000").is_empty());

        let json = ds.ducato_json();
        assert_eq!(
            json.get("x250_tables").and_then(Json::as_u32),
            Some(6)
        );
        assert_eq!(
            json.get("ducato_2023_rows").and_then(Json::as_u32),
            Some(71)
        );
        assert_provenance_contract(&json, "ducato_json");
    }

    #[test]
    fn edc16c39_marelli_and_pdf_real_counts_and_lookup() {
        let Some(ds) = real_dataset() else {
            return;
        };
        let edc = &ds.edc16c39;
        assert_eq!(
            edc.ecu_header,
            "Bosch EDC16C39 CF4/EOBD (engine 1.9/2.4)"
        );
        assert_eq!(edc.entries.len(), 19);
        assert_eq!(edc.provenance.source, SOURCE_EDC16C39_TXT);
        assert_eq!(edc.provenance.license, LICENSE_UNSPECIFIED);
        assert_eq!(edc.entries[0].make, "ALFA");
        assert_eq!(edc.entries[0].model, "147");
        assert_eq!(edc.entries[0].engine, "1.9 JTD");
        assert_eq!(edc.entries[0].raw_line, "ALFA, 147, 1.9 JTD");
        assert_eq!(edc.entries[18].make, "LANCIA");
        assert_eq!(edc.entries[18].model, "THESIS");
        assert_eq!(edc.entries[18].engine, "2.4 JTD 20V");
        let mut makes: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in &edc.entries {
            *makes.entry(entry.make.as_str()).or_insert(0) += 1;
            assert_eq!(entry.provenance.source, SOURCE_EDC16C39_TXT);
            assert_eq!(entry.provenance.confidence, Confidence::ImportedUnverified);
            assert!(!entry.provenance.vehicle_verified());
        }
        assert_eq!(makes.get("ALFA"), Some(&9));
        assert_eq!(makes.get("FIAT"), Some(&9));
        assert_eq!(makes.get("LANCIA"), Some(&1));
        assert_eq!(ds.filter_edc16c39("FIAT").len(), 9);
        assert_eq!(ds.filter_edc16c39("1.9").len(), 14);
        assert_eq!(ds.filter_edc16c39("2.4").len(), 5);
        assert_eq!(ds.filter_edc16c39("DOBLO").len(), 1);
        let edc_json = ds.edc16c39_json();
        assert_eq!(edc_json.get("count").and_then(Json::as_u32), Some(19));
        assert_provenance_contract(&edc_json, "edc16c39_json");

        let marelli = &ds.marelli;
        assert_eq!(marelli.rows.len(), 541);
        assert_eq!(marelli.mjd_only_count(), 54);
        assert_eq!(marelli.iaw_only_count(), 418);
        assert_eq!(marelli.both_count(), 69);
        assert_eq!(marelli.mjd_token_count(), 146);
        assert_eq!(marelli.iaw_token_count(), 655);
        assert_eq!(marelli.unique_mjd_count(), 35);
        assert_eq!(marelli.unique_iaw_count(), 111);
        assert_eq!(marelli.unique_raw_line_count(), 535);
        let first = &marelli.rows[0];
        assert_eq!(first.line_no, 1);
        assert_eq!(
            first.raw,
            "TU3JP 55 7/1996 → 6/1997 230016315447 IAW1AP.40"
        );
        assert!(first.mjd_codes.is_empty());
        assert_eq!(first.iaw_codes, vec!["IAW1AP.40".to_string()]);
        let last = &marelli.rows[540];
        assert_eq!(last.line_no, 541);
        assert_eq!(
            last.raw,
            "IAW4MP2.15/1 230016424117 230016424107 230016424097 230016424087 230016424077 230016424067 230016424057 230016424047"
        );
        assert_eq!(last.iaw_codes, vec!["IAW4MP2.15/1".to_string()]);
        assert!(marelli
            .rows
            .iter()
            .all(|row| row.provenance.source == SOURCE_MARELLI_TXT
                && row.provenance.license == LICENSE_UNSPECIFIED
                && row.provenance.confidence == Confidence::ImportedUnverified
                && !row.provenance.vehicle_verified()));
        assert_eq!(ds.filter_marelli("MJD6F3B1").len(), 4);
        assert_eq!(ds.lookup_marelli_code("MJD6F3B1").len(), 4);
        assert_eq!(ds.filter_marelli("IAW5SF8.MR").len(), 4);
        assert_eq!(ds.filter_marelli("MJD9DF").len(), 0);
        assert_eq!(ds.filter_marelli("").len(), 541);
        let marelli_json = ds.marelli_json(Some("MJD6F3B1"));
        assert_eq!(
            marelli_json.get("count").and_then(Json::as_u32),
            Some(4)
        );
        assert_provenance_contract(&marelli_json, "marelli_json");

        let extracts = &ds.pdf_extracts;
        assert_eq!(extracts.len(), 30);
        assert_eq!(extracts[0].line, 485);
        assert_eq!(extracts[29].line, 11120);
        assert!(extracts[0].text.contains("all’NCM;"));
        assert_eq!(extracts[0].provenance.source, SOURCE_PDF_EXTRACTS_MD);
        assert_eq!(extracts[0].provenance.license, LICENSE_PROPRIETARY);
        assert_eq!(extracts[0].provenance.confidence, Confidence::OemManual);
        assert!(extracts
            .iter()
            .all(|extract| extract.provenance.confidence == Confidence::OemManual
                && !extract.provenance.vehicle_verified()));
        let extract_json = ds.pdf_extracts_json();
        assert_eq!(
            extract_json.get("count").and_then(Json::as_u32),
            Some(30)
        );
        assert_provenance_contract(&extract_json, "pdf_extracts_json");
    }

    #[test]
    fn suzuki_d13a_dpf_real_counts() {
        let Some(ds) = real_dataset() else {
            return;
        };
        let s = &ds.suzuki;
        assert_eq!(s.models_total_rows, 1633);
        assert_eq!(s.d13a_model_rows.len(), 25);
        assert_eq!(s.d13a_model_occurrences, 119);
        assert_eq!(s.engine_1_3_model_rows, 5);
        assert_eq!(s.identity_total_rows, 4053);
        assert_eq!(s.d13a_identity_rows.len(), 31);
        assert_eq!(s.d13a_identity_occurrences, 76);
        assert_eq!(s.engine_1_3_identity_rows, 8);
        assert_eq!(s.live_total_specs, 6332);
        assert_eq!(s.live_dpf_rows.len(), 22);
        assert_eq!(s.dtc_total_definitions, 18246);
        assert_eq!(s.dtc_dpf_rows.len(), 39);
        assert_eq!(
            s.d13a_model_rows
                .iter()
                .map(|row| row.d13a_occurrences)
                .sum::<usize>(),
            119
        );
        let ignis = s
            .d13a_model_rows
            .iter()
            .find(|row| row.model_id == 25)
            .expect("D13A Ignis model row");
        assert_eq!(ignis.base_id, 106);
        assert_eq!(ignis.manufacturer, "SUZUKI");
        assert!(ignis
            .short_names
            .iter()
            .any(|name| name == "ENGINE TYPE.D13A"));
        assert!(ignis
            .short_names
            .iter()
            .any(|name| name == "MODEL NAME.IGNIS ATM413D"));
        assert_eq!(
            ignis.provenance.source,
            SOURCE_SUZUKI_MODELS_H
        );
        assert_eq!(ignis.provenance.license, LICENSE_PROPRIETARY);
        assert_eq!(ignis.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!ignis.provenance.vehicle_verified());

        let first_identity = &s.d13a_identity_rows[0];
        assert_eq!(first_identity.base_id, 110);
        assert_eq!(first_identity.variant_id, 16771223);
        assert_eq!(
            first_identity.name,
            "SUZUKI KWP IMMOBILIZER SIEMENS.YS1/YM6/YM7/YV1/YN2 G10B/G13B/M13A/Z13DT"
        );
        assert_eq!(first_identity.model, "SPLASH");
        assert_eq!(
            first_identity.attributes,
            "DESTINATION.OTHERS; ENGINE TYPE.D13A"
        );
        assert!(s.d13a_identity_rows.iter().any(|row| {
            row.base_id == 106
                && row.variant_id == 21400000
                && row.name == "SUZUKI KWP ECM MAGNETI MARELLI D13A.YAD,33920-65M0"
                && row.model == "AKN413D"
                && row.attributes
                    == "DESTINATION.OTHERS; ENGINE TYPE.1.3L DIESEL; ISG.NOT EQUIPPED"
        }));

        let first_live = &s.live_dpf_rows[0];
        assert_eq!(first_live.spec_id, 6091);
        assert_eq!(first_live.lid, 85);
        assert_eq!(first_live.offset, 6);
        assert_eq!(first_live.width, 2);
        assert_eq!(first_live.mask, 65535);
        assert_eq!(first_live.label, "DPF gaz giriş sıc");
        assert_eq!(first_live.unit, "°C");
        let last_live = &s.live_dpf_rows[21];
        assert_eq!(last_live.spec_id, 10868);
        assert_eq!(last_live.lid, 1);
        assert_eq!(last_live.offset, 101);
        assert_eq!(last_live.width, 1);
        assert_eq!(last_live.mask, 255);
        assert_eq!(last_live.label, "DPF akış resistansı");
        assert_eq!(last_live.unit, "kPa/m³h");
        assert_eq!(last_live.provenance.source, SOURCE_SUZUKI_LIVE_H);

        let first_dtc = &s.dtc_dpf_rows[0];
        assert_eq!(first_dtc.dtc_id, 28);
        assert_eq!(first_dtc.code, "P1564");
        assert_eq!(first_dtc.tr, "DPF Neredeyse Dolu");
        assert_eq!(first_dtc.en, "Diesel Particulate Filter Almost Full");
        assert_eq!(first_dtc.provenance.source, SOURCE_SUZUKI_DTC_H);

        let json = ds.suzuki_json();
        assert_eq!(
            json.get("counts")
                .and_then(|c| c.get("d13a_model_rows"))
                .and_then(Json::as_u32),
            Some(25)
        );
        assert_eq!(
            json.get("counts")
                .and_then(|c| c.get("dtc_dpf_rows"))
                .and_then(Json::as_u32),
            Some(39)
        );
        assert_provenance_contract(&json, "suzuki_json");
    }

    #[test]
    fn summary_search_and_cli_json_contract() {
        let Some(ds) = real_dataset() else {
            return;
        };
        let summary = ds.summary_json();
        assert_provenance_contract(&summary, "summary");
        let counts = summary.get("counts").expect("counts");
        for (key, expected) in [
            ("danardi78_pids", 177),
            ("dpf_monitor_pids", 51),
            ("clubalfa_contexts", 55),
            ("opel_dpf_pids", 5),
            ("proxi_bytes", 16),
            ("ducato_x250_tables", 6),
            ("ducato_x250_rows", 40),
            ("ducato_2023_tables", 12),
            ("ducato_2023_rows", 71),
            ("edc16c39_vehicles", 19),
            ("marelli_rows", 541),
            ("pdf_extracts", 30),
            ("suzuki_models_total_rows", 1633),
            ("suzuki_d13a_model_rows", 25),
            ("suzuki_d13a_model_occurrences", 119),
            ("suzuki_identity_total_rows", 4053),
            ("suzuki_d13a_identity_rows", 31),
            ("suzuki_d13a_identity_occurrences", 76),
            ("suzuki_live_total_specs", 6332),
            ("suzuki_live_dpf_rows", 22),
            ("suzuki_dtc_total_definitions", 18246),
            ("suzuki_dtc_dpf_rows", 39),
            ("total_records", 1122),
        ] {
            assert_eq!(
                counts.get(key).and_then(Json::as_u32),
                Some(expected),
                "summary count `{key}`"
            );
        }
        let breakdown = summary
            .get("confidence_breakdown")
            .expect("confidence breakdown");
        for (key, expected) in [
            ("oem_manual", 30),
            ("multi_source_confirmed", 8),
            ("forum_reported", 63),
            ("imported_unverified", 1021),
        ] {
            assert_eq!(
                breakdown.get(key).and_then(Json::as_u32),
                Some(expected),
                "confidence `{key}`"
            );
        }
        assert_eq!(ds.confidence_breakdown().values().sum::<usize>(), 1122);

        assert!(ds.search("", 10).is_empty());
        assert!(ds.search("DPF_CLOGGING", 0).is_empty());
        let marelli_hits = ds.search("MJD6F3B1", 10);
        assert_eq!(marelli_hits.len(), 4);
        assert!(marelli_hits
            .iter()
            .all(|hit| hit.kind == "marelli_row"
                && !hit.provenance.vehicle_verified()));
        let abarth = ds.search("Abarth", 3);
        assert_eq!(abarth.len(), 3);
        assert!(abarth.iter().any(|hit| hit.kind == "proxi_byte"));
        let search_json = ds.search_json("Abarth", 3);
        assert_provenance_contract(&search_json, "search_json");
        assert_eq!(search_json.get("count").and_then(Json::as_u32), Some(3));

        for (subcommand, arg) in [
            ("summary", None),
            ("pids", None),
            ("pids", Some("DPF_CLOGGING")),
            ("proxi", None),
            ("proxi", Some("157")),
            ("proxi", Some("0x9D")),
            ("ducato", None),
            ("marelli", None),
            ("marelli", Some("MJD6F3B1")),
        ] {
            let text = ds
                .cli_json(subcommand, arg)
                .unwrap_or_else(|e| panic!("cli {subcommand} {arg:?}: {e}"));
            assert!(!text.contains("\"vehicle_verified\":true"));
            let value = json::parse(&text).expect("CLI output is valid JSON");
            assert_provenance_contract(&value, &format!("cli {subcommand}"));
        }
        let proxi_157 = json::parse(
            &ds.cli_json("proxi", Some("157")).unwrap(),
        )
        .unwrap();
        assert_eq!(proxi_157.get("count").and_then(Json::as_u32), Some(1));
        assert_eq!(
            proxi_157
                .get("bytes")
                .and_then(Json::as_array)
                .and_then(|bytes| bytes[0].get("byte_index"))
                .and_then(Json::as_u32),
            Some(157)
        );
        assert!(ds.cli_json("proxi", Some("300")).is_err());
        assert!(ds.cli_json("proxi", Some("bogus")).is_err());
        assert!(ds.cli_json("unknown", None).is_err());
    }

    #[test]
    fn simulator_smoke_grounded_tx_rx_dids() {
        let Some(ds) = real_dataset() else {
            return;
        };
        // TX 0x18DA10F1 and DID 0x18E4 come from the parsed FCA PID rows
        // (`DPF_CLOGGING` -> 0x18DA10F1 / 0x18E4); RX 0x18DAF110 is the
        // packet filter in dixtone's upstream myApplication.cpp (report-
        // documented source) and matches the 29-bit FCA request/response
        // pair used by the repo.
        let clogging = ds
            .dpf_monitor_pids
            .iter()
            .find(|pid| pid.name == "DPF_CLOGGING")
            .expect("grounded DPF_CLOGGING row");
        let tx = clogging.header_id.expect("grounded request id");
        let did = clogging.did_id.expect("grounded DID");
        assert_eq!((tx, did), (0x18DA10F1, 0x18E4));
        let root = data_root().expect("data root");
        let upstream = std::fs::read_to_string(
            root.join("stellantis/fiat_tr/giulia-stelvio-dpf-monitor/src/myApplication.cpp"),
        )
        .expect("upstream myApplication.cpp");
        assert!(upstream.contains("obd2.addPacketFilter(0x18DAF110);"));
        let rx = 0x18DAF110u32;

        let simulated = simulate_read_did(tx, rx, did)
            .expect("simulate_read_did on grounded FCA TX/RX/DID");
        assert_eq!(simulated, vec![0x01]);

        let db_json = format!(
            r#"{{"endian":"Big","ecuname":"FIAT_TR_SMOKE","obd":{{"protocol":"CAN","send_id":"{:X}","recv_id":"{:X}"}},"devices":[],"requests":[{{"name":"DpfClogging","sentbytes":"22 {:02X} {:02X}","receivebyte_dataitems":{{"Value":{{"firstbyte":3}}}}}}],"data":{{"Value":{{"bitscount":8,"bytescount":1}}}}}}"#,
            tx,
            rx,
            (did >> 8) & 0xFF,
            did & 0xFF
        );
        let db = EcuDatabase::parse_json(&db_json).expect("grounded ddt4all JSON");
        let mut transport = ImportedTransport::new(db);
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        assert_eq!(client.read_did(tx, did).unwrap(), vec![0x01]);
        let unknown_did = 0x3813u16; // grounded Oil quality degrade row
        match client.read_did(tx, unknown_did) {
            Err(Error::Nrc { service, code }) => {
                assert_eq!(service, 0x22);
                assert_eq!(code, 0x31);
            }
            other => panic!("expected NRC 0x31, got {other:?}"),
        }

        // MockTransport smoke: TX 0x7E0 comes from the Opel JSON `header`
        // ("7E0"/ATSH7E0) in the same parsed corpus and matches the built-in
        // Fiat brand engine channel; DID 0x2001 comes from the danardi row
        // with command `222001` ("Odometer (DA10F1 2001)").
        let opel_tx = parse_hex_u32(&ds.opel_dpf.header, "opel header")
            .expect("grounded Opel 7E0 header");
        assert_eq!(opel_tx, 0x7E0);
        let odometer_row = ds
            .danardi_pids
            .iter()
            .find(|pid| pid.command == "222001")
            .expect("grounded 222001 danardi row");
        let mock_did = odometer_row.did.expect("grounded 222001 DID");
        assert_eq!(mock_did, 0x2001);
        let fiat = brands::by_id("fiat").expect("built-in fiat brand");
        let mut mock = MockTransport::new(fiat);
        let mut mock_client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let raw = mock_client
            .read_did(opel_tx, mock_did)
            .expect("MockTransport grounded 0x7E0/0x2001 read");
        assert_eq!(raw, (780u32 * 4).to_be_bytes()[2..].to_vec());
    }

    #[test]
    fn malformed_inputs_return_errors() {
        assert!(parse_fiat_uds_pids_json("").is_err());
        assert!(parse_fiat_uds_pids_json("{").is_err());
        assert!(parse_fiat_uds_pids_json("{}").is_err());
        let bad_header = r#"{"note":"x","danardi78_pids":[{"name":"n","short":"s","header":"ZZ","command":"2218E4","formula":"A","unit":"","min":"0","max":"1","source":"u"}],"dpf_monitor_pids":[],"clubalfa_verified_raw_contexts":[]}"#;
        assert!(parse_fiat_uds_pids_json(bad_header).is_err());
        let bad_count = r#"{"note":"x","danardi78_csv_count":1,"danardi78_pids":[],"dpf_monitor_pids":[],"clubalfa_verified_raw_contexts":[]}"#;
        assert!(parse_fiat_uds_pids_json(bad_count).is_err());
        let bad_monitor_field = r#"{"note":"x","danardi78_pids":[],"dpf_monitor_pids":[{"group":"G","name":"N","active_default":"yes","header":"0x18DA10F1","service":"0x22","did":"0x18E4","bytes":"0x02","scale":"1","offset":"0","source":"u"}],"clubalfa_verified_raw_contexts":[]}"#;
        assert!(parse_fiat_uds_pids_json(bad_monitor_field).is_err());

        assert!(parse_proxi_json("").is_err());
        let bad_confidence = r#"{"disclaimer":"d","bytes":[{"byte_index":51,"platforms":["p"],"feature":"f","values":{},"confidence":"verified","sources":["s"]}]}"#;
        assert!(parse_proxi_json(bad_confidence).is_err());
        let bad_proxi_index = r#"{"disclaimer":"d","bytes":[{"byte_index":300,"platforms":["p"],"feature":"f","values":{},"confidence":"forum_reported","sources":["s"]}]}"#;
        assert!(parse_proxi_json(bad_proxi_index).is_err());
        let bad_proxi_value = r#"{"disclaimer":"d","bytes":[{"byte_index":51,"platforms":["p"],"feature":"f","values":{"0x00":1},"confidence":"forum_reported","sources":["s"]}]}"#;
        assert!(parse_proxi_json(bad_proxi_value).is_err());

        assert!(parse_opel_dpf_json("{}").is_err());
        let bad_opel = r#"{"source":"s","header":"7E0","pids":[{"command":"22ZZ","name":"x"}]}"#;
        assert!(parse_opel_dpf_json(bad_opel).is_err());
        let missing_opel_header = r#"{"source":"s","pids":[]}"#;
        assert!(parse_opel_dpf_json(missing_opel_header).is_err());

        assert!(
            parse_can_messages_markdown("", SOURCE_DUCATO_X250_MD, LICENSE_UNSPECIFIED)
                .is_err()
        );
        let bad_can_row = "| ID | DLC |\n| --- | --- |\n| 281 |\n";
        assert!(parse_can_messages_markdown(
            bad_can_row,
            SOURCE_DUCATO_X250_MD,
            LICENSE_UNSPECIFIED
        )
        .is_err());
        let missing_can_separator = "| ID | DLC |\n| 281 | 8 |\n";
        assert!(parse_can_messages_markdown(
            missing_can_separator,
            SOURCE_DUCATO_X250_MD,
            LICENSE_UNSPECIFIED
        )
        .is_err());
        let bad_separator = "| ID | DLC |\n| --- |\n| 281 | 8 |\n";
        assert!(parse_can_messages_markdown(
            bad_separator,
            SOURCE_DUCATO_X250_MD,
            LICENSE_UNSPECIFIED
        )
        .is_err());

        assert!(parse_edc16c39_compat("").is_err());
        assert!(parse_edc16c39_compat("Bosch EDC15 other\nFIAT, X, 1.9 JTD\n").is_err());
        assert!(
            parse_edc16c39_compat("Bosch EDC16C39 CF4/EOBD\nFIAT, DOBLO'\n").is_err()
        );
        assert!(parse_edc16c39_compat("Bosch EDC16C39\n").is_err());

        assert!(parse_marelli_catalog("").is_err());
        assert!(parse_marelli_catalog("hello world\n").is_err());
        assert!(parse_marelli_catalog("MJD6F3B1\n\nIAW1AP.40\n").is_err());

        assert!(parse_pdf_extracts("").is_err());
        assert!(parse_pdf_extracts("## Line 1\nnot a fence\n").is_err());
        assert!(parse_pdf_extracts("## Line abc\n```text\nx\n```\n").is_err());
        assert!(parse_pdf_extracts("## Line 1\n```text\nunterminated\n").is_err());

        assert!(parse_suzuki_summary("", "", "", "").is_err());
        let malformed_models =
            "static const DbModelRecord kDbModels[] = {\n{bad}\n};\n";
        assert!(parse_suzuki_summary(malformed_models, "", "", "").is_err());

        assert!(FiatTrDataset::load("/definitely/not/a/fiat/tr/dir").is_err());
    }
}
