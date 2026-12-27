//! Vehicle health report: read-only aggregation of UDS module health and
//! generic OBD-II emissions/live data into one JSON-serializable snapshot.
//!
//! Everything in this module uses read-class services only (`0x22`, `0x19`,
//! `0x3E`, OBD modes 01/02/03/07/09/0A), so it works in both simulation and
//! real-vehicle read-only mode.

use crate::adapter_doctor::{
    cable_guide as build_cable_guide, detect_security_gate_readonly, probe_outcome_from_error,
    probe_outcome_from_result, probe_outcome_from_status, CableGuide, ProbeOutcome,
    ReadOnlyGateObservations, SecurityGateReport,
};
use crate::automotive9::Auto9Db;
use crate::auto_detect::{sgw_sfd_warning as build_sgw_sfd_warning, SgwSfdWarning};
use crate::brands::BrandProfile;
use crate::ddt4all_ecu::EcuDatabase;
use crate::dtc_resolver::{self, DtcTables};
use crate::imported_ids::{self, IdOverrides, ResolvedIds};
use crate::obdex::ObdexDb;
use crate::oem::OemHealth;
use crate::dtc;
use crate::json::{self, Json};
use crate::obd::{
    FreezeFrame, Mode06Result, MonitorStatus, ObdClient, PidReading, VehicleInfo,
};
use crate::provenance;
use crate::transport::{Error, SafetyMode, Transport};
use crate::uds::{DtcRecord, UdsClient};
use crate::unified_db::{EcuTopologyRow, UnifiedDb};
use std::time::{SystemTime, UNIX_EPOCH};

/// Optional local/OEM DTC resolver sources for health enrichment.
#[derive(Clone, Copy, Default)]
pub struct DtcSources<'a> {
    pub obdex: Option<&'a ObdexDb>,
    pub auto9: Option<&'a Auto9Db>,
    pub tables: Option<&'a DtcTables>,
}

/// One decoded snapshot (0x19 0x04) / extended-data (0x19 0x06) DID entry.
/// `did` is always present; `name`/`value`/`unit`/`formula`/`source` are
/// resolved from the unified `dids_pids` catalog when available, falling back
/// to generic OBD-II PID decoding or raw hex. Every entry keeps
/// `vehicle_verified = false`.
#[derive(Clone, Debug, PartialEq)]
pub struct FreezeFrameEntry {
    pub did: u16,
    pub pid: Option<u8>,
    pub name: Option<String>,
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub text: String,
    pub raw: String,
    pub formula: Option<String>,
    pub source: Option<String>,
    pub confidence: Option<String>,
    pub license: Option<String>,
    pub brand: Option<String>,
    pub identifier: Option<String>,
    pub kind: Option<String>,
    pub description: Option<String>,
    pub formula_error: Option<String>,
    pub vehicle_verified: bool,
}

fn json_opt_text(value: &Option<String>) -> Json {
    match value {
        Some(text) => Json::String(text.clone()),
        None => Json::Null,
    }
}

impl FreezeFrameEntry {
    pub fn to_json(&self) -> Json {
        let mut fields: Vec<(String, Json)> = vec![
            ("did".into(), Json::String(format!("0x{:04X}", self.did))),
        ];
        if let Some(pid) = self.pid {
            fields.push(("pid".into(), Json::String(format!("0x{pid:02X}"))));
        }
        let value = match self.value {
            Some(value) if value.is_finite() => Json::Number(value),
            _ => Json::Null,
        };
        fields.extend([
            ("name".into(), json_opt_text(&self.name)),
            ("value".into(), value),
            ("unit".into(), json_opt_text(&self.unit)),
            ("text".into(), Json::String(self.text.clone())),
            ("raw".into(), Json::String(self.raw.clone())),
            ("formula".into(), json_opt_text(&self.formula)),
            ("source".into(), json_opt_text(&self.source)),
            ("confidence".into(), json_opt_text(&self.confidence)),
            ("license".into(), json_opt_text(&self.license)),
            ("brand".into(), json_opt_text(&self.brand)),
            ("identifier".into(), json_opt_text(&self.identifier)),
            ("kind".into(), json_opt_text(&self.kind)),
        ]);
        if let Some(description) = &self.description {
            fields.push(("description".into(), Json::String(description.clone())));
        }
        if let Some(error) = &self.formula_error {
            fields.push(("formula_error".into(), Json::String(error.clone())));
        }
        fields.push(("vehicle_verified".into(), Json::Bool(false)));
        Json::Object(fields)
    }
}

fn parse_count_length_entries(
    data: &[u8],
    count: usize,
    len_bytes: usize,
) -> Option<Vec<(u16, Vec<u8>)>> {
    if count == 0 || len_bytes == 0 || len_bytes > 2 {
        return None;
    }
    let mut pos = 1usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if pos + 2 + len_bytes > data.len() {
            return None;
        }
        let did = u16::from_be_bytes([data[pos], data[pos + 1]]);
        if did == 0 || did == 0xFFFF {
            return None;
        }
        let len = if len_bytes == 1 {
            usize::from(data[pos + 2])
        } else {
            usize::from(u16::from_be_bytes([data[pos + 2], data[pos + 3]]))
        };
        if len == 0 || pos + 2 + len_bytes + len > data.len() {
            return None;
        }
        let start = pos + 2 + len_bytes;
        entries.push((did, data[start..start + len].to_vec()));
        pos = start + len;
    }
    if pos != data.len() {
        return None;
    }
    Some(entries)
}

fn parse_no_count_chain(data: &[u8], len_bytes: usize) -> Option<Vec<(u16, Vec<u8>)>> {
    if data.is_empty() || len_bytes == 0 || len_bytes > 2 {
        return None;
    }
    let mut pos = 0usize;
    let mut entries = Vec::new();
    while pos < data.len() {
        if entries.len() >= 64 || pos + 2 + len_bytes > data.len() {
            return None;
        }
        let did = u16::from_be_bytes([data[pos], data[pos + 1]]);
        if did == 0 || did == 0xFFFF {
            return None;
        }
        let len = if len_bytes == 1 {
            usize::from(data[pos + 2])
        } else {
            usize::from(u16::from_be_bytes([data[pos + 2], data[pos + 3]]))
        };
        if len == 0 || pos + 2 + len_bytes + len > data.len() {
            return None;
        }
        let start = pos + 2 + len_bytes;
        entries.push((did, data[start..start + len].to_vec()));
        pos = start + len;
    }
    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

/// Tolerant snapshot record DID parser.
///
/// Tried in order:
/// 1. Existing OBD-style `[count, 0x01, pid, value...]` layout via
///    [`crate::obd::snapshot_entries`] (kept byte-for-byte compatible).
/// 2. Count-prefixed length-delimited entries (`[count, DID, len, data...]`,
///    one or two byte big-endian length).
/// 3. Count-prefixed fixed-width entries (`[count, DID, fixed data...]`).
/// 4. Count-less length-delimited DID chains (`DID, len, data...`).
///
/// Returns `None` when no layout matches so callers can preserve raw hex.
pub fn parse_snapshot_dids(data: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    if let Some(entries) = crate::obd::snapshot_entries(data) {
        return Some(entries);
    }
    if data.is_empty() {
        return None;
    }
    let count = usize::from(data[0]);
    if (1..=64).contains(&count) {
        for len_bytes in [1usize, 2usize] {
            if let Some(entries) = parse_count_length_entries(data, count, len_bytes) {
                return Some(entries);
            }
        }
        let remainder = data.len() - 1;
        if remainder > 0 && remainder.is_multiple_of(count) {
            let stride = remainder / count;
            if (3..=64).contains(&stride) {
                let mut entries = Vec::with_capacity(count);
                let mut pos = 1usize;
                let mut ok = true;
                for _ in 0..count {
                    let did = u16::from_be_bytes([data[pos], data[pos + 1]]);
                    if did == 0 || did == 0xFFFF {
                        ok = false;
                        break;
                    }
                    entries.push((did, data[pos + 2..pos + stride].to_vec()));
                    pos += stride;
                }
                if ok && pos == data.len() {
                    return Some(entries);
                }
            }
        }
    }
    for len_bytes in [1usize, 2usize] {
        if let Some(entries) = parse_no_count_chain(data, len_bytes) {
            return Some(entries);
        }
    }
    None
}

/// Parse OEM DID entries appended after the standard 8-byte extended-data
/// fields (`[occurrence, aging, odometer u32 BE, battery mV u16 BE]`). Returns
/// `None` when there is no tail or the tail does not match a known layout.
pub fn parse_extended_dids(data: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    if data.len() <= 8 {
        return None;
    }
    parse_snapshot_dids(&data[8..])
}

fn decode_freeze_frame_did(
    did: u16,
    bytes: &[u8],
    db: Option<&UnifiedDb>,
    brand: &str,
) -> FreezeFrameEntry {
    let raw = hex(bytes);
    let is_obd_did = did >> 8 == 0x01;
    let obd_pid = if is_obd_did {
        Some((did & 0xFF) as u8)
    } else {
        None
    };
    if let Some(db) = db {
        if let Ok(Some(row)) = db.lookup_did(brand, did) {
            let decoded = row.decode_bytes(bytes);
            let mut value = decoded.value;
            let mut text = decoded.text;
            let mut unit = decoded.unit;
            let mut name = row
                .name
                .clone()
                .or_else(|| row.description.clone())
                .filter(|text| !text.trim().is_empty());
            let formula_empty = row
                .formula
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty();
            if formula_empty {
                if let Some(pid) = obd_pid {
                    if let Ok(reading) = crate::obd::decode_pid(pid, bytes) {
                        if value.is_none() {
                            value = reading.value;
                        }
                        text = reading.text.to_string();
                        if unit.is_none() {
                            let parsed = reading.unit.trim();
                            if !parsed.is_empty() {
                                unit = Some(parsed.to_string());
                            }
                        }
                        if name.is_none() {
                            name = Some(reading.name.to_string());
                        }
                    }
                }
            }
            return FreezeFrameEntry {
                did,
                pid: obd_pid,
                name,
                value,
                unit,
                text,
                raw,
                formula: row.formula.clone(),
                source: Some(row.source.clone()),
                confidence: Some(row.confidence.clone()),
                license: Some(row.license.clone()),
                brand: Some(row.brand.clone()),
                identifier: Some(row.identifier.clone()),
                kind: Some(row.kind.clone()),
                description: row.description.clone(),
                formula_error: decoded.formula_error,
                vehicle_verified: false,
            };
        }
    }
    if let Some(pid) = obd_pid {
        if let Ok(reading) = crate::obd::decode_pid(pid, bytes) {
            let unit = reading.unit.trim();
            return FreezeFrameEntry {
                did,
                pid: Some(pid),
                name: Some(reading.name.to_string()),
                value: reading.value,
                unit: if unit.is_empty() {
                    Some(String::new())
                } else {
                    Some(unit.to_string())
                },
                text: reading.text.clone(),
                raw,
                formula: None,
                source: Some("obd_pid".into()),
                confidence: None,
                license: None,
                brand: None,
                identifier: Some(format!("{did:04X}")),
                kind: Some("obd_pid".into()),
                description: None,
                formula_error: None,
                vehicle_verified: false,
            };
        }
    }
    FreezeFrameEntry {
        did,
        pid: obd_pid,
        name: None,
        value: None,
        unit: None,
        text: raw.clone(),
        raw,
        formula: None,
        source: Some("raw".into()),
        confidence: None,
        license: None,
        brand: None,
        identifier: Some(format!("{did:04X}")),
        kind: None,
        description: None,
        formula_error: None,
        vehicle_verified: false,
    }
}

/// Parse and decode a 0x19 0x04 snapshot data record. Returns `None` when
/// the layout is unknown (caller preserves the raw snapshot bytes). Known
/// layouts decode OEM DIDs through `db`/`brand` (brand prioritized), fall
/// back to generic OBD-II PID decoding for `0x01xx` DIDs, and finally emit
/// raw-hex entries.
pub fn decode_freeze_frame_entries(
    data: &[u8],
    db: Option<&UnifiedDb>,
    brand: &str,
) -> Option<Vec<FreezeFrameEntry>> {
    let parsed = parse_snapshot_dids(data).or_else(|| {
        let db = db?;
        if data.len() >= 3 {
            let did = u16::from_be_bytes([data[0], data[1]]);
            if db.lookup_did(brand, did).ok().flatten().is_some() {
                return Some(vec![(did, data[2..].to_vec())]);
            }
        }
        None
    })?;
    Some(
        parsed
            .into_iter()
            .map(|(did, bytes)| decode_freeze_frame_did(did, &bytes, db, brand))
            .collect(),
    )
}

/// Decode OEM DID entries appended to a 0x19 0x06 extended data record. The
/// standard occurrence/aging/odometer/battery prefix is ignored here; it is
/// serialized separately so existing fields stay unchanged.
pub fn decode_extended_did_entries(
    data: &[u8],
    db: Option<&UnifiedDb>,
    brand: &str,
) -> Vec<FreezeFrameEntry> {
    if data.len() <= 8 {
        return Vec::new();
    }
    let tail = &data[8..];
    let parsed = parse_snapshot_dids(tail).or_else(|| {
        let db = db?;
        if tail.len() >= 3 {
            let did = u16::from_be_bytes([tail[0], tail[1]]);
            if db.lookup_did(brand, did).ok().flatten().is_some() {
                return Some(vec![(did, tail[2..].to_vec())]);
            }
        }
        // Tolerate OEM extended records that encode DID entries directly
        // (without the standard 8-byte prefix) only when every parsed DID is
        // known in the catalog, avoiding raw misparses.
        let entries = parse_snapshot_dids(data)?;
        if entries.is_empty()
            || !entries
                .iter()
                .all(|(did, _)| db.lookup_did(brand, *did).ok().flatten().is_some())
        {
            return None;
        }
        Some(entries)
    });
    parsed
        .map(|entries| {
            entries
                .into_iter()
                .map(|(did, bytes)| decode_freeze_frame_did(did, &bytes, db, brand))
                .collect()
        })
        .unwrap_or_default()
}

/// Standard OBD-II live PIDs captured in the health snapshot.
pub const HEALTH_LIVE_PIDS: &[u8] = &[
    0x04, // calculated engine load
    0x05, // coolant temperature
    0x06, // short-term fuel trim bank 1
    0x07, // long-term fuel trim bank 1
    0x0B, // intake MAP
    0x0C, // engine speed
    0x0D, // vehicle speed
    0x0F, // intake air temperature
    0x10, // MAF
    0x11, // throttle position
    0x1F, // run time since start
    0x21, // distance with MIL on
    0x2F, // fuel level
    0x33, // barometric pressure
    0x42, // control module voltage
    0x46, // ambient air temperature
    0x51, // fuel type
    0x5E, // engine fuel rate
];

/// Health of one module from the brand pack.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleHealth {
    pub name: &'static str,
    pub request_id: u32,
    pub response_id: u32,
    pub online: bool,
    pub vin: Option<String>,
    pub dtcs: Vec<DtcRecord>,
    pub error: Option<String>,
}

/// Generic OBD-II section of the health report.
#[derive(Clone, Debug, PartialEq)]
pub struct ObdHealth {
    pub info: VehicleInfo,
    pub monitor: MonitorStatus,
    pub stored_dtcs: Vec<String>,
    pub pending_dtcs: Vec<String>,
    pub permanent_dtcs: Vec<String>,
    pub freeze_frame: Option<FreezeFrame>,
    pub mode06_results: Vec<Mode06Result>,
    pub live_data: Vec<PidReading>,
}

/// One imported live-data reading inside a health report.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedReading {
    pub did: u16,
    pub name: String,
    pub value: Option<f64>,
    pub unit: String,
    pub text: String,
    pub raw_value: i64,
}

/// Imported ddt4all live-data section of a health report.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedHealth {
    pub ecu_name: String,
    pub ecu_index: usize,
    pub request_id: u32,
    pub response_id: Option<u32>,
    pub request_name: String,
    pub did: Option<u16>,
    pub readings: Vec<ImportedReading>,
    pub error: Option<String>,
}

/// Which imported ECU file feeds the health report's imported section.
#[derive(Clone, Copy)]
pub enum ImportedSource<'a> {
    Ddt4all(&'a EcuDatabase),
    Obdb(&'a crate::obdb::ObdbFile),
    Odx(&'a crate::odx::OdxDatabase),
}

/// Pack-ECU and CAN-id selection for imported health reads.
#[derive(Clone, Copy, Default)]
pub struct ImportedSelection<'a> {
    pub overrides: IdOverrides,
    pub ecu_name: Option<&'a str>,
    pub ecu_index: Option<usize>,
}

/// Pick the pack ECU that supplies fallback addressing for an imported
/// read. Valid explicit selections win; invalid or absent selections fall
/// back to `fallback_index`, clamped to a valid pack ECU.
fn selected_pack_ecu<'a>(
    brand: &'a BrandProfile,
    selection: ImportedSelection<'_>,
    fallback_index: usize,
) -> (usize, &'a crate::brands::EcuProfile) {
    let fallback_index = fallback_index.min(brand.ecus.len().saturating_sub(1));
    let fallback = (
        fallback_index,
        brand.ecus.get(fallback_index).unwrap_or_else(|| {
            panic!("brand pack '{}' has no ECUs", brand.id)
        }),
    );
    let explicit = selection.ecu_index.is_some() || selection.ecu_name.is_some();
    if !explicit {
        return fallback;
    }
    let index_override = selection.ecu_index.map(|index| index.to_string());
    match imported_ids::select_ecu(
        brand,
        None,
        selection.ecu_name,
        index_override.as_deref(),
    ) {
        Ok((index, ecu)) => (index, ecu),
        Err(_) => fallback,
    }
}

fn apply_response_override<T: Transport>(uds: &mut UdsClient<T>, ids: ResolvedIds) {
    if let Some(response_id) = ids.response_id {
        uds.set_response_id(ids.request_id, response_id);
    }
}

/// Complete read-only vehicle health report.
#[derive(Clone, Debug, PartialEq)]
pub struct HealthReport {
    pub brand_id: &'static str,
    pub brand_display: &'static str,
    pub mode: SafetyMode,
    pub generated_at_ms: u64,
    pub overall: &'static str,
    pub modules: Vec<ModuleHealth>,
    pub obd: Option<ObdHealth>,
    pub obd_error: Option<String>,
    /// Imported ddt4all live section when an ECU file was supplied.
    pub imported: Option<ImportedHealth>,
    /// OEM catalog summary when `--oem-dir` was supplied to `health`.
    pub oem: Option<OemHealth>,
}

/// Health of one ECU topology row read from the unified DB (`--from-db`).
#[derive(Clone, Debug, PartialEq)]
pub struct TopologyModuleHealth {
    pub name: String,
    pub request_id: u32,
    pub response_id: u32,
    pub online: bool,
    pub vin: Option<String>,
    pub dtcs: Vec<DtcRecord>,
    pub error: Option<String>,
    pub protocol: String,
    pub addressing: String,
    pub bus: String,
    pub scope: String,
    pub source: String,
}

/// Read-only health report over unified-DB ECU topology rows.
#[derive(Clone, Debug, PartialEq)]
pub struct TopologyHealthReport {
    pub brand_id: String,
    pub brand_display: String,
    pub mode: SafetyMode,
    pub generated_at_ms: u64,
    pub overall: &'static str,
    pub modules: Vec<TopologyModuleHealth>,
    pub topology_source: &'static str,
    /// Software SGW/SFD classification derived from read-only scan probes.
    pub security_gate: Option<SecurityGateReport>,
    /// Turkish physical cable/adapter guide for the queried brand.
    pub cable_guide: CableGuide,
    /// Proactive Turkish SGW/SFD warning (FCA 12+8, Renault 16+32, VAG SFD).
    pub sgw_sfd_warning: SgwSfdWarning,
}

fn topology_id_hex(addressing: &str, id: u32) -> String {
    if addressing == "11bit" {
        format!("0x{id:03X}")
    } else {
        format!("0x{id:08X}")
    }
}

/// Build a read-only health report over the supplied unified-DB ECU
/// topology rows using only read-class UDS services (`0x10 0x01`,
/// `0x10 0x03`, `0x19 0x02`, `0x3E 0x00`, `0x22 F190`). Write/control
/// services (`0x10 0x02`, `0x27`, `0x14`, `0x31`, `0x2E`) are never sent.
/// When a [`UnifiedDb`] handle is available each DTC is enriched with its
/// Turkish DB description. SGW/SFD gate observations are classified with
/// [`detect_security_gate_readonly`].
pub fn build_topology_health_report<T: Transport>(
    transport: &mut T,
    brand_id: &str,
    brand_display: &str,
    mode: SafetyMode,
    topology: &[EcuTopologyRow],
    db: Option<&UnifiedDb>,
    brand_query: &str,
) -> TopologyHealthReport {
    let mut modules = Vec::with_capacity(topology.len());
    let mut gate_observations: Vec<ReadOnlyGateObservations> = Vec::with_capacity(topology.len());
    {
        let mut uds = UdsClient::new(&mut *transport, mode);
        for row in topology {
            let mut module = TopologyModuleHealth {
                name: row.ecu_name.clone(),
                request_id: row.tx_id,
                response_id: row.rx_id,
                online: false,
                vin: None,
                dtcs: Vec::new(),
                error: None,
                protocol: row.protocol.clone(),
                addressing: row.addressing.clone(),
                bus: row.bus.clone(),
                scope: row.scope.clone(),
                source: row.source.clone(),
            };
            uds.set_response_id(row.tx_id, row.rx_id);
            // Read-only default session; failures are non-fatal and never
            // escalate to programming session 0x02.
            let default_session = probe_outcome_from_status(
                uds.diagnostic_session_control(row.tx_id, 0x01),
                &[0x50, 0x01],
            );
            let read_dtcs = match uds.read_dtc_records(row.tx_id) {
                Ok(mut records) => {
                    module.online = true;
                    for record in &mut records {
                        let code = record.code.clone();
                        if record.snapshot.is_none() {
                            if let Ok(snap) =
                                uds.read_dtc_snapshot(row.tx_id, &code, 0x01)
                            {
                                record.snapshot = Some(snap);
                            }
                        }
                        if record.extended.is_none() {
                            if let Ok(ext) =
                                uds.read_dtc_extended_data(row.tx_id, &code, 0x01)
                            {
                                record.extended = Some(ext);
                            }
                        }
                        if let Some(db) = db {
                            enrich_dtc_from_unified_db(record, db, brand_query);
                        }
                    }
                    module.dtcs = records;
                    ProbeOutcome::Positive(vec![0x59, 0x02])
                }
                Err(Error::Nrc { service, code }) => {
                    // Module answers but does not implement 0x19; probe alive.
                    match uds.tester_present(row.tx_id) {
                        Ok(()) => module.online = true,
                        Err(e) => module.error = Some(e.to_string()),
                    }
                    ProbeOutcome::Negative {
                        service,
                        nrc: code,
                    }
                }
                Err(e) => {
                    module.error = Some(e.to_string());
                    probe_outcome_from_error(&e)
                }
            };
            // Read-only 0x22 F190 probe (VIN + SGW/SFD read-DID gate signal).
            let did_result = uds.request(row.tx_id, &[0x22, 0xF1, 0x90]);
            let read_did = probe_outcome_from_result(did_result.clone());
            if module.online {
                if let Ok(bytes) = &did_result {
                    if bytes.len() >= 3
                        && bytes[0] == 0x62
                        && bytes[1] == 0xF1
                        && bytes[2] == 0x90
                    {
                        let vin = String::from_utf8_lossy(&bytes[3..])
                            .trim_matches('\0')
                            .to_string();
                        if !vin.is_empty() {
                            module.vin = Some(vin);
                        }
                    }
                }
            }
            // Harmless extended reading session probe (allowed in
            // RealReadOnly; never 0x10 0x02 programming session).
            let extended_session = probe_outcome_from_status(
                uds.diagnostic_session_control(row.tx_id, 0x03),
                &[0x50, 0x03],
            );
            gate_observations.push(ReadOnlyGateObservations {
                read_did,
                default_session,
                extended_session,
                read_dtcs,
            });
            modules.push(module);
        }
    }
    let security_gate = Some(detect_security_gate_readonly(brand_query, &gate_observations));
    let cable_guide = build_cable_guide(
        brand_query,
        "genel",
        security_gate.as_ref().map(|report| report.gate),
    );
    let sgw_sfd_warning = build_sgw_sfd_warning(Some(brand_query), security_gate.as_ref());
    let uds_dtc_count: usize = modules.iter().map(|m| m.dtcs.len()).sum();
    let offline_modules = modules.iter().filter(|m| !m.online).count();
    let overall = overall_rating(
        uds_dtc_count,
        0,
        0,
        0,
        false,
        true,
        offline_modules,
    );
    TopologyHealthReport {
        brand_id: brand_id.to_string(),
        brand_display: brand_display.to_string(),
        mode,
        generated_at_ms: now_ms(),
        overall,
        modules,
        topology_source: "unified_db",
        security_gate,
        cable_guide,
        sgw_sfd_warning,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Compute the overall rating:
/// - `faults`: any module DTC, stored OBD DTC or MIL on
/// - `attention`: pending/permanent OBD DTCs, offline module or incomplete
///   readiness
/// - `healthy`: none of the above
pub fn overall_rating(
    uds_dtc_count: usize,
    stored_dtcs: usize,
    pending_dtcs: usize,
    permanent_dtcs: usize,
    mil_on: bool,
    readiness_complete: bool,
    offline_modules: usize,
) -> &'static str {
    if uds_dtc_count > 0 || stored_dtcs > 0 || mil_on {
        "faults"
    } else if pending_dtcs > 0
        || permanent_dtcs > 0
        || offline_modules > 0
        || !readiness_complete
    {
        "attention"
    } else {
        "healthy"
    }
}

/// Build a read-only health report over `transport`.
/// Build a health report without imported sections.
pub fn build_health_report<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
) -> HealthReport {
    build_health_report_with_imported(transport, brand, mode, None)
}

/// Read the imported file's first live request against the matching
/// brand-pack ECU (by `send_id`, else ECU 0). Errors are captured in
/// the section, never propagated.
/// Append bit-field readings (best-effort) to an imported section.
fn extend_with_bit_readings<T: Transport>(
    uds: &mut UdsClient<T>,
    request_id: u32,
    bit_defs: &[crate::signals::BitSignalDef],
    into: &mut Vec<ImportedReading>,
) {
    if bit_defs.is_empty() {
        return;
    }
    let refs: Vec<&crate::signals::BitSignalDef> = bit_defs.iter().collect();
    if let Ok(readings) = crate::signals::read_live_bit_signals(uds, request_id, &refs) {
        into.extend(readings.iter().map(|r| ImportedReading {
            did: r.def.did,
            name: r.def.name.to_string(),
            value: if r.value.is_finite() {
                Some(r.value)
            } else {
                None
            },
            unit: r.def.unit.to_string(),
            text: r.text.clone(),
            raw_value: r.raw_value,
        }));
    }
}

pub fn read_imported_live<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    source: ImportedSource<'_>,
) -> ImportedHealth {
    read_imported_live_with_selection(
        transport,
        brand,
        mode,
        source,
        ImportedSelection::default(),
    )
}

pub fn read_imported_live_with_selection<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    source: ImportedSource<'_>,
    selection: ImportedSelection<'_>,
) -> ImportedHealth {
    match source {
        ImportedSource::Obdb(file) => {
            read_imported_obdb_live_with_selection(transport, brand, mode, file, selection)
        }
        ImportedSource::Odx(db) => {
            read_imported_odx_live_with_selection(transport, brand, mode, db, selection)
        }
        ImportedSource::Ddt4all(db) => {
            read_imported_ddt4all_live(transport, brand, mode, db, selection)
        }
    }
}

fn read_imported_ddt4all_live<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    db: &EcuDatabase,
    selection: ImportedSelection<'_>,
) -> ImportedHealth {
    let matching_index = db
        .meta
        .send_id
        .and_then(|id| brand.ecus.iter().position(|e| e.request_id == id))
        .unwrap_or(0);
    let (ecu_index, ecu) = selected_pack_ecu(brand, selection, matching_index);
    let ids = imported_ids::resolve_ddt4all(&db.meta, ecu.request_id, &selection.overrides);
    let base = ImportedHealth {
        ecu_name: db.meta.name.clone(),
        ecu_index,
        request_id: ids.request_id,
        response_id: ids.response_id,
        request_name: String::new(),
        did: None,
        readings: Vec::new(),
        error: None,
    };
    let Some(request) = db.first_live_request() else {
        return ImportedHealth {
            error: Some("no live-read request in ECU file".into()),
            ..base
        };
    };
    let defs = db.request_signals(request);
    let bit_defs = db.request_bit_signals(request);
    if defs.is_empty() && bit_defs.is_empty() {
        return ImportedHealth {
            request_name: request.name.clone(),
            did: request.read_did(),
            error: Some("no convertible signals in first live request".into()),
            ..base
        };
    }
    let def_refs: Vec<&crate::signals::SignalDef> = defs.iter().collect();
    let mut uds = UdsClient::new(transport, mode);
    apply_response_override(&mut uds, ids);
    let byte_readings = if defs.is_empty() {
        Ok(Vec::new())
    } else {
        crate::signals::read_live_signals(&mut uds, ids.request_id, &def_refs)
    };
    match byte_readings {
        Ok(readings) => {
            let mut all: Vec<ImportedReading> = readings
                .iter()
                .map(|r| ImportedReading {
                    did: r.def.did,
                    name: r.def.name.to_string(),
                    value: if r.value.is_finite() {
                        Some(r.value)
                    } else {
                        None
                    },
                    unit: r.def.unit.to_string(),
                    text: r.text.clone(),
                    raw_value: r.raw_value,
                })
                .collect();
            extend_with_bit_readings(&mut uds, ids.request_id, &bit_defs, &mut all);
            ImportedHealth {
                request_name: request.name.clone(),
                did: request.read_did(),
                readings: all,
                ..base
            }
        }
        Err(e) => ImportedHealth {
            request_name: request.name.clone(),
            did: request.read_did(),
            error: Some(e.to_string()),
            ..base
        },
    }
}

/// Read an OBDb file's first live command against the first pack ECU
/// whose request id matches a command `hdr`: Mode-$22 commands are
/// preferred (batched multi-DID read), otherwise any service mode whose
/// response has a positive SID echo is read through
/// [`crate::obdb::read_live_command`] (e.g. Mode-$21 Leaf battery
/// records). If no command matches a pack ECU id, the file's first live
/// command is used with its own `hdr` as the CAN request id (e.g. the
/// Leaf SOH on 0x79B).
pub fn read_imported_obdb_live<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    file: &crate::obdb::ObdbFile,
) -> ImportedHealth {
    read_imported_obdb_live_with_selection(
        transport,
        brand,
        mode,
        file,
        ImportedSelection::default(),
    )
}

pub fn read_imported_obdb_live_with_selection<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    file: &crate::obdb::ObdbFile,
    selection: ImportedSelection<'_>,
) -> ImportedHealth {
    let (selected_index, selected_ecu) = selected_pack_ecu(brand, selection, 0);
    let explicit_selection = selection.ecu_index.is_some() || selection.ecu_name.is_some();
    let mut chosen: Option<(usize, u32, &crate::obdb::ObdbCommand)> = None;
    if explicit_selection {
        if let Some(command) = file
            .first_live_command(Some(selected_ecu.request_id))
            .or_else(|| file.live_command_matching(Some(selected_ecu.request_id), &[]))
        {
            chosen = Some((selected_index, selected_ecu.request_id, command));
        }
    }
    if chosen.is_none() {
        for (index, ecu) in brand.ecus.iter().enumerate() {
            if let Some(command) = file
                .first_live_command(Some(ecu.request_id))
                .or_else(|| file.live_command_matching(Some(ecu.request_id), &[]))
            {
                chosen = Some((index, ecu.request_id, command));
                break;
            }
        }
    }
    let chosen = chosen.or_else(|| {
        file.live_command_matching(None, &[])
            .map(|command| (selected_index, selected_ecu.request_id, command))
    });
    let Some((ecu_index, fallback_request_id, command)) = chosen else {
        let ids = ResolvedIds {
            request_id: selection
                .overrides
                .request_id
                .unwrap_or(selected_ecu.request_id),
            response_id: selection.overrides.response_id,
        };
        return ImportedHealth {
            ecu_name: "OBDb".to_string(),
            ecu_index: selected_index,
            request_id: ids.request_id,
            response_id: ids.response_id,
            request_name: String::new(),
            did: None,
            readings: Vec::new(),
            error: Some("no live OBDb command for any pack ECU".into()),
        };
    };
    let ids = imported_ids::resolve_obdb(command, fallback_request_id, &selection.overrides);
    let did = command.did();
    let request_name = match did {
        Some(d) => format!("OBDb DID 0x{d:04X}"),
        None => {
            let bytes: Vec<String> = command
                .request_payload()
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            format!("OBDb {}", bytes.join(" "))
        }
    };
    let ecu_name = format!("OBDb 0x{:03X}", command.hdr.unwrap_or(ids.request_id));
    let base = ImportedHealth {
        ecu_name,
        ecu_index,
        request_id: ids.request_id,
        response_id: ids.response_id,
        request_name,
        did,
        readings: Vec::new(),
        error: None,
    };
    let mut uds = UdsClient::new(transport, mode);
    apply_response_override(&mut uds, ids);
    if command.mode != 0x22 {
        // Any other service mode: one command request (positive SID echo
        // checked and decoded by the OBDb reader). Replace the command's
        // rax with the resolved response id so an explicit override is not
        // clobbered and a foreign request override never re-pairs old rax.
        let mut effective = command.clone();
        effective.rax = ids.response_id;
        return match crate::obdb::read_live_command(&mut uds, ids.request_id, &effective) {
            Ok(readings) => ImportedHealth {
                readings: readings
                    .iter()
                    .map(|r| ImportedReading {
                        did: r.key,
                        name: r.name.clone(),
                        value: if r.value.is_finite() {
                            Some(r.value)
                        } else {
                            None
                        },
                        unit: r.unit.clone(),
                        text: r.text.clone(),
                        raw_value: r.raw_value,
                    })
                    .collect(),
                ..base
            },
            Err(e) => ImportedHealth {
                error: Some(e.to_string()),
                ..base
            },
        };
    }
    let defs = command.to_signal_defs();
    let bit_defs = command.to_bit_signal_defs();
    if defs.is_empty() && bit_defs.is_empty() {
        return ImportedHealth {
            error: Some("no convertible signals in matched command".into()),
            ..base
        };
    }
    let def_refs: Vec<&crate::signals::SignalDef> = defs.iter().collect();
    let byte_readings = if defs.is_empty() {
        Ok(Vec::new())
    } else {
        crate::signals::read_live_signals(&mut uds, ids.request_id, &def_refs)
    };
    match byte_readings {
        Ok(readings) => {
            let mut all: Vec<ImportedReading> = readings
                .iter()
                .map(|r| ImportedReading {
                    did: r.def.did,
                    name: r.def.name.to_string(),
                    value: if r.value.is_finite() {
                        Some(r.value)
                    } else {
                        None
                    },
                    unit: r.def.unit.to_string(),
                    text: r.text.clone(),
                    raw_value: r.raw_value,
                })
                .collect();
            extend_with_bit_readings(&mut uds, ids.request_id, &bit_defs, &mut all);
            ImportedHealth {
                readings: all,
                ..base
            }
        }
        Err(e) => ImportedHealth {
            error: Some(e.to_string()),
            ..base
        },
    }
}

/// Read an ODX file's first service with convertible signals against
/// the selected pack ECU (or its embedded CAN ids / explicit overrides).
pub fn read_imported_odx_live<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    db: &crate::odx::OdxDatabase,
) -> ImportedHealth {
    read_imported_odx_live_with_selection(
        transport,
        brand,
        mode,
        db,
        ImportedSelection::default(),
    )
}

pub fn read_imported_odx_live_with_selection<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    db: &crate::odx::OdxDatabase,
    selection: ImportedSelection<'_>,
) -> ImportedHealth {
    let (ecu_index, ecu) = selected_pack_ecu(brand, selection, 0);
    let ids = imported_ids::resolve_odx(db, ecu.request_id, &selection.overrides);
    let base = ImportedHealth {
        ecu_name: db.ecu_name.clone(),
        ecu_index,
        request_id: ids.request_id,
        response_id: ids.response_id,
        request_name: String::new(),
        did: None,
        readings: Vec::new(),
        error: None,
    };
    let Some(service) = db.services.iter().find(|s| {
        let (byte_defs, bit_defs) = db.service_signals(s);
        !byte_defs.is_empty() || !bit_defs.is_empty()
    }) else {
        return ImportedHealth {
            error: Some("no service with convertible signals in ODX file".into()),
            ..base
        };
    };
    let (defs, bit_defs) = db.service_signals(service);
    let did = defs
        .first()
        .map(|d| d.did)
        .or_else(|| bit_defs.first().map(|d| d.did));
    let def_refs: Vec<&crate::signals::SignalDef> = defs.iter().collect();
    let mut uds = UdsClient::new(transport, mode);
    apply_response_override(&mut uds, ids);
    let byte_readings = if defs.is_empty() {
        Ok(Vec::new())
    } else {
        crate::signals::read_live_signals(&mut uds, ids.request_id, &def_refs)
    };
    match byte_readings {
        Ok(readings) => {
            let mut all: Vec<ImportedReading> = readings
                .iter()
                .map(|r| ImportedReading {
                    did: r.def.did,
                    name: r.def.name.to_string(),
                    value: if r.value.is_finite() {
                        Some(r.value)
                    } else {
                        None
                    },
                    unit: r.def.unit.to_string(),
                    text: r.text.clone(),
                    raw_value: r.raw_value,
                })
                .collect();
            extend_with_bit_readings(&mut uds, ids.request_id, &bit_defs, &mut all);
            ImportedHealth {
                request_name: service.short_name.clone(),
                did,
                readings: all,
                ..base
            }
        }
        Err(e) => ImportedHealth {
            request_name: service.short_name.clone(),
            did,
            error: Some(e.to_string()),
            ..base
        },
    }
}

/// Build a health report, optionally with an imported ddt4all
/// live-data section.
pub fn build_health_report_with_imported<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    imported: Option<ImportedSource<'_>>,
) -> HealthReport {
    build_health_report_full(transport, brand, mode, imported, None)
}

/// Build a health report, optionally with an imported live section
/// and/or OBDex enrichment for module DTCs.
pub fn build_health_report_full<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    imported: Option<ImportedSource<'_>>,
    obdex: Option<&ObdexDb>,
) -> HealthReport {
    build_health_report_full_with_selection(
        transport,
        brand,
        mode,
        imported,
        obdex,
        ImportedSelection::default(),
    )
}

/// Like [`build_health_report_full`], with explicit ECU/CAN-id selection
/// for the imported live-data section.
pub fn build_health_report_full_with_selection<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    imported: Option<ImportedSource<'_>>,
    obdex: Option<&ObdexDb>,
    selection: ImportedSelection<'_>,
) -> HealthReport {
    build_health_report_full_with_dtc_sources(
        transport,
        brand,
        mode,
        imported,
        selection,
        DtcSources {
            obdex,
            ..DtcSources::default()
        },
    )
}

/// Like [`build_health_report_full_with_selection`], additionally resolving
/// each module DTC through the local/OEM DTC resolver when `auto9` and/or
/// `tables` are supplied. Resolved descriptions/source/tier are attached to
/// [`DtcRecord`] and exposed in the JSON/HTML report; no new bus traffic and
/// no write paths are involved.
pub fn build_health_report_full_with_dtc_sources<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
    imported: Option<ImportedSource<'_>>,
    selection: ImportedSelection<'_>,
    sources: DtcSources<'_>,
) -> HealthReport {
    let mut modules = Vec::with_capacity(brand.ecus.len());
    {
        let mut uds = UdsClient::new(&mut *transport, mode);
        for ecu in brand.ecus {
            let mut module = ModuleHealth {
                name: ecu.name,
                request_id: ecu.request_id,
                response_id: ecu.response_id,
                online: false,
                vin: None,
                dtcs: Vec::new(),
                error: None,
            };
            match uds.read_dtc_records(ecu.request_id) {
                Ok(mut records) => {
                    module.online = true;
                    // Enrich each DTC with resolver metadata (when local
                    // sources are supplied), snapshot + extended data.
                    enrich_dtcs(
                        &mut uds,
                        brand.id,
                        ecu.request_id,
                        &mut records,
                        sources,
                    );
                    module.dtcs = records;
                    // VIN can be unsupported on some modules; leave None.
                    if let Ok(vin) = uds.read_vin(ecu.request_id) {
                        if !vin.is_empty() {
                            module.vin = Some(vin);
                        }
                    }
                }
                Err(crate::transport::Error::Nrc { .. }) => {
                    // Module answers but does not implement 0x19; probe alive.
                    match uds.tester_present(ecu.request_id) {
                        Ok(()) => module.online = true,
                        Err(e) => module.error = Some(e.to_string()),
                    }
                }
                Err(e) => module.error = Some(e.to_string()),
            }
            modules.push(module);
        }
    }

    let mut obd = None;
    let mut obd_error = None;
    {
        let mut client = ObdClient::new(&mut *transport, mode);
        match client.monitor_status() {
            Ok(monitor) => {
                let info = match client.vehicle_info() {
                    Ok(info) => info,
                    Err(_) => VehicleInfo {
                        vin: client.read_vin().unwrap_or_default(),
                        calibration_ids: Vec::new(),
                        cvns: Vec::new(),
                        ecu_name: String::new(),
                    },
                };
                let stored_dtcs = client.stored_dtcs().unwrap_or_default();
                let pending_dtcs = client.pending_dtcs().unwrap_or_default();
                let permanent_dtcs = client.permanent_dtcs().unwrap_or_default();
                let freeze_frame = client.read_freeze_frame().ok().flatten();
                let mode06_results = client.all_test_results().unwrap_or_default();
                let mut live_data = Vec::new();
                for &pid in HEALTH_LIVE_PIDS {
                    if let Ok(reading) = client.read_pid(pid) {
                        live_data.push(reading);
                    }
                }
                obd = Some(ObdHealth {
                    info,
                    monitor,
                    stored_dtcs,
                    pending_dtcs,
                    permanent_dtcs,
                    freeze_frame,
                    mode06_results,
                    live_data,
                });
            }
            Err(e) => obd_error = Some(e.to_string()),
        }
    }

    let uds_dtc_count: usize = modules.iter().map(|m| m.dtcs.len()).sum();
    let offline_modules = modules.iter().filter(|m| !m.online).count();
    let (stored, pending, permanent, mil, ready) = match &obd {
        Some(o) => (
            o.stored_dtcs.len(),
            o.pending_dtcs.len(),
            o.permanent_dtcs.len(),
            o.monitor.mil_on,
            o.monitor.readiness_complete(),
        ),
        None => (0, 0, 0, false, true),
    };
    let overall = overall_rating(
        uds_dtc_count,
        stored,
        pending,
        permanent,
        mil,
        ready,
        offline_modules,
    );

    let imported = imported.map(|source| {
        read_imported_live_with_selection(transport, brand, mode, source, selection)
    });

    HealthReport {
        brand_id: brand.id,
        brand_display: brand.display,
        mode,
        generated_at_ms: now_ms(),
        overall,
        modules,
        obd,
        obd_error,
        imported,
        oem: None,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn opt_string(v: Option<&str>) -> Json {
    match v {
        Some(s) => Json::String(s.to_string()),
        None => Json::Null,
    }
}

fn dtc_entry(code: &str) -> Json {
    Json::Object(vec![
        ("code".into(), Json::String(code.to_string())),
        (
            "description".into(),
            Json::String(dtc::describe_or_generic(code).to_string()),
        ),
    ])
}

fn snapshot_json(
    record: &crate::uds::DtcSnapshotRecord,
    decoded: &[FreezeFrameEntry],
) -> Json {
    let entries = if !decoded.is_empty() {
        Json::Array(decoded.iter().map(FreezeFrameEntry::to_json).collect())
    } else {
        match decode_freeze_frame_entries(&record.data, None, "") {
            Some(entries) => Json::Array(
                entries
                    .iter()
                    .map(FreezeFrameEntry::to_json)
                    .collect(),
            ),
            None => Json::Null,
        }
    };
    Json::Object(vec![
        ("record".into(), Json::Number(record.record as f64)),
        (
            "status".into(),
            Json::String(format!("0x{:02X}", record.status)),
        ),
        ("entries".into(), entries),
        ("raw".into(), Json::String(hex(&record.data))),
    ])
}

fn extended_json(
    record: &crate::uds::DtcExtendedDataRecord,
    decoded: &[FreezeFrameEntry],
) -> Json {
    let num = |i: usize| -> Json {
        record
            .data
            .get(i)
            .map(|b| Json::Number(*b as f64))
            .unwrap_or(Json::Null)
    };
    let u32_at = |i: usize| -> Json {
        if record.data.len() >= i + 4 {
            Json::Number(
                u32::from_be_bytes([
                    record.data[i],
                    record.data[i + 1],
                    record.data[i + 2],
                    record.data[i + 3],
                ]) as f64,
            )
        } else {
            Json::Null
        }
    };
    let u16_at = |i: usize| -> Json {
        if record.data.len() >= i + 2 {
            Json::Number(u16::from_be_bytes([record.data[i], record.data[i + 1]]) as f64)
        } else {
            Json::Null
        }
    };
    let entries_json = if !decoded.is_empty() {
        Json::Array(decoded.iter().map(FreezeFrameEntry::to_json).collect())
    } else {
        let fallback = decode_extended_did_entries(&record.data, None, "");
        Json::Array(
            fallback
                .iter()
                .map(FreezeFrameEntry::to_json)
                .collect(),
        )
    };
    Json::Object(vec![
        ("record".into(), Json::Number(record.record as f64)),
        ("raw".into(), Json::String(hex(&record.data))),
        ("occurrence_counter".into(), num(0)),
        ("aging_counter".into(), num(1)),
        ("odometer_km".into(), u32_at(2)),
        ("battery_mv".into(), u16_at(6)),
        ("entries".into(), entries_json),
    ])
}

/// Public JSON representation of one UDS DTC record (used by the WP25
/// DB-backed topology scan/health commands). Every record carries a
/// non-empty Turkish `description_tr`.
pub fn dtc_record_json(record: &DtcRecord) -> Json {
    uds_dtc_json(record)
}

/// Look up one DTC in the unified DB and enrich `record` with the first
/// non-empty Turkish description (`description_tr` or `title_tr`).
/// Returns the matched Turkish text when found.
pub fn enrich_dtc_from_unified_db(
    record: &mut DtcRecord,
    db: &UnifiedDb,
    brand_query: &str,
) -> Option<String> {
    let rows = db
        .lookup_dtc(&record.code, Some(brand_query))
        .unwrap_or_default();
    let turkish = rows.iter().find_map(|row| {
        let description = row
            .description_tr
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let title = row
            .title_tr
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty());
        description.or(title).map(str::to_string)
    });
    if let Some(snap) = &record.snapshot {
        if let Some(entries) = decode_freeze_frame_entries(&snap.data, Some(db), brand_query) {
            record.snapshot_entries = entries;
        }
    }
    if let Some(ext) = &record.extended {
        let entries = decode_extended_did_entries(&ext.data, Some(db), brand_query);
        if !entries.is_empty() {
            record.extended_entries = entries;
        }
    }
    let turkish = turkish?;
    record.local_description_tr = Some(turkish.clone());
    if record.dtc_source.is_none() {
        record.dtc_source = Some("unified_db".to_string());
    }
    Some(turkish)
}

fn uds_dtc_json(record: &DtcRecord) -> Json {
    let description_tr = record
        .local_description_tr
        .clone()
        .filter(|text| !text.trim().is_empty())
        .or_else(|| dtc::describe_tr(&record.code).map(|s| s.to_string()))
        .or_else(|| record.obdex_title.clone())
        .unwrap_or_else(|| dtc::describe_or_generic_tr(&record.code).to_string());
    let mut fields = vec![
        ("code".into(), Json::String(record.code.clone())),
        (
            "description".into(),
            Json::String(dtc::describe_or_generic(&record.code).to_string()),
        ),
        ("description_tr".into(), Json::String(description_tr)),
        (
            "failure_type".into(),
            Json::String(format!("0x{:02X}", record.failure_type)),
        ),
        (
            "failure_type_name".into(),
            Json::String(dtc::failure_type_name(record.failure_type).to_string()),
        ),
        (
            "status".into(),
            Json::String(format!("0x{:02X}", record.status)),
        ),
        (
            "snapshot".into(),
            match &record.snapshot {
                Some(snap) => snapshot_json(snap, &record.snapshot_entries),
                None => Json::Null,
            },
        ),
        (
            "extended".into(),
            match &record.extended {
                Some(ext) => extended_json(ext, &record.extended_entries),
                None => Json::Null,
            },
        ),
    ];
    if let Some(description_tr) = &record.local_description_tr {
        if record.dtc_source.as_deref() == Some("unified_db") {
            fields.push((
                "db_description_tr".into(),
                Json::String(description_tr.clone()),
            ));
        }
    }
    if let Some(title) = &record.obdex_title {
        fields.push((
            "obdex_title".into(),
            Json::String(title.clone()),
        ));
        fields.push((
            "obdex_causes".into(),
            Json::Array(
                record
                    .obdex_causes
                    .iter()
                    .map(|c| Json::String(c.clone()))
                    .collect(),
            ),
        ));
    }
    if let Some(description) = &record.local_description {
        fields.push(("local_description".into(), Json::String(description.clone())));
    }
    if let Some(description_tr) = &record.local_description_tr {
        fields.push((
            "local_description_tr".into(),
            Json::String(description_tr.clone()),
        ));
    }
    if let Some(source) = &record.dtc_source {
        fields.push(("dtc_source".into(), Json::String(source.clone())));
    }
    if let Some(tier) = record.dtc_tier {
        fields.push(("dtc_tier".into(), Json::Number(tier as f64)));
    }
    Json::Object(fields)
}

fn reading_json(r: &PidReading) -> Json {
    let value = match r.value {
        Some(v) if v.is_finite() => Json::Number(v),
        _ => Json::Null,
    };
    Json::Object(vec![
        ("pid".into(), Json::String(format!("0x{:02X}", r.pid))),
        ("name".into(), Json::String(r.name.to_string())),
        ("value".into(), value),
        ("unit".into(), Json::String(r.unit.to_string())),
        ("text".into(), Json::String(r.text.clone())),
        ("raw".into(), Json::String(hex(&r.raw))),
    ])
}

fn monitor_json(status: &MonitorStatus) -> Json {
    let monitors = status
        .monitors
        .iter()
        .map(|m| {
            Json::Object(vec![
                ("name".into(), Json::String(m.name.to_string())),
                ("supported".into(), Json::Bool(m.supported)),
                ("complete".into(), Json::Bool(m.complete)),
            ])
        })
        .collect();
    Json::Object(vec![
        ("mil".into(), Json::Bool(status.mil_on)),
        ("dtc_count".into(), Json::Number(status.dtc_count as f64)),
        (
            "ignition".into(),
            Json::String(
                if status.compression_ignition {
                    "diesel"
                } else {
                    "spark"
                }
                .into(),
            ),
        ),
        (
            "readiness_complete".into(),
            Json::Bool(status.readiness_complete()),
        ),
        ("monitors".into(), Json::Array(monitors)),
    ])
}

fn freeze_frame_json(frame: &FreezeFrame) -> Json {
    Json::Object(vec![
        ("dtc".into(), Json::String(frame.dtc.clone())),
        (
            "dtc_description".into(),
            Json::String(dtc::describe_or_generic(&frame.dtc).to_string()),
        ),
        (
            "pids".into(),
            Json::Array(frame.pids.iter().map(reading_json).collect()),
        ),
    ])
}

fn vehicle_info_json(info: &VehicleInfo) -> Json {
    Json::Object(vec![
        ("vin".into(), Json::String(info.vin.clone())),
        (
            "calibration_ids".into(),
            Json::Array(
                info.calibration_ids
                    .iter()
                    .map(|c| Json::String(c.clone()))
                    .collect(),
            ),
        ),
        (
            "cvns".into(),
            Json::Array(
                info.cvns
                    .iter()
                    .map(|c| Json::String(hex(c)))
                    .collect(),
            ),
        ),
        ("ecu_name".into(), Json::String(info.ecu_name.clone())),
    ])
}

fn imported_json(imported: Option<&ImportedHealth>) -> Json {
    match imported {
        None => Json::Null,
        Some(imp) => Json::Object(vec![
            ("ecu_name".into(), Json::String(imp.ecu_name.clone())),
            (
                "ecu_index".into(),
                Json::Number(imp.ecu_index as f64),
            ),
            (
                "request_id".into(),
                Json::String(format!("0x{:03X}", imp.request_id)),
            ),
            (
                "response_id".into(),
                match imp.response_id {
                    Some(id) => Json::String(format!("0x{id:03X}")),
                    None => Json::Null,
                },
            ),
            (
                "request".into(),
                Json::String(imp.request_name.clone()),
            ),
            (
                "did".into(),
                match imp.did {
                    Some(did) => Json::String(format!("0x{did:04X}")),
                    None => Json::Null,
                },
            ),
            ("error".into(), opt_string(imp.error.as_deref())),
            ("source".into(), Json::String("imported".into())),
            ("unconfirmed".into(), Json::Bool(true)),
            (
                "note".into(),
                Json::String(provenance::Provenance::Imported.note().to_string()),
            ),
            (
                "readings".into(),
                Json::Array(
                    imp.readings
                        .iter()
                        .map(|r| {
                            Json::Object(vec![
                                (
                                    "did".into(),
                                    Json::String(format!("0x{:04X}", r.did)),
                                ),
                                ("name".into(), Json::String(r.name.clone())),
                                (
                                    "value".into(),
                                    match r.value {
                                        Some(v) => Json::Number(v),
                                        None => Json::Null,
                                    },
                                ),
                                ("unit".into(), Json::String(r.unit.clone())),
                                ("text".into(), Json::String(r.text.clone())),
                                (
                                    "raw_value".into(),
                                    Json::Number(r.raw_value as f64),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
    }
}

/// Enrich DTC records with optional local/OEM resolver metadata and
/// snapshot (0x19 0x04) + extended data (0x19 0x06), best-effort per record.
fn enrich_dtcs<T: Transport>(
    uds: &mut UdsClient<T>,
    brand_id: &str,
    request_id: u32,
    records: &mut [DtcRecord],
    sources: DtcSources<'_>,
) {
    if sources.auto9.is_some() || sources.tables.is_some() {
        let empty = DtcTables::new();
        let tables_ref = sources.tables.unwrap_or(&empty);
        for record in records.iter_mut() {
            let resolved = dtc_resolver::resolve_with_auto9(
                brand_id,
                &record.code,
                tables_ref,
                sources.obdex,
                sources.auto9,
            );
            record.local_description = Some(resolved.description);
            record.local_description_tr = Some(resolved.description_tr);
            record.dtc_source = Some(resolved.source);
            record.dtc_tier = Some(resolved.tier);
        }
    }
    if let Some(db) = sources.obdex {
        for record in records.iter_mut() {
            if let Some(entry) = db.lookup(&record.code) {
                record.obdex_title = Some(entry.title_en.clone());
                record.obdex_causes =
                    entry.causes.iter().map(|c| c.label_en.clone()).collect();
            }
        }
    }
    for record in records.iter_mut() {
        let code = record.code.clone();
        if record.snapshot.is_none() {
            if let Ok(snap) = uds.read_dtc_snapshot(request_id, &code, 0x01) {
                record.snapshot = Some(snap);
            }
        }
        if record.extended.is_none() {
            if let Ok(ext) = uds.read_dtc_extended_data(request_id, &code, 0x01) {
                record.extended = Some(ext);
            }
        }
    }
}

/// Physical ID window swept on Ford-style MS-CAN (cluster/HVAC/body
/// modules live here, e.g. instrument cluster and climate control).
pub const MS_CAN_SWEEP_RANGES: &[(u32, u32)] = &[(0x700, 0x77F)];

/// Sweep a secondary (MS-CAN) bus segment for modules not already in
/// the report, enriching their DTCs like pack modules. Used after an
/// STN bus switch so one health report covers both HS- and MS-CAN.
pub fn sweep_ms_modules<T: Transport>(
    transport: &mut T,
    mode: SafetyMode,
    existing: &[ModuleHealth],
    ranges: &[(u32, u32)],
    obdex: Option<&ObdexDb>,
) -> Vec<ModuleHealth> {
    sweep_ms_modules_with_dtc_sources(
        transport,
        mode,
        "",
        existing,
        ranges,
        DtcSources {
            obdex,
            ..DtcSources::default()
        },
    )
}

/// Like [`sweep_ms_modules`], with a brand id + optional local/OEM DTC
/// resolver sources (`--auto9` / `--dtc-table`) for the swept modules.
pub fn sweep_ms_modules_with_dtc_sources<T: Transport>(
    transport: &mut T,
    mode: SafetyMode,
    brand_id: &str,
    existing: &[ModuleHealth],
    ranges: &[(u32, u32)],
    sources: DtcSources<'_>,
) -> Vec<ModuleHealth> {
    let mut uds = UdsClient::new(transport, mode);
    let responders = crate::uds::sweep(&mut uds, ranges).unwrap_or_default();
    let mut out = Vec::new();
    for r in responders {
        if existing.iter().any(|m| m.request_id == r.request_id) {
            continue;
        }
        let mut module = ModuleHealth {
            name: "MS-CAN",
            request_id: r.request_id,
            response_id: r.response_id,
            online: true,
            vin: None,
            dtcs: Vec::new(),
            error: None,
        };
        if let Ok(mut records) = uds.read_dtc_records(r.request_id) {
            enrich_dtcs(
                &mut uds,
                brand_id,
                r.request_id,
                &mut records,
                sources,
            );
            module.dtcs = records;
        }
        if let Ok(vin) = uds.read_vin(r.request_id) {
            if !vin.is_empty() {
                module.vin = Some(vin);
            }
        }
        out.push(module);
    }
    out
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Format epoch milliseconds as `YYYY-MM-DD HH:MM:SS UTC`.
fn format_date_ms(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (hh, mm, ss) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02} UTC")
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let mut s = format!("{v:.3}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

fn dtc_html_list(codes: &[String]) -> String {
    if codes.is_empty() {
        return "<i>none</i>".to_string();
    }
    codes
        .iter()
        .map(|c| {
            format!(
                "<code>{}</code> {} <span class=en>({})</span>",
                esc_html(c),
                esc_html(dtc::describe_or_generic_tr(c)),
                esc_html(dtc::describe_or_generic(c))
            )
        })
        .collect::<Vec<_>>()
        .join("<br>")
}

/// Render a standalone, printable HTML health report (browser → PDF).
pub fn render_html_report(report: &HealthReport) -> String {
    let mut h = String::with_capacity(8192);
    h.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<title>OpenLaunch-TR Health Report</title><style>");
    h.push_str(
        "body{font-family:system-ui,sans-serif;margin:24px;color:#111} \
         table{border-collapse:collapse;margin:8px 0 18px} \
         th,td{border:1px solid #999;padding:4px 8px;text-align:left;vertical-align:top} \
         th{background:#eee} .en{color:#666;font-size:88%} \
         .badge{padding:2px 10px;border-radius:10px;color:#fff;font-weight:bold} \
         .faults{background:#b00} .attention{background:#d80} .healthy{background:#080} \
         .simnote{background:#fff3cd;border:1px solid #d80;padding:6px 10px;border-radius:6px} \
         @media print{body{margin:10mm}} \
         code{font-family:monospace}",
    );
    h.push_str("</style></head><body>");
    h.push_str(&format!(
        "<h1>Vehicle Health Report — {} ({})</h1>",
        esc_html(report.brand_display),
        esc_html(report.brand_id)
    ));
    let vin = report
        .obd
        .as_ref()
        .map(|o| o.info.vin.clone())
        .filter(|v| !v.is_empty())
        .or_else(|| {
            report
                .modules
                .iter()
                .find_map(|m| m.vin.clone())
        })
        .unwrap_or_default();
    h.push_str(&format!(
        "<p><span class=\"badge {}\">{}</span> &nbsp;Mode: {} &nbsp;·&nbsp; Generated: {}</p>",
        report.overall,
        esc_html(report.overall),
        esc_html(report.mode.as_str()),
        format_date_ms(report.generated_at_ms)
    ));
    if report.mode == SafetyMode::Simulation {
        h.push_str(
            "<p class=\"simnote\"><b>Unconfirmed:</b> simulated vehicle — values are not read from a real vehicle.</p>",
        );
    }
    h.push_str(&format!(
        "<table><tr><th>VIN</th><td><code>{}</code></td></tr></table>",
        esc_html(&vin)
    ));

    // Modules
    h.push_str("<h2>Modules</h2><table><tr><th>Module</th><th>IDs</th><th>Online</th><th>VIN</th><th>DTCs</th></tr>");
    for m in &report.modules {
        let dtcs = if m.dtcs.is_empty() {
            "<i>none</i>".to_string()
        } else {
            m.dtcs
                .iter()
                .map(|d| {
                    let tr_text = d
                        .local_description_tr
                        .clone()
                        .or_else(|| dtc::describe_tr(&d.code).map(|s| s.to_string()))
                        .or_else(|| d.obdex_title.clone())
                        .unwrap_or_else(|| dtc::describe_or_generic_tr(&d.code).to_string());
                    let en_text = d
                        .local_description
                        .clone()
                        .unwrap_or_else(|| dtc::describe_or_generic(&d.code).to_string());
                    let source_tag = d
                        .dtc_source
                        .as_deref()
                        .map(|s| format!(" <span class=en>[{}]</span>", esc_html(s)))
                        .unwrap_or_default();
                    let mut cell = format!(
                        "<code>{}</code> {} <span class=en>({})</span>{} [FTB 0x{:02X} · status 0x{:02X}]",
                        esc_html(&d.code),
                        esc_html(&tr_text),
                        esc_html(&en_text),
                        source_tag,
                        d.failure_type,
                        d.status
                    );
                    if let Some(snap) = &d.snapshot {
                        cell.push_str("<br><b>Snapshot:</b> ");
                        let decoded = if d.snapshot_entries.is_empty() {
                            decode_freeze_frame_entries(&snap.data, None, "")
                                .unwrap_or_default()
                        } else {
                            d.snapshot_entries.clone()
                        };
                        if decoded.is_empty() {
                            cell.push_str(&format!("raw {}", esc_html(&hex(&snap.data))));
                        } else {
                            let parts: Vec<String> = decoded
                                .iter()
                                .map(|entry| {
                                    let name = entry
                                        .name
                                        .clone()
                                        .unwrap_or_else(|| format!("0x{:04X}", entry.did));
                                    let unit = entry
                                        .unit
                                        .as_deref()
                                        .filter(|u| !u.trim().is_empty())
                                        .map(|u| format!(" {u}"))
                                        .unwrap_or_default();
                                    format!(
                                        "{} {}{}",
                                        esc_html(&name),
                                        esc_html(&entry.text),
                                        esc_html(&unit)
                                    )
                                })
                                .collect();
                            cell.push_str(&esc_html(&parts.join("; ")));
                        }
                    }
                    if let Some(ext) = &d.extended {
                        cell.push_str("<br><b>Extended:</b> ");
                        if ext.data.len() >= 8 {
                            let odo = u32::from_be_bytes([
                                ext.data[2],
                                ext.data[3],
                                ext.data[4],
                                ext.data[5],
                            ]);
                            let batt = u16::from_be_bytes([ext.data[6], ext.data[7]]);
                            cell.push_str(&format!(
                                "occurrence {}, aging {}, {} km, {} mV",
                                ext.data[0], ext.data[1], odo, batt
                            ));
                        } else {
                            cell.push_str(&format!("raw {}", esc_html(&hex(&ext.data))));
                        }
                        if !d.extended_entries.is_empty() {
                            let parts: Vec<String> = d
                                .extended_entries
                                .iter()
                                .map(|entry| {
                                    let name = entry
                                        .name
                                        .clone()
                                        .unwrap_or_else(|| format!("0x{:04X}", entry.did));
                                    format!(
                                        "{} {}",
                                        esc_html(&name),
                                        esc_html(&entry.text)
                                    )
                                })
                                .collect();
                            cell.push_str(&format!(
                                "; DID: {}",
                                esc_html(&parts.join("; "))
                            ));
                        }
                    }
                    if let Some(title) = &d.obdex_title {
                        let causes = d.obdex_causes.join("; ");
                        cell.push_str(&format!(
                            "<br><b>Guide:</b> {} — causes: {}",
                            esc_html(title),
                            esc_html(&causes)
                        ));
                    }
                    cell
                })
                .collect::<Vec<_>>()
                .join("<br>")
        };
        h.push_str(&format!(
            "<tr><td>{}</td><td>0x{:03X} → 0x{:03X}</td><td>{}</td><td><code>{}</code>{}</td><td>{}</td></tr>",
            esc_html(m.name),
            m.request_id,
            m.response_id,
            if m.online { "yes" } else { "no" },
            esc_html(m.vin.as_deref().unwrap_or("")),
            match &m.error {
                Some(e) => format!("<br><span class=en>{}</span>", esc_html(e)),
                None => String::new(),
            },
            dtcs
        ));
    }
    h.push_str("</table>");

    // OBD section
    if let Some(obd) = &report.obd {
        h.push_str("<h2>OBD-II</h2>");
        h.push_str(&format!(
            "<table><tr><th>VIN</th><td><code>{}</code></td></tr><tr><th>ECU name</th><td>{}</td></tr><tr><th>Calibration IDs</th><td>{}</td></tr><tr><th>CVNs</th><td>{}</td></tr></table>",
            esc_html(&obd.info.vin),
            esc_html(&obd.info.ecu_name),
            esc_html(&obd.info.calibration_ids.join(", ")),
            esc_html(
                &obd.info
                    .cvns
                    .iter()
                    .map(|c| hex(c))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        ));
        let mon = &obd.monitor;
        h.push_str(&format!(
            "<p>MIL: <b>{}</b> · DTC count: {} · Ignition: {} · Readiness complete: <b>{}</b></p>",
            if mon.mil_on { "ON" } else { "off" },
            mon.dtc_count,
            if mon.compression_ignition { "diesel" } else { "spark" },
            if mon.readiness_complete() { "yes" } else { "no" }
        ));
        h.push_str("<h3>DTCs</h3><table><tr><th>Stored</th><th>Pending</th><th>Permanent</th></tr>");
        h.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr></table>",
            dtc_html_list(&obd.stored_dtcs),
            dtc_html_list(&obd.pending_dtcs),
            dtc_html_list(&obd.permanent_dtcs)
        ));
        if let Some(ff) = &obd.freeze_frame {
            h.push_str(&format!(
                "<h3>Freeze frame</h3><p>DTC <code>{}</code> — {}</p><table><tr><th>PID</th><th>Name</th><th>Value</th></tr>",
                esc_html(&ff.dtc),
                esc_html(dtc::describe_or_generic_tr(&ff.dtc))
            ));
            for r in &ff.pids {
                h.push_str(&format!(
                    "<tr><td>0x{:02X}</td><td>{}</td><td>{}</td></tr>",
                    r.pid,
                    esc_html(r.name),
                    esc_html(&r.text)
                ));
            }
            h.push_str("</table>");
        }
        h.push_str("<h3>Mode $06 monitor tests</h3><table><tr><th>Test</th><th>Component</th><th>Min</th><th>Max</th><th>Value</th><th>Result</th></tr>");
        for r in &obd.mode06_results {
            let pass = r.value >= r.min && r.value <= r.max;
            h.push_str(&format!(
                "<tr><td>0x{:02X}</td><td>0x{:02X}</td><td>{}</td><td>{}</td><td>{}</td><td><b>{}</b></td></tr>",
                r.test_id,
                r.component_id,
                fmt_num(r.min),
                fmt_num(r.max),
                fmt_num(r.value),
                if pass { "PASS" } else { "FAIL" }
            ));
        }
        h.push_str("</table>");
        h.push_str("<h3>Live data</h3><table><tr><th>PID</th><th>Name</th><th>Value</th></tr>");
        for r in &obd.live_data {
            h.push_str(&format!(
                "<tr><td>0x{:02X}</td><td>{}</td><td>{}</td></tr>",
                r.pid,
                esc_html(r.name),
                esc_html(&r.text)
            ));
        }
        h.push_str("</table>");
    } else if let Some(e) = &report.obd_error {
        h.push_str(&format!("<h2>OBD-II</h2><p>Unavailable: {}</p>", esc_html(e)));
    }

    // Imported section
    if let Some(imp) = &report.imported {
        h.push_str(&format!(
            "<h2>Imported ({} · {}) <span class=\"badge attention\">unconfirmed</span></h2>",
            esc_html(&imp.ecu_name),
            esc_html(&imp.request_name)
        ));
        h.push_str(&format!(
            "<p class=\"simnote\">{}</p>",
            esc_html(provenance::Provenance::Imported.note())
        ));
        match &imp.error {
            Some(e) => {
                h.push_str(&format!("<p>Error: {}</p>", esc_html(e)));
            }
            None => {
                h.push_str("<table><tr><th>DID</th><th>Name</th><th>Value</th></tr>");
                for r in &imp.readings {
                    h.push_str(&format!(
                        "<tr><td>0x{:04X}</td><td>{}</td><td>{}</td></tr>",
                        r.did,
                        esc_html(&r.name),
                        esc_html(&r.text)
                    ));
                }
                h.push_str("</table>");
            }
        }
    }

    // OEM catalog section (when --oem-dir supplied a ddt4all catalog).
    if let Some(oem) = &report.oem {
        h.push_str(&format!(
            "<h2>OEM kapsamı · {} <span class=\"badge\">{} araç</span></h2>",
            esc_html(&oem.brand_pack),
            oem.vehicles_total
        ));
        h.push_str(&format!(
            "<p class=en>Kaynak: {} · eşleşen ECU dosyalı araç: {}/{} · ECU dosyası: {}</p>",
            esc_html(&oem.source),
            oem.matched_vehicles,
            oem.vehicles_total,
            oem.matched_ecu_files
        ));
        if !oem.vehicles.is_empty() {
            h.push_str("<table><tr><th>Kod</th><th>Model</th><th>Grup</th><th>CAN</th><th>DoIP</th><th>ECU dosyası</th></tr>");
            for v in &oem.vehicles {
                h.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc_html(&v.code),
                    esc_html(&v.name),
                    esc_html(&v.group),
                    v.can,
                    v.doip,
                    v.matched_ecu_files
                ));
            }
            h.push_str("</table>");
        }
    }

    h.push_str(&format!(
        "<hr><p class=en>Generated by OpenLaunch-TR · {} · {} · {} modules</p></body></html>",
        format_date_ms(report.generated_at_ms),
        esc_html(report.overall),
        report.modules.len()
    ));
    h
}

impl HealthReport {
    /// Serialize the report to the core JSON tree (also used for stringify).
    pub fn to_json(&self) -> Json {
        let uds_dtc_count: usize = self.modules.iter().map(|m| m.dtcs.len()).sum();
        let modules_online = self.modules.iter().filter(|m| m.online).count();
        let mut summary = vec![
            ("modules_total".into(), Json::Number(self.modules.len() as f64)),
            ("modules_online".into(), Json::Number(modules_online as f64)),
            ("uds_dtc_count".into(), Json::Number(uds_dtc_count as f64)),
        ];
        if let Some(obd) = &self.obd {
            summary.extend([
                (
                    "obd_stored_dtc_count".into(),
                    Json::Number(obd.stored_dtcs.len() as f64),
                ),
                (
                    "obd_pending_dtc_count".into(),
                    Json::Number(obd.pending_dtcs.len() as f64),
                ),
                (
                    "obd_permanent_dtc_count".into(),
                    Json::Number(obd.permanent_dtcs.len() as f64),
                ),
                ("mil".into(), Json::Bool(obd.monitor.mil_on)),
                (
                    "readiness_complete".into(),
                    Json::Bool(obd.monitor.readiness_complete()),
                ),
            ]);
        }

        let modules = self
            .modules
            .iter()
            .map(|m| {
                Json::Object(vec![
                    ("name".into(), Json::String(m.name.to_string())),
                    (
                        "request_id".into(),
                        Json::String(format!("0x{:03X}", m.request_id)),
                    ),
                    (
                        "response_id".into(),
                        Json::String(format!("0x{:03X}", m.response_id)),
                    ),
                    ("online".into(), Json::Bool(m.online)),
                    ("vin".into(), opt_string(m.vin.as_deref())),
                    (
                        "dtcs".into(),
                        Json::Array(m.dtcs.iter().map(uds_dtc_json).collect()),
                    ),
                    ("error".into(), opt_string(m.error.as_deref())),
                ])
            })
            .collect();

        let obd_json = match &self.obd {
            Some(o) => Json::Object(vec![
                ("info".into(), vehicle_info_json(&o.info)),
                ("monitor_status".into(), monitor_json(&o.monitor)),
                (
                    "stored_dtcs".into(),
                    Json::Array(o.stored_dtcs.iter().map(|c| dtc_entry(c)).collect()),
                ),
                (
                    "pending_dtcs".into(),
                    Json::Array(o.pending_dtcs.iter().map(|c| dtc_entry(c)).collect()),
                ),
                (
                    "permanent_dtcs".into(),
                    Json::Array(o.permanent_dtcs.iter().map(|c| dtc_entry(c)).collect()),
                ),
                (
                    "freeze_frame".into(),
                    match &o.freeze_frame {
                        Some(ff) => freeze_frame_json(ff),
                        None => Json::Null,
                    },
                ),
                (
                    "mode06".into(),
                    Json::Array(
                        o.mode06_results
                            .iter()
                            .map(|r| {
                                Json::Object(vec![
                                    (
                                        "test_id".into(),
                                        Json::String(format!("0x{:02X}", r.test_id)),
                                    ),
                                    (
                                        "component_id".into(),
                                        Json::String(format!("0x{:02X}", r.component_id)),
                                    ),
                                    ("min".into(), Json::Number(r.min)),
                                    ("max".into(), Json::Number(r.max)),
                                    ("value".into(), Json::Number(r.value)),
                                    (
                                        "pass".into(),
                                        Json::Bool(r.value >= r.min && r.value <= r.max),
                                    ),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "live_data".into(),
                    Json::Array(o.live_data.iter().map(reading_json).collect()),
                ),
            ]),
            None => Json::Null,
        };

        Json::Object(vec![
            ("command".into(), Json::String("health".into())),
            ("brand".into(), Json::String(self.brand_id.to_string())),
            (
                "brand_display".into(),
                Json::String(self.brand_display.to_string()),
            ),
            (
                "mode".into(),
                Json::String(self.mode.as_str().to_string()),
            ),
            (
                "provenance".into(),
                Json::String(provenance::for_mode(self.mode).as_str().to_string()),
            ),
            (
                "unconfirmed".into(),
                Json::Bool(provenance::for_mode(self.mode).unconfirmed()),
            ),
            (
                "generated_at_ms".into(),
                Json::Number(self.generated_at_ms as f64),
            ),
            ("overall".into(), Json::String(self.overall.to_string())),
            ("summary".into(), Json::Object(summary)),
            ("modules".into(), Json::Array(modules)),
            ("obd".into(), obd_json),
            ("obd_error".into(), opt_string(self.obd_error.as_deref())),
            ("imported".into(), imported_json(self.imported.as_ref())),
            (
                "oem".into(),
                match &self.oem {
                    Some(oem) => oem.to_json(),
                    None => Json::Null,
                },
            ),
        ])
    }

    /// Compact JSON text for the report.
    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

impl TopologyHealthReport {
    /// Serialize the DB-topology health report to the core JSON tree.
    pub fn to_json(&self) -> Json {
        let uds_dtc_count: usize = self.modules.iter().map(|m| m.dtcs.len()).sum();
        let modules_online = self.modules.iter().filter(|m| m.online).count();
        let summary = Json::Object(vec![
            ("modules_total".into(), Json::Number(self.modules.len() as f64)),
            ("modules_online".into(), Json::Number(modules_online as f64)),
            ("uds_dtc_count".into(), Json::Number(uds_dtc_count as f64)),
        ]);
        let modules: Vec<Json> = self
            .modules
            .iter()
            .map(|m| {
                let req_hex = topology_id_hex(&m.addressing, m.request_id);
                let resp_hex = topology_id_hex(&m.addressing, m.response_id);
                Json::Object(vec![
                    ("name".into(), Json::String(m.name.clone())),
                    ("request_id".into(), Json::String(req_hex.clone())),
                    ("response_id".into(), Json::String(resp_hex.clone())),
                    ("tx_id".into(), Json::Number(f64::from(m.request_id))),
                    ("rx_id".into(), Json::Number(f64::from(m.response_id))),
                    ("tx_id_hex".into(), Json::String(req_hex)),
                    ("rx_id_hex".into(), Json::String(resp_hex)),
                    ("protocol".into(), Json::String(m.protocol.clone())),
                    ("addressing".into(), Json::String(m.addressing.clone())),
                    ("bus".into(), Json::String(m.bus.clone())),
                    ("scope".into(), Json::String(m.scope.clone())),
                    ("online".into(), Json::Bool(m.online)),
                    ("vin".into(), opt_string(m.vin.as_deref())),
                    (
                        "dtcs".into(),
                        Json::Array(m.dtcs.iter().map(uds_dtc_json).collect()),
                    ),
                    ("error".into(), opt_string(m.error.as_deref())),
                    ("source".into(), Json::String(m.source.clone())),
                    ("vehicle_verified".into(), Json::Bool(false)),
                ])
            })
            .collect();
        Json::Object(vec![
            ("command".into(), Json::String("health".into())),
            ("brand".into(), Json::String(self.brand_id.clone())),
            ("brand_profile".into(), Json::String(self.brand_id.clone())),
            (
                "brand_display".into(),
                Json::String(self.brand_display.clone()),
            ),
            ("mode".into(), Json::String(self.mode.as_str().to_string())),
            (
                "provenance".into(),
                Json::String(provenance::for_mode(self.mode).as_str().to_string()),
            ),
            (
                "unconfirmed".into(),
                Json::Bool(provenance::for_mode(self.mode).unconfirmed()),
            ),
            (
                "generated_at_ms".into(),
                Json::Number(self.generated_at_ms as f64),
            ),
            ("overall".into(), Json::String(self.overall.to_string())),
            ("summary".into(), summary),
            ("modules".into(), Json::Array(modules)),
            (
                "topology_source".into(),
                Json::String(self.topology_source.to_string()),
            ),
            (
                "security_gate".into(),
                self.security_gate
                    .as_ref()
                    .map(SecurityGateReport::to_json)
                    .unwrap_or(Json::Null),
            ),
            ("cable_guide".into(), self.cable_guide.to_json()),
            ("sgw_sfd_warning".into(), self.sgw_sfd_warning.to_json()),
            ("vehicle_verified".into(), Json::Bool(false)),
            ("obd".into(), Json::Null),
            ("obd_error".into(), Json::Null),
            ("imported".into(), Json::Null),
            ("oem".into(), Json::Null),
        ])
    }

    /// Compact JSON text for the report.
    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

/// Minimal standalone HTML rendering for a DB-topology health report.
pub fn render_topology_html_report(report: &TopologyHealthReport) -> String {
    let mut h = String::with_capacity(4096);
    h.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<title>OpenLaunch-TR Health Report (DB topology)</title><style>");
    h.push_str(
        "body{font-family:system-ui,sans-serif;margin:24px;color:#111} \
         table{border-collapse:collapse;margin:8px 0 18px} \
         th,td{border:1px solid #999;padding:4px 8px;text-align:left;vertical-align:top} \
         th{background:#eee} code{font-family:monospace} \
         .sgw-warning{border:2px solid #b26a00;background:#fff3e0;color:#4e2a00;padding:10px 12px;border-radius:6px;margin:10px 0} \
         .sgw-warning h2{margin:0 0 6px 0;font-size:16px} \
         .sgw-warning ul{margin:4px 0 8px 20px;padding:0}",
    );
    h.push_str("</style></head><body>");
    h.push_str(&format!(
        "<h1>Vehicle Health Report — {} ({})</h1>",
        esc_html(&report.brand_display),
        esc_html(&report.brand_id)
    ));
    h.push_str(&format!(
        "<p>Overall: <b>{}</b> &nbsp; Mode: {} &nbsp; Topology: {} &nbsp; Generated: {}</p>",
        esc_html(report.overall),
        esc_html(report.mode.as_str()),
        esc_html(report.topology_source),
        format_date_ms(report.generated_at_ms)
    ));
    h.push_str("<p>Unconfirmed (vehicle_verified: false) — imported DB topology and simulated/read-only scan.</p>");
    h.push_str("<section class=\"sgw-warning\" id=\"topoGateWarning\">");
    h.push_str("<h2>SGW/SFD Güvenlik Kapısı Uyarısı / Security Gate Warning</h2>");
    if let Some(gate) = &report.security_gate {
        h.push_str(&format!(
            "<p><b>Canlı teşhis:</b> {} (<code>{}</code>) — vehicle_verified: false</p>",
            esc_html(gate.gate.label_tr()),
            esc_html(gate.gate.as_str())
        ));
        h.push_str(&format!(
            "<p><b>Tavsiye:</b> {}</p>",
            esc_html(&gate.advice_tr)
        ));
        if !gate.evidence.is_empty() {
            h.push_str("<ul>");
            for line in &gate.evidence {
                h.push_str(&format!("<li>{}</li>", esc_html(line)));
            }
            h.push_str("</ul>");
        }
    }
    let warning = &report.sgw_sfd_warning;
    h.push_str(&format!(
        "<p><b>Proaktif SGW/SFD uyarısı:</b> {}</p>",
        esc_html(&warning.warning_tr)
    ));
    if !warning.wires.is_empty() {
        h.push_str("<p><b>Kablo / adaptör:</b></p><ul>");
        for wire in &warning.wires {
            h.push_str(&format!("<li>{}</li>", esc_html(wire)));
        }
        h.push_str("</ul>");
    }
    h.push_str(&format!(
        "<p><b>Sonraki adım / next step:</b> {}</p>",
        esc_html(&warning.next_step_tr)
    ));
    if let Some(live_gate) = warning.live_gate {
        h.push_str(&format!(
            "<p><b>Canlı kapı / live gate:</b> {} (<code>{}</code>)</p>",
            esc_html(live_gate.label_tr()),
            esc_html(live_gate.as_str())
        ));
    }
    h.push_str(&format!(
        "<p><b>Kablo rehberi / cable guide:</b> {}</p>",
        esc_html(&report.cable_guide.summary_tr)
    ));
    if !report.cable_guide.cables.is_empty() {
        h.push_str("<ul>");
        for cable in &report.cable_guide.cables {
            h.push_str(&format!("<li>{}</li>", esc_html(cable)));
        }
        h.push_str("</ul>");
    }
    h.push_str("<p>Salt-okunur / read-only — vehicle_verified: false — 0x27/0x14/0x31/0x2E/0x10 0x02 gönderilmedi.</p>");
    h.push_str("</section>");
    h.push_str("<table><tr><th>Module</th><th>IDs</th><th>Online</th><th>VIN</th><th>DTCs</th></tr>");
    for m in &report.modules {
        let dtcs = if m.dtcs.is_empty() {
            "<i>none</i>".to_string()
        } else {
            m.dtcs
                .iter()
                .map(|d| {
                    let tr_text = d
                        .local_description_tr
                        .clone()
                        .or_else(|| dtc::describe_tr(&d.code).map(|s| s.to_string()))
                        .unwrap_or_else(|| dtc::describe_or_generic_tr(&d.code).to_string());
                    let mut cell = format!(
                        "<code>{}</code> {} [0x{:02X}/0x{:02X}]",
                        esc_html(&d.code),
                        esc_html(&tr_text),
                        d.failure_type,
                        d.status
                    );
                    if !d.snapshot_entries.is_empty() {
                        let parts: Vec<String> = d
                            .snapshot_entries
                            .iter()
                            .map(|entry| {
                                let name = entry
                                    .name
                                    .clone()
                                    .unwrap_or_else(|| format!("0x{:04X}", entry.did));
                                let unit = entry
                                    .unit
                                    .as_deref()
                                    .filter(|u| !u.trim().is_empty())
                                    .map(|u| format!(" {u}"))
                                    .unwrap_or_default();
                                format!(
                                    "{} {}{}",
                                    esc_html(&name),
                                    esc_html(&entry.text),
                                    esc_html(&unit)
                                )
                            })
                            .collect();
                        cell.push_str(&format!(
                            "<br><b>Snapshot:</b> {}",
                            esc_html(&parts.join("; "))
                        ));
                    }
                    if !d.extended_entries.is_empty() {
                        let parts: Vec<String> = d
                            .extended_entries
                            .iter()
                            .map(|entry| {
                                let name = entry
                                    .name
                                    .clone()
                                    .unwrap_or_else(|| format!("0x{:04X}", entry.did));
                                format!("{} {}", esc_html(&name), esc_html(&entry.text))
                            })
                            .collect();
                        cell.push_str(&format!(
                            "<br><b>Extended DID:</b> {}",
                            esc_html(&parts.join("; "))
                        ));
                    }
                    cell
                })
                .collect::<Vec<_>>()
                .join("<br>")
        };
        h.push_str(&format!(
            "<tr><td>{}</td><td>{} → {}</td><td>{}</td><td><code>{}</code></td><td>{}</td></tr>",
            esc_html(&m.name),
            esc_html(&topology_id_hex(&m.addressing, m.request_id)),
            esc_html(&topology_id_hex(&m.addressing, m.response_id)),
            if m.online { "yes" } else { "no" },
            esc_html(m.vin.as_deref().unwrap_or("")),
            dtcs
        ));
    }
    h.push_str("</table></body></html>");
    h
}

/// Current live value read for one DID (via read-only UDS 0x22 or supplied
/// directly in pure tests). `error` captures NRC/timeout/formula failures
/// without aborting the other DIDs.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveDidReading {
    pub did: u16,
    pub raw: Option<String>,
    pub value: Option<f64>,
    pub text: Option<String>,
    pub unit: Option<String>,
    pub formula: Option<String>,
    pub source: Option<String>,
    pub error: Option<String>,
}

impl LiveDidReading {
    /// Decode raw live-read bytes using a DID formula/unit.
    pub fn decoded(did: u16, raw: &[u8], formula: Option<&str>, unit: Option<&str>) -> Self {
        let decoded = crate::unified_db::decode_did_value(raw, formula, unit);
        let source = formula
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|_| "uds_0x22".to_string());
        LiveDidReading {
            did,
            raw: Some(hex(raw)),
            value: decoded.value,
            text: Some(decoded.text),
            unit: decoded.unit,
            formula: formula
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string),
            source,
            error: decoded.formula_error,
        }
    }

    /// Build a live reading from already-decoded/supplied values.
    pub fn from_value(
        did: u16,
        value: Option<f64>,
        text: Option<String>,
        unit: Option<String>,
    ) -> Self {
        LiveDidReading {
            did,
            raw: None,
            value,
            text,
            unit,
            formula: None,
            source: Some("supplied".into()),
            error: None,
        }
    }

    /// Build a per-DID error entry (NRC/timeout/unsupported).
    pub fn error(did: u16, message: impl Into<String>) -> Self {
        LiveDidReading {
            did,
            raw: None,
            value: None,
            text: None,
            unit: None,
            formula: None,
            source: Some("uds_0x22".into()),
            error: Some(message.into()),
        }
    }
}

/// One side-by-side "fault snapshot vs. current live value" DID row.
#[derive(Clone, Debug, PartialEq)]
pub struct FaultVsLiveRow {
    pub did: u16,
    pub name: Option<String>,
    pub fault_raw: String,
    pub fault_value: Option<f64>,
    pub fault_text: String,
    pub fault_unit: Option<String>,
    pub fault_formula: Option<String>,
    pub fault_source: Option<String>,
    pub live_raw: Option<String>,
    pub live_value: Option<f64>,
    pub live_text: Option<String>,
    pub live_unit: Option<String>,
    pub live_formula: Option<String>,
    pub live_source: Option<String>,
    pub delta: Option<f64>,
    pub delta_unit: Option<String>,
    pub error: Option<String>,
}

impl FaultVsLiveRow {
    pub fn to_json(&self) -> Json {
        let opt_num = |value: Option<f64>| match value {
            Some(v) if v.is_finite() => Json::Number(v),
            _ => Json::Null,
        };
        Json::Object(vec![
            ("did".into(), Json::String(format!("0x{:04X}", self.did))),
            ("name".into(), json_opt_text(&self.name)),
            ("fault_raw".into(), Json::String(self.fault_raw.clone())),
            ("fault_value".into(), opt_num(self.fault_value)),
            ("fault_text".into(), Json::String(self.fault_text.clone())),
            ("fault_unit".into(), json_opt_text(&self.fault_unit)),
            ("fault_formula".into(), json_opt_text(&self.fault_formula)),
            ("fault_source".into(), json_opt_text(&self.fault_source)),
            ("live_raw".into(), json_opt_text(&self.live_raw)),
            ("live_value".into(), opt_num(self.live_value)),
            ("live_text".into(), json_opt_text(&self.live_text)),
            ("live_unit".into(), json_opt_text(&self.live_unit)),
            ("live_formula".into(), json_opt_text(&self.live_formula)),
            ("live_source".into(), json_opt_text(&self.live_source)),
            ("delta".into(), opt_num(self.delta)),
            ("delta_unit".into(), json_opt_text(&self.delta_unit)),
            ("error".into(), json_opt_text(&self.error)),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// Side-by-side "Arıza Anı vs. Şu Anki Canlı Veri" report. Serializes with
/// explicit read-only / unverified provenance flags.
#[derive(Clone, Debug, PartialEq)]
pub struct FaultVsLiveReport {
    pub brand: Option<String>,
    pub ecu: Option<String>,
    pub dtc_code: Option<String>,
    pub rows: Vec<FaultVsLiveRow>,
}

impl FaultVsLiveReport {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("brand".into(), json_opt_text(&self.brand)),
            ("ecu".into(), json_opt_text(&self.ecu)),
            ("dtc_code".into(), json_opt_text(&self.dtc_code)),
            ("vehicle_verified".into(), Json::Bool(false)),
            ("read_only".into(), Json::Bool(true)),
            (
                "rows".into(),
                Json::Array(self.rows.iter().map(FaultVsLiveRow::to_json).collect()),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

/// Pure delta computation over decoded fault snapshot entries and supplied
/// live readings. Missing live values produce null live/delta fields and an
/// error row instead of failing the whole report.
pub fn build_fault_vs_live_report(
    fault_entries: &[FreezeFrameEntry],
    live: &[LiveDidReading],
) -> FaultVsLiveReport {
    let mut rows = Vec::with_capacity(fault_entries.len());
    for fault in fault_entries {
        let live_reading = live.iter().find(|reading| reading.did == fault.did);
        let live_raw = live_reading.and_then(|reading| reading.raw.clone());
        let live_value = live_reading.and_then(|reading| reading.value);
        let live_text = live_reading.and_then(|reading| reading.text.clone());
        let live_unit = live_reading
            .and_then(|reading| reading.unit.clone())
            .filter(|unit| !unit.trim().is_empty());
        let fault_unit = fault
            .unit
            .clone()
            .filter(|unit| !unit.trim().is_empty());
        let delta = match (fault.value, live_value) {
            (Some(fault_value), Some(live_value))
                if fault_value.is_finite() && live_value.is_finite() =>
            {
                Some(live_value - fault_value)
            }
            _ => None,
        };
        let delta_unit = if delta.is_some() {
            fault_unit.clone().or_else(|| live_unit.clone())
        } else {
            None
        };
        let error = match live_reading {
            Some(reading) => reading.error.clone(),
            None => Some("no live value read for this DID".to_string()),
        };
        rows.push(FaultVsLiveRow {
            did: fault.did,
            name: fault.name.clone(),
            fault_raw: fault.raw.clone(),
            fault_value: fault.value,
            fault_text: fault.text.clone(),
            fault_unit: fault_unit.clone(),
            fault_formula: fault.formula.clone(),
            fault_source: fault.source.clone(),
            live_raw,
            live_value,
            live_text,
            live_unit,
            live_formula: live_reading.and_then(|reading| reading.formula.clone()),
            live_source: live_reading.and_then(|reading| reading.source.clone()),
            delta,
            delta_unit,
            error,
        });
    }
    FaultVsLiveReport {
        brand: None,
        ecu: None,
        dtc_code: None,
        rows,
    }
}

/// Read current live values for the same DIDs as decoded fault snapshot
/// entries using UDS ReadDataByIdentifier (`0x22`, read-class and gated by
/// `uds.mode()`). Per-DID NRC/timeouts/unsupported errors are captured as
/// null/error rows; no write or session 0x10 0x02 request is ever issued.
pub fn read_fault_vs_live<T: Transport>(
    uds: &mut UdsClient<T>,
    request_id: u32,
    db: Option<&UnifiedDb>,
    brand: &str,
    fault_entries: &[FreezeFrameEntry],
    dtc_code: Option<&str>,
    ecu: Option<&str>,
) -> FaultVsLiveReport {
    let mut live = Vec::with_capacity(fault_entries.len());
    for entry in fault_entries {
        let did = entry.did;
        let live_row = db.and_then(|db| db.lookup_did(brand, did).ok().flatten());
        let formula = live_row
            .as_ref()
            .and_then(|row| row.formula.clone())
            .or_else(|| entry.formula.clone());
        let unit = live_row
            .as_ref()
            .and_then(|row| row.unit.clone())
            .or_else(|| entry.unit.clone());
        let source = live_row
            .as_ref()
            .map(|row| row.source.clone())
            .or_else(|| entry.source.clone());
        let reading = match uds.read_did(request_id, did) {
            Ok(data) => {
                let decoded =
                    crate::unified_db::decode_did_value(&data, formula.as_deref(), unit.as_deref());
                LiveDidReading {
                    did,
                    raw: Some(hex(&data)),
                    value: decoded.value,
                    text: Some(decoded.text),
                    unit: decoded.unit,
                    formula,
                    source,
                    error: decoded.formula_error,
                }
            }
            Err(err) => LiveDidReading::error(did, err.to_string()),
        };
        live.push(reading);
    }
    let mut report = build_fault_vs_live_report(fault_entries, &live);
    report.brand = Some(brand.trim().to_lowercase());
    report.ecu = ecu.map(str::to_string);
    report.dtc_code = dtc_code.map(str::to_string);
    report
}

/// Convenience wrapper that creates a mode-gated [`UdsClient`] over a
/// transport and runs [`read_fault_vs_live`].
#[allow(clippy::too_many_arguments)]
pub fn read_fault_vs_live_with_transport<T: Transport>(
    transport: &mut T,
    mode: SafetyMode,
    request_id: u32,
    db: Option<&UnifiedDb>,
    brand: &str,
    fault_entries: &[FreezeFrameEntry],
    dtc_code: Option<&str>,
    ecu: Option<&str>,
) -> FaultVsLiveReport {
    let mut uds = UdsClient::new(transport, mode);
    read_fault_vs_live(
        &mut uds,
        request_id,
        db,
        brand,
        fault_entries,
        dtc_code,
        ecu,
    )
}

/// Change category for one DTC in a pre-scan / post-scan comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportDiffCategory {
    /// Present in the before snapshot, absent in the after snapshot.
    Resolved,
    /// Present in both the before and after snapshots.
    Persistent,
    /// Absent in the before snapshot, present in the after snapshot.
    New,
}

impl ReportDiffCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            ReportDiffCategory::Resolved => "resolved",
            ReportDiffCategory::Persistent => "persistent",
            ReportDiffCategory::New => "new",
        }
    }

    pub fn label_tr(self) -> &'static str {
        match self {
            ReportDiffCategory::Resolved => "Çözüldü",
            ReportDiffCategory::Persistent => "Kaldı (Devam ediyor)",
            ReportDiffCategory::New => "Yeni",
        }
    }
}

/// One DTC row in a pre/post scan comparison report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportDiffDtc {
    pub code: String,
    pub module: String,
    pub description_tr: String,
    pub description_en: String,
    pub status: Option<String>,
    pub failure_type: Option<String>,
    pub failure_type_name: Option<String>,
    pub category: ReportDiffCategory,
}

/// Summary counts for a pre/post scan comparison.
///
/// DTCs are compared by normalized `(code, module)` pairs (code trimmed and
/// uppercased, module name trimmed and lowercased). Duplicate entries for the
/// same pair inside one snapshot are collapsed to the first occurrence, so the
/// totals below count unique DTC/module pairs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportDiffSummary {
    pub before_total: usize,
    pub after_total: usize,
    pub resolved: usize,
    pub remaining: usize,
    pub persistent: usize,
    pub new: usize,
    pub before_modules: usize,
    pub after_modules: usize,
}

/// Structured result of comparing two read-only health/scan JSON snapshots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportDiff {
    pub vin: String,
    pub before_vin: String,
    pub after_vin: String,
    pub brand: String,
    pub brand_raw: String,
    pub before_generated_at_ms: Option<u64>,
    pub after_generated_at_ms: Option<u64>,
    pub report_generated_at_ms: u64,
    pub before_overall: Option<String>,
    pub after_overall: Option<String>,
    pub summary: ReportDiffSummary,
    /// DTCs present in before, absent in after (ordered by before snapshot).
    pub resolved: Vec<ReportDiffDtc>,
    /// DTCs present in after, with persistent/new categories (after order).
    pub remaining: Vec<ReportDiffDtc>,
}

impl ReportDiff {
    /// Unique resolved DTC codes in encounter order.
    pub fn resolved_codes(&self) -> Vec<String> {
        unique_diff_codes(self.resolved.iter())
    }

    /// Unique remaining DTC codes in encounter order.
    pub fn remaining_codes(&self) -> Vec<String> {
        unique_diff_codes(self.remaining.iter())
    }

    /// Unique persistent DTC codes in encounter order.
    pub fn persistent_codes(&self) -> Vec<String> {
        unique_diff_codes(
            self.remaining
                .iter()
                .filter(|d| d.category == ReportDiffCategory::Persistent),
        )
    }

    /// Unique new DTC codes in encounter order.
    pub fn new_codes(&self) -> Vec<String> {
        unique_diff_codes(
            self.remaining
                .iter()
                .filter(|d| d.category == ReportDiffCategory::New),
        )
    }
}

fn unique_diff_codes<'a>(entries: impl Iterator<Item = &'a ReportDiffDtc>) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for entry in entries {
        if !codes.contains(&entry.code) {
            codes.push(entry.code.clone());
        }
    }
    codes
}

#[derive(Clone, Debug)]
struct SnapshotDtc {
    code: String,
    module: String,
    module_key: String,
    description_tr: String,
    description_en: String,
    status: Option<String>,
    failure_type: Option<String>,
    failure_type_name: Option<String>,
}

impl SnapshotDtc {
    fn into_public(self, category: ReportDiffCategory) -> ReportDiffDtc {
        ReportDiffDtc {
            code: self.code,
            module: self.module,
            description_tr: self.description_tr,
            description_en: self.description_en,
            status: self.status,
            failure_type: self.failure_type,
            failure_type_name: self.failure_type_name,
            category,
        }
    }
}

#[derive(Clone, Debug)]
struct DiffSnapshot {
    vin: String,
    brand_raw: String,
    brand_display: Option<String>,
    generated_at_ms: Option<u64>,
    overall: Option<String>,
    module_count: usize,
    dtcs: Vec<SnapshotDtc>,
}

fn json_nonempty_str(obj: &Json, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = obj.get(key).and_then(Json::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn json_scalar_string(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Json::Number(n) if n.is_finite() && *n >= 0.0 && *n <= 255.0 && n.fract() == 0.0 => {
            Some(format!("0x{:02X}", *n as u8))
        }
        Json::Number(n) if n.is_finite() => Some(format!("{n}")),
        _ => None,
    }
}

fn parse_generated_at_ms(root: &Json) -> Option<u64> {
    match root.get("generated_at_ms")? {
        Json::Number(n) if n.is_finite() && *n >= 0.0 && *n <= u64::MAX as f64 => Some(*n as u64),
        Json::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn snapshot_modules_root(root: &Json) -> &[Json] {
    let modules = root.get("modules").and_then(Json::as_array);
    let ecus = root.get("ecus").and_then(Json::as_array);
    if let Some(modules) = modules {
        let has_dtcs = modules.iter().any(|m| {
            m.get("dtcs")
                .and_then(Json::as_array)
                .is_some_and(|dtcs| !dtcs.is_empty())
        });
        if !modules.is_empty() && (has_dtcs || ecus.is_none()) {
            return modules;
        }
    }
    if let Some(ecus) = ecus {
        if !ecus.is_empty() {
            return ecus;
        }
    }
    modules.unwrap_or(&[])
}

fn normalize_dtc_code(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn parse_snapshot_dtc(item: &Json, module: &str, module_key: &str) -> Option<SnapshotDtc> {
    if let Json::String(raw_code) = item {
        let code = normalize_dtc_code(raw_code);
        if code.is_empty() {
            return None;
        }
        let description_tr = dtc::describe_tr(&code)
            .map(str::to_string)
            .unwrap_or_else(|| dtc::describe_or_generic_tr(&code).to_string());
        return Some(SnapshotDtc {
            code: code.clone(),
            module: module.to_string(),
            module_key: module_key.to_string(),
            description_tr,
            description_en: dtc::describe_or_generic(&code).to_string(),
            status: None,
            failure_type: None,
            failure_type_name: None,
        });
    }
    item.as_object()?;
    let code = normalize_dtc_code(&json_nonempty_str(item, &["code", "dtc", "code_hex"])?);
    if code.is_empty() {
        return None;
    }
    let description_tr = json_nonempty_str(
        item,
        &[
            "description_tr",
            "db_description_tr",
            "local_description_tr",
            "title_tr",
        ],
    )
    .unwrap_or_else(|| {
        dtc::describe_tr(&code)
            .map(str::to_string)
            .unwrap_or_else(|| dtc::describe_or_generic_tr(&code).to_string())
    });
    let description_en = json_nonempty_str(
        item,
        &[
            "description_en",
            "description",
            "local_description",
            "title_en",
        ],
    )
    .unwrap_or_else(|| dtc::describe_or_generic(&code).to_string());
    Some(SnapshotDtc {
        code,
        module: module.to_string(),
        module_key: module_key.to_string(),
        description_tr,
        description_en,
        status: item.get("status").and_then(json_scalar_string),
        failure_type: item.get("failure_type").and_then(json_scalar_string),
        failure_type_name: json_nonempty_str(item, &["failure_type_name"]),
    })
}

fn parse_diff_snapshot(json_text: &str, which: &str) -> Result<DiffSnapshot, String> {
    let root = json::parse(json_text).map_err(|e| format!("invalid {which} JSON: {e}"))?;
    if root.as_object().is_none() {
        return Err(format!(
            "invalid {which} JSON: expected a top-level object"
        ));
    }
    let modules = snapshot_modules_root(&root);
    let brand_raw = json_nonempty_str(&root, &["brand", "brand_profile"]).unwrap_or_default();
    let brand_display = json_nonempty_str(&root, &["brand_display"]);
    let generated_at_ms = parse_generated_at_ms(&root);
    let overall = json_nonempty_str(&root, &["overall"]).or_else(|| {
        root.get("summary")
            .and_then(|summary| json_nonempty_str(summary, &["overall"]))
    });

    let mut vin = json_nonempty_str(&root, &["vin"]).unwrap_or_default();
    if vin.is_empty() {
        if let Some(info) = root.get("obd").and_then(|obd| obd.get("info")) {
            vin = json_nonempty_str(info, &["vin"]).unwrap_or_default();
        }
    }
    if vin.is_empty() {
        for module in modules {
            if let Some(module_vin) = json_nonempty_str(module, &["vin"]) {
                if !module_vin.is_empty() {
                    vin = module_vin;
                    break;
                }
            }
        }
    }

    let mut dtcs = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    for module in modules {
        let name = json_nonempty_str(module, &["name", "ecu_name"])
            .unwrap_or_else(|| "Bilinmeyen Modül".to_string());
        let module_key = name.trim().to_ascii_lowercase();
        let Some(items) = module.get("dtcs").and_then(Json::as_array) else {
            continue;
        };
        for item in items {
            let Some(parsed) = parse_snapshot_dtc(item, &name, &module_key) else {
                continue;
            };
            if seen.insert((parsed.code.clone(), parsed.module_key.clone())) {
                dtcs.push(parsed);
            }
        }
    }

    Ok(DiffSnapshot {
        vin,
        brand_raw,
        brand_display,
        generated_at_ms,
        overall,
        module_count: modules.len(),
        dtcs,
    })
}

/// Parse two `health` / `scan --from-db` JSON snapshots (both `modules[].dtcs[]`
/// and `ecus[].dtcs[]` shapes are accepted) and compute the pre/post DTC diff.
///
/// Comparison contract: DTCs are matched by `(code, module name)` where the
/// code is trimmed/uppercased and the module name is trimmed/case-folded with
/// ASCII lowercasing. Duplicate pairs within a snapshot keep the first entry.
pub fn build_report_diff(before_json: &str, after_json: &str) -> Result<ReportDiff, String> {
    let before = parse_diff_snapshot(before_json, "before")?;
    let after = parse_diff_snapshot(after_json, "after")?;
    Ok(build_diff_from_snapshots(before, after, now_ms()))
}

fn build_diff_from_snapshots(
    before: DiffSnapshot,
    after: DiffSnapshot,
    report_generated_at_ms: u64,
) -> ReportDiff {
    let before_keys: std::collections::HashSet<(&str, &str)> = before
        .dtcs
        .iter()
        .map(|d| (d.code.as_str(), d.module_key.as_str()))
        .collect();
    let after_keys: std::collections::HashSet<(&str, &str)> = after
        .dtcs
        .iter()
        .map(|d| (d.code.as_str(), d.module_key.as_str()))
        .collect();

    let resolved: Vec<ReportDiffDtc> = before
        .dtcs
        .iter()
        .filter(|d| !after_keys.contains(&(d.code.as_str(), d.module_key.as_str())))
        .map(|d| d.clone().into_public(ReportDiffCategory::Resolved))
        .collect();
    let remaining: Vec<ReportDiffDtc> = after
        .dtcs
        .iter()
        .map(|d| {
            let category = if before_keys.contains(&(d.code.as_str(), d.module_key.as_str())) {
                ReportDiffCategory::Persistent
            } else {
                ReportDiffCategory::New
            };
            d.clone().into_public(category)
        })
        .collect();
    let persistent = remaining
        .iter()
        .filter(|d| d.category == ReportDiffCategory::Persistent)
        .count();
    let new = remaining.len() - persistent;

    let before_vin = before.vin.clone();
    let after_vin = after.vin.clone();
    let vin = if after_vin.is_empty() {
        before_vin.clone()
    } else {
        after_vin.clone()
    };
    let brand_raw = if !after.brand_raw.is_empty() {
        after.brand_raw.clone()
    } else {
        before.brand_raw.clone()
    };
    let brand = after
        .brand_display
        .clone()
        .or_else(|| before.brand_display.clone())
        .unwrap_or_else(|| {
            if !brand_raw.is_empty() {
                brand_raw.clone()
            } else {
                "Bilinmiyor".to_string()
            }
        });

    ReportDiff {
        vin,
        before_vin,
        after_vin,
        brand,
        brand_raw,
        before_generated_at_ms: before.generated_at_ms,
        after_generated_at_ms: after.generated_at_ms,
        report_generated_at_ms,
        before_overall: before.overall.clone(),
        after_overall: after.overall.clone(),
        summary: ReportDiffSummary {
            before_total: before.dtcs.len(),
            after_total: after.dtcs.len(),
            resolved: resolved.len(),
            remaining: remaining.len(),
            persistent,
            new,
            before_modules: before.module_count,
            after_modules: after.module_count,
        },
        resolved,
        remaining,
    }
}

fn diff_overall_tr(raw: &str) -> &str {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "healthy" => "Sağlıklı",
        "attention" => "Dikkat Gerekli",
        "faults" => "Arıza Var",
        _ => raw,
    }
}

fn diff_overall_class(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "healthy" => "rating-healthy",
        "attention" => "rating-attention",
        "faults" => "rating-faults",
        _ => "rating-unknown",
    }
}

fn render_diff_overall(raw: Option<&str>) -> String {
    match raw.map(str::trim).filter(|text| !text.is_empty()) {
        Some(text) => format!(
            "<span class=\"badge {}\">{}</span> <span class=\"muted raw-rating\">({})</span>",
            diff_overall_class(text),
            esc_html(diff_overall_tr(text)),
            esc_html(text)
        ),
        None => "<span class=\"badge rating-unknown\">Belirtilmemiş</span>".to_string(),
    }
}

fn render_diff_dtc_row(dtc_entry: &ReportDiffDtc) -> String {
    let (cat_class, row_class) = match dtc_entry.category {
        ReportDiffCategory::Resolved => ("cat-resolved", "row-resolved"),
        ReportDiffCategory::Persistent => ("cat-persistent", "row-persistent"),
        ReportDiffCategory::New => ("cat-new", "row-new"),
    };
    let mut details = String::new();
    if let Some(status) = &dtc_entry.status {
        details.push_str(&format!(
            "<div class=\"detail\">UDS durum: <code>{}</code></div>",
            esc_html(status)
        ));
    }
    match (&dtc_entry.failure_type, &dtc_entry.failure_type_name) {
        (Some(ft), Some(name)) => details.push_str(&format!(
            "<div class=\"detail\">Arıza tipi: <code>{}</code> — {}</div>",
            esc_html(ft),
            esc_html(name)
        )),
        (Some(ft), None) => details.push_str(&format!(
            "<div class=\"detail\">Arıza tipi: <code>{}</code></div>",
            esc_html(ft)
        )),
        (None, Some(name)) => details.push_str(&format!(
            "<div class=\"detail\">Arıza tipi: {}</div>",
            esc_html(name)
        )),
        (None, None) => {}
    }
    format!(
        "<tr class=\"{row_class}\"><td><code>{code}</code></td><td>{module}</td><td>{tr}</td><td>{en}</td><td><span class=\"badge {cat_class}\">{label}</span>{details}</td></tr>",
        code = esc_html(&dtc_entry.code),
        module = esc_html(&dtc_entry.module),
        tr = esc_html(&dtc_entry.description_tr),
        en = esc_html(&dtc_entry.description_en),
        label = esc_html(dtc_entry.category.label_tr()),
        details = details
    )
}

fn render_diff_dtc_table(entries: &[ReportDiffDtc]) -> String {
    let mut h = String::from(
        "<table class=\"dtc-table\"><thead><tr><th>Kod</th><th>Modül / ECU</th><th>Türkçe Açıklama</th><th>İngilizce Açıklama</th><th>Durum / Kategori</th></tr></thead><tbody>",
    );
    for entry in entries {
        h.push_str(&render_diff_dtc_row(entry));
    }
    h.push_str("</tbody></table>");
    h
}

/// Render a standalone, printable Turkish customer HTML report for a
/// pre-scan / post-scan comparison. All input-derived strings are escaped and
/// the report always shows `vehicle_verified: false` / "Doğrulanmamış".
pub fn render_diff_html_report(diff: &ReportDiff) -> String {
    let mut h = String::with_capacity(12000);
    h.push_str("<!DOCTYPE html>\n<html lang=\"tr\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    h.push_str("<title>Ön Tarama / Son Tarama Karşılaştırma Raporu</title><style>");
    h.push_str(
        "*{box-sizing:border-box}\
         body{font-family:system-ui,-apple-system,\"Segoe UI\",Roboto,Arial,sans-serif;margin:24px;color:#1f2933;background:#f8fafc;line-height:1.45}\
         header{border-bottom:3px solid #0f766e;padding-bottom:8px;margin-bottom:16px}\
         h1{font-size:24px;margin:0 0 4px}\
         h2{font-size:18px;margin:0 0 10px;color:#0f172a}\
         .subtitle{color:#475569;margin:0}\
         .card{background:#fff;border:1px solid #d7dde5;border-radius:8px;padding:14px 16px;margin:0 0 16px}\
         table{border-collapse:collapse;width:100%;margin:6px 0}\
         th,td{border:1px solid #cbd5e1;padding:6px 8px;text-align:left;vertical-align:top}\
         th{background:#eef2f7;font-weight:600}\
         table.meta th{width:220px}\
         .muted{color:#64748b;font-size:90%}\
         code{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:92%}\
         .badge{display:inline-block;padding:2px 9px;border-radius:999px;font-weight:700;font-size:88%;color:#fff;white-space:nowrap}\
         .unverified{background:#b45309}\
         .rating-healthy,.cat-resolved{background:#15803d}\
         .rating-attention,.cat-persistent{background:#c2410c}\
         .rating-faults,.cat-new{background:#b91c1c}\
         .rating-unknown{background:#64748b}\
         .cards{display:flex;flex-wrap:wrap;gap:12px;margin:0 0 16px}\
         .stat{flex:1 1 170px;background:#fff;border:1px solid #d7dde5;border-radius:8px;padding:12px 14px}\
         .stat-label{color:#475569;font-size:88%;font-weight:600}\
         .stat-value{font-size:26px;font-weight:800;margin-top:2px;color:#0f172a}\
         .stat-resolved .stat-value{color:#15803d}\
         .stat-remaining .stat-value{color:#c2410c}\
         .stat-sub{color:#64748b;font-size:82%;margin-top:2px}\
         .verification{background:#fff7ed;border:1px solid #fdba74;border-radius:8px;padding:8px 10px;margin:0 0 14px}\
         .note{color:#7c2d12;font-size:88%;margin-left:8px}\
         .change-summary .summary{padding:8px 10px;border-radius:6px;margin:8px 0}\
         .summary.positive{background:#dcfce7;border-left:4px solid #15803d}\
         .summary.attention{background:#ffedd5;border-left:4px solid #c2410c}\
         .summary.neutral{background:#e2e8f0;border-left:4px solid #64748b}\
         .count{color:#64748b;font-weight:500;font-size:90%}\
         .empty{color:#64748b;font-style:italic}\
         .detail{font-size:82%;color:#475569;margin-top:3px}\
         .row-resolved td:first-child{border-left:4px solid #15803d}\
         .row-persistent td:first-child{border-left:4px solid #c2410c}\
         .row-new td:first-child{border-left:4px solid #b91c1c}\
         .warn{color:#b91c1c;font-weight:600}\
         footer{color:#64748b;font-size:85%;margin-top:18px}\
         @media print{body{margin:10mm;background:#fff;font-size:11pt}\
           .card,.stat{break-inside:avoid}tr{break-inside:avoid}\
           thead{display:table-header-group}h2{break-after:avoid}\
           .badge{-webkit-print-color-adjust:exact;print-color-adjust:exact}\
           .row-resolved td:first-child,.row-persistent td:first-child,.row-new td:first-child{-webkit-print-color-adjust:exact;print-color-adjust:exact}}",
    );
    h.push_str("</style></head><body>");
    h.push_str("<header><h1>Ön Tarama / Son Tarama Karşılaştırma Raporu</h1>");
    h.push_str("<p class=\"subtitle\">Ön Tarama vs. Son Tarama · Türkçe Müşteri Raporu</p></header>");
    h.push_str(
        "<p class=\"verification\"><span class=\"badge unverified\">Doğrulanmamış · vehicle_verified: false</span><span class=\"note\">Bu rapordaki veriler araç üzerinde doğrulanmış olarak işaretlenmez; bilgilendirme amaçlıdır.</span></p>",
    );

    let before_date = diff
        .before_generated_at_ms
        .map(format_date_ms)
        .unwrap_or_else(|| "Belirtilmemiş".to_string());
    let after_date = diff
        .after_generated_at_ms
        .map(format_date_ms)
        .unwrap_or_else(|| "Belirtilmemiş".to_string());
    let report_date = format_date_ms(diff.report_generated_at_ms);
    let vin_display = if diff.vin.is_empty() {
        "Belirtilmemiş".to_string()
    } else {
        diff.vin.clone()
    };
    let brand_display = if !diff.brand_raw.is_empty() && diff.brand_raw != diff.brand {
        format!(
            "{} <span class=\"muted\">({})</span>",
            esc_html(&diff.brand),
            esc_html(&diff.brand_raw)
        )
    } else {
        esc_html(&diff.brand)
    };

    h.push_str("<section class=\"card\"><h2>Araç ve Tarama Bilgileri</h2><table class=\"meta\">");
    h.push_str(&format!(
        "<tr><th>VIN</th><td><code>{}</code></td></tr>",
        esc_html(&vin_display)
    ));
    h.push_str(&format!("<tr><th>Marka</th><td>{}</td></tr>", brand_display));
    if !diff.before_vin.is_empty()
        && !diff.after_vin.is_empty()
        && diff.before_vin != diff.after_vin
    {
        h.push_str(&format!(
            "<tr><th>VIN Uyarısı</th><td class=\"warn\">Ön tarama VIN: <code>{}</code> · Son tarama VIN: <code>{}</code> (VIN'ler farklı)</td></tr>",
            esc_html(&diff.before_vin),
            esc_html(&diff.after_vin)
        ));
    }
    h.push_str(&format!(
        "<tr><th>Ön Tarama Tarihi</th><td>{}</td></tr>",
        esc_html(&before_date)
    ));
    h.push_str(&format!(
        "<tr><th>Son Tarama Tarihi</th><td>{}</td></tr>",
        esc_html(&after_date)
    ));
    h.push_str(&format!(
        "<tr><th>Rapor Tarihi</th><td>{}</td></tr>",
        esc_html(&report_date)
    ));
    h.push_str(
        "<tr><th>Doğrulama</th><td><span class=\"badge unverified\">Doğrulanmamış · vehicle_verified: false</span></td></tr>",
    );
    h.push_str("</table></section>");

    h.push_str("<section class=\"card\"><h2>Genel Değerlendirme</h2><table class=\"overall\">");
    h.push_str(&format!(
        "<tr><th>Ön Tarama</th><td>{}</td></tr>",
        render_diff_overall(diff.before_overall.as_deref())
    ));
    h.push_str(&format!(
        "<tr><th>Son Tarama</th><td>{}</td></tr>",
        render_diff_overall(diff.after_overall.as_deref())
    ));
    h.push_str(&format!(
        "<tr><th>Modül / ECU Sayısı</th><td>Ön: {} · Son: {}</td></tr>",
        diff.summary.before_modules, diff.summary.after_modules
    ));
    h.push_str("</table>");

    let summary = &diff.summary;
    h.push_str("<div class=\"change-summary\">");
    if summary.resolved > 0 {
        h.push_str(&format!(
            "<p class=\"summary positive\"><b>Olumlu gelişme:</b> Ön taramada kayıtlı DTC'lerden {} tanesi son taramada görünmüyor (çözülen DTC'ler).</p>",
            summary.resolved
        ));
    }
    if summary.remaining > 0 {
        h.push_str(&format!(
            "<p class=\"summary attention\"><b>Dikkat:</b> Son taramada {} DTC kayıtlı ({} devam eden, {} yeni). Kalan DTC'ler için servis kontrolü önerilir.</p>",
            summary.remaining, summary.persistent, summary.new
        ));
    }
    if summary.resolved == 0 && summary.remaining == 0 {
        h.push_str(
            "<p class=\"summary neutral\">Her iki taramada da DTC kaydı bulunmuyor.</p>",
        );
    } else if summary.resolved > 0 && summary.remaining == 0 {
        h.push_str(
            "<p class=\"summary positive\"><b>Özet:</b> Ön taramadaki tüm DTC'ler son taramada çözülmüş görünüyor.</p>",
        );
    }
    h.push_str("</div></section>");

    h.push_str("<section class=\"cards\">");
    h.push_str(&format!(
        "<div class=\"stat\"><div class=\"stat-label\">Ön Tarama Toplam DTC</div><div class=\"stat-value\">{}</div></div>",
        summary.before_total
    ));
    h.push_str(&format!(
        "<div class=\"stat\"><div class=\"stat-label\">Son Tarama Toplam DTC</div><div class=\"stat-value\">{}</div></div>",
        summary.after_total
    ));
    h.push_str(&format!(
        "<div class=\"stat stat-resolved\"><div class=\"stat-label\">Çözülen DTC'ler</div><div class=\"stat-value\">{}</div></div>",
        summary.resolved
    ));
    h.push_str(&format!(
        "<div class=\"stat stat-remaining\"><div class=\"stat-label\">Kalan DTC'ler</div><div class=\"stat-value\">{}</div><div class=\"stat-sub\">Devam eden: {} · Yeni: {}</div></div>",
        summary.remaining, summary.persistent, summary.new
    ));
    h.push_str("</section>");

    h.push_str(&format!(
        "<section class=\"card\"><h2>Çözülen DTC'ler <span class=\"count\">({})</span></h2>",
        diff.resolved.len()
    ));
    if diff.resolved.is_empty() {
        h.push_str("<p class=\"empty\">Çözülen DTC bulunmuyor.</p>");
    } else {
        h.push_str(&render_diff_dtc_table(&diff.resolved));
    }
    h.push_str("</section>");

    h.push_str(&format!(
        "<section class=\"card\"><h2>Kalan DTC'ler <span class=\"count\">({})</span></h2>",
        diff.remaining.len()
    ));
    if diff.remaining.is_empty() {
        h.push_str("<p class=\"empty\">Kalan DTC bulunmuyor.</p>");
    } else {
        h.push_str(&render_diff_dtc_table(&diff.remaining));
    }
    h.push_str("</section>");

    h.push_str(&format!(
        "<footer><hr><p>Bu rapor OpenLaunch-TR tarafından oluşturuldu · Rapor Tarihi: {} · <b>Doğrulanmamış (vehicle_verified: false)</b></p><p>Bu rapordaki bilgiler tanı amaçlıdır; kesin teşhis için yetkili servise başvurun.</p></footer>",
        esc_html(&report_date)
    ));
    h.push_str("</body></html>");
    h
}

/// Parse and render a pre/post comparison report directly from two JSON texts.
pub fn render_diff_report_html(before_json: &str, after_json: &str) -> Result<String, String> {
    let diff = build_report_diff(before_json, after_json)?;
    Ok(render_diff_html_report(&diff))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter_doctor::SecurityGate;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::{Error, SafetyMode};

    /// Tiny scripted transport answering single-frame requests matching
    /// `(request id, request payload)` rules on a chosen response CAN id.
    struct ScriptedTransport {
        rules: Vec<(u32, u32, Vec<u8>, Vec<u8>)>,
        sent: Vec<crate::transport::Frame>,
        queue: std::collections::VecDeque<crate::transport::Frame>,
    }

    impl ScriptedTransport {
        fn new() -> Self {
            ScriptedTransport {
                rules: Vec::new(),
                sent: Vec::new(),
                queue: std::collections::VecDeque::new(),
            }
        }

        fn rule(
            mut self,
            request_id: u32,
            response_id: u32,
            request_payload: &[u8],
            response_payload: &[u8],
        ) -> Self {
            self.rules.push((
                request_id,
                response_id,
                request_payload.to_vec(),
                response_payload.to_vec(),
            ));
            self
        }
    }

    impl Transport for ScriptedTransport {
        fn send(&mut self, frame: &crate::transport::Frame) -> std::result::Result<(), Error> {
            self.sent.push(frame.clone());
            if frame.data.first().is_some_and(|b| b >> 4 == 0) {
                if let Some(first) = frame.data.first().copied() {
                    let len = (first & 0x0F) as usize;
                    if let Some(payload) = frame.data.get(1..1 + len) {
                        for (req_id, resp_id, req, resp) in &self.rules {
                            if frame.id == *req_id && payload == req.as_slice() {
                                let mut data = vec![resp.len() as u8];
                                data.extend_from_slice(resp);
                                self.queue
                                    .push_back(crate::transport::Frame::standard(*resp_id, data));
                            }
                        }
                    }
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> std::result::Result<Option<crate::transport::Frame>, Error> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn overall_rating_rules() {
        assert_eq!(
            overall_rating(0, 0, 0, 0, false, true, 0),
            "healthy"
        );
        assert_eq!(
            overall_rating(0, 0, 1, 0, false, true, 0),
            "attention"
        );
        assert_eq!(
            overall_rating(0, 0, 0, 0, false, false, 0),
            "attention"
        );
        assert_eq!(
            overall_rating(0, 0, 0, 0, false, true, 1),
            "attention"
        );
        assert_eq!(overall_rating(1, 0, 0, 0, false, true, 0), "faults");
        assert_eq!(overall_rating(0, 1, 0, 0, false, true, 0), "faults");
        assert_eq!(overall_rating(0, 0, 0, 1, false, true, 0), "attention");
        assert_eq!(overall_rating(0, 0, 0, 0, true, true, 0), "faults");
    }

    #[test]
    fn health_report_from_simulator_is_complete_and_valid_json() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        assert_eq!(report.overall, "faults");
        assert_eq!(report.modules.len(), brand.ecus.len());
        assert!(report.modules.iter().all(|m| m.online));
        assert!(report.modules.iter().all(|m| m.vin.as_deref() == Some(brand.vin)));
        assert!(report.modules.iter().all(|m| m.dtcs.len() == brand.dtcs.len()));
        assert!(report.modules[0].dtcs[0].failure_type == 0x2F);

        let obd = report.obd.as_ref().expect("OBD section");
        assert_eq!(obd.info.vin, brand.vin);
        assert!(obd.monitor.mil_on);
        assert_eq!(obd.stored_dtcs.len(), brand.dtcs.len());
        assert_eq!(obd.pending_dtcs.len(), brand.dtcs.len());
        assert_eq!(obd.permanent_dtcs.len(), brand.dtcs.len());
        assert_eq!(obd.freeze_frame.as_ref().unwrap().dtc, brand.dtcs[0].0);
        assert!(obd.live_data.iter().any(|p| p.pid == 0x0C));
        assert!(obd.live_data.iter().any(|p| p.pid == 0x42));
        assert!(obd.live_data.len() >= 12);
        assert!(report.obd_error.is_none());

        let text = report.to_json_string();
        let parsed = json::parse(&text).expect("report JSON parses");
        assert_eq!(
            parsed.get("command").and_then(Json::as_str),
            Some("health")
        );
        assert_eq!(parsed.get("overall").and_then(Json::as_str), Some("faults"));
        let summary = parsed.get("summary").unwrap();
        assert_eq!(
            summary.get("modules_online").and_then(Json::as_f64),
            Some(brand.ecus.len() as f64)
        );
        assert_eq!(summary.get("mil"), Some(&Json::Bool(true)));
        let modules = parsed.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(modules.len(), brand.ecus.len());
        assert!(modules[0].get("dtcs").and_then(Json::as_array).unwrap()[0]
            .get("description")
            .and_then(Json::as_str)
            .unwrap()
            .contains("misfire"));
        let live = parsed
            .get("obd")
            .and_then(|o| o.get("live_data"))
            .and_then(Json::as_array)
            .unwrap();
        assert!(live.iter().all(|r| r.get("raw").and_then(Json::as_str).is_some()));
    }

    #[test]
    fn health_report_works_in_real_readonly_mode() {
        let brand = by_id("ford").unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::RealReadOnly);
        assert!(report.obd.is_some());
        assert_eq!(report.modules.len(), brand.ecus.len());
        assert_eq!(report.mode, SafetyMode::RealReadOnly);
        assert!(report.to_json_string().contains("\"mode\":\"real\""));
    }

    #[test]
    fn health_report_after_dtc_clear_shows_attention_not_faults() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        {
            let mut uds = UdsClient::new(&mut mock, SafetyMode::Simulation);
            let reqs: Vec<u32> = brand.ecus.iter().map(|e| e.request_id).collect();
            for req in reqs {
                uds.clear_dtcs(req).unwrap();
            }
            let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);
            obd.clear_dtcs().unwrap();
        }
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        let obd = report.obd.as_ref().unwrap();
        assert!(obd.stored_dtcs.is_empty());
        assert!(obd.pending_dtcs.is_empty());
        assert!(!obd.monitor.mil_on);
        // Permanent DTCs and incomplete readiness remain -> attention.
        assert!(!obd.permanent_dtcs.is_empty());
        assert_eq!(report.overall, "attention");
    }

    #[test]
    fn health_report_with_imported_signals() {
        let brand = by_id("renault").unwrap();
        let db = crate::ddt4all_ecu::EcuDatabase::parse_json(
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],"requests":[{"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}}}"#,
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report =
            build_health_report_with_imported(&mut mock, brand, SafetyMode::Simulation, Some(ImportedSource::Ddt4all(&db)));
        let imp = report.imported.as_ref().expect("imported section");
        assert_eq!(imp.ecu_name, "EMS_TEST");
        assert_eq!(imp.ecu_index, 0); // send_id 0x7E0 matches Engine in the pack
        assert_eq!(imp.request_name, "ReadEngineSpeed");
        assert_eq!(imp.did, Some(0x2001));
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].name, "EngineSpeed");
        assert!(imp.readings[0].value.unwrap() > 0.0);
        assert!(imp.readings[0].text.ends_with("rpm"));
        assert!(report.to_json_string().contains("\"imported\":{"));

        // Plain report carries an explicit null imported section.
        let plain = build_health_report(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
        );
        assert!(plain.imported.is_none());
        assert!(plain.to_json_string().contains("\"imported\":null"));

        // Database without a live request surfaces an error, not a panic.
        let empty = crate::ddt4all_ecu::EcuDatabase::default();
        let report = build_health_report_with_imported(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Ddt4all(&empty)),
        );
        let imp = report.imported.as_ref().unwrap();
        assert!(imp.error.is_some());
        assert!(imp.readings.is_empty());
    }

    #[test]
    fn health_report_oem_section_serializes_and_renders() {
        let brand = by_id("renault").unwrap();
        let mut report = build_health_report(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
        );
        assert!(report.oem.is_none());
        assert!(report.to_json_string().contains("\"oem\":null"));
        report.oem = Some(crate::oem::OemHealth {
            source: "data/ddt4all".into(),
            brand_pack: "renault".into(),
            vehicles_total: 149,
            matched_vehicles: 92,
            matched_ecu_files: 300,
            cache_hit: true,
            vehicles: vec![crate::oem::OemHealthVehicle {
                code: "X52".into(),
                name: "Dacia Logan".into(),
                group: "dacia".into(),
                can: 143,
                doip: 0,
                matched_ecu_files: 36,
            }],
        });
        let json = report.to_json_string();
        assert!(json.contains("\"oem\":{"), "{json}");
        assert!(json.contains("\"vehicles_total\":149"), "{json}");
        assert!(json.contains("\"code\":\"X52\""), "{json}");
        let html = render_html_report(&report);
        assert!(html.contains("OEM kapsamı"), "{html}");
        assert!(html.contains("Dacia Logan"), "{html}");
        assert!(report.imported.is_none());
    }

    #[test]
    fn health_report_with_obdb_imported_signals() {
        let brand = by_id("renault").unwrap();
        let file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"7E0","rax":"7E8","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_with_imported(
            &mut mock,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Obdb(&file)),
        );
        let imp = report.imported.as_ref().expect("imported section");
        assert_eq!(imp.ecu_index, 0); // hdr 7E0 matches Engine
        assert_eq!(imp.did, Some(0x2001));
        assert!(imp.request_name.contains("2001"), "{}", imp.request_name);
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].name, "Engine speed");
        assert!(imp.readings[0].value.unwrap() > 0.0);
        assert!(report.to_json_string().contains("\"imported\":{"));

        // No command hdr matches any pack ECU -> captured error section.
        let other = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"123","cmd":{"22":"2001"},"signals":[{"id":"X","fmt":{"len":16}}]}]}"#,
        )
        .unwrap();
        let report = build_health_report_with_imported(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Obdb(&other)),
        );
        let imp = report.imported.as_ref().unwrap();
        assert!(imp.error.is_some());
        assert!(imp.readings.is_empty());
    }

    #[test]
    fn health_obdb_reads_mode21_leaf_soh() {
        let brand = by_id("renault").unwrap();
        // Mode-$21 command on the pack ECU id: simulator answers 21 61
        // with its synthetic battery-health record (7995 -> 79.95 %).
        let file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"7E0","rax":"7E8","cmd":{"21":"61"},"signals":[{"id":"LEAF_HVBAT_SOH","name":"High voltage battery health","fmt":{"len":16,"div":100,"unit":"percent","max":100}}]}]}"#,
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_with_imported(
            &mut mock,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Obdb(&file)),
        );
        let imp = report.imported.as_ref().expect("imported section");
        assert_eq!(imp.ecu_index, 0);
        assert_eq!(imp.did, None);
        assert!(imp.request_name.contains("21 61"), "{}", imp.request_name);
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].name, "High voltage battery health");
        assert_eq!(imp.readings[0].text, "79.95 percent");
        assert_eq!(imp.readings[0].raw_value, 7995);
        let text = report.to_json_string();
        assert!(text.contains("\"text\":\"79.95 percent\""), "{text}");
        assert!(text.contains("\"unconfirmed\":true"), "{text}");
    }

    #[test]
    fn health_obdb_non_pack_hdr_uses_command_hdr() {
        // Leaf SOH lives on 0x79B, which is not a pack ECU id: the
        // imported reader falls back to the command's own hdr.
        let brand = by_id("renault").unwrap();
        let file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"79B","rax":"7BB","cmd":{"21":"61"},"signals":[{"id":"LEAF_HVBAT_SOH","name":"High voltage battery health","fmt":{"bix":16,"len":16,"max":100,"div":100,"unit":"percent"}}]}]}"#,
        )
        .unwrap();
        struct Scripted {
            frames: Vec<crate::transport::Frame>,
            queue: std::collections::VecDeque<crate::transport::Frame>,
        }
        impl Transport for Scripted {
            fn send(
                &mut self,
                frame: &crate::transport::Frame,
            ) -> std::result::Result<(), Error> {
                self.frames.push(frame.clone());
                let sf = frame.data.first().is_some_and(|b| b >> 4 == 0);
                if sf {
                    let len = (frame.data[0] & 0x0F) as usize;
                    let payload = &frame.data[1..1 + len.min(frame.data.len() - 1)];
                    if payload == [0x21, 0x61] {
                        // Leaf test-case payload start: 61 61 1A 5E 1F 3B
                        // (SOH at data offset 2 -> 0x1F3B / 100 = 79.95 %).
                        self.queue.push_back(crate::transport::Frame::for_id(
                            0x7BB,
                            vec![0x06, 0x61, 0x61, 0x1A, 0x5E, 0x1F, 0x3B],
                        ));
                    }
                }
                Ok(())
            }
            fn recv(
                &mut self,
            ) -> std::result::Result<Option<crate::transport::Frame>, Error> {
                match self.queue.pop_front() {
                    Some(f) => Ok(Some(f)),
                    None => Err(Error::Timeout),
                }
            }
        }
        let mut scripted = Scripted {
            frames: Vec::new(),
            queue: Default::default(),
        };
        let report = build_health_report_with_imported(
            &mut scripted,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Obdb(&file)),
        );
        let imp = report.imported.as_ref().expect("imported section");
        assert_eq!(imp.ecu_name, "OBDb 0x79B");
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].text, "79.95 percent");
        // The 0x21 61 request really went to the command's hdr 0x79B.
        assert!(
            scripted
                .frames
                .iter()
                .any(|f| f.id == 0x79B && f.data == vec![0x02, 0x21, 0x61]),
            "request to 0x79B not observed: {:?}",
            scripted.frames
        );
    }

    #[test]
    fn health_report_includes_mode06_results() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        let obd = report.obd.as_ref().expect("obd section");
        assert_eq!(obd.mode06_results.len(), 6);
        let first = &obd.mode06_results[0];
        assert_eq!(first.test_id, 0x01);
        assert_eq!(first.component_id, 0x01);
        assert_eq!(first.value, 0.125);
        let text = report.to_json_string();
        assert!(text.contains("\"mode06\":["), "mode06 missing in JSON");
        assert!(text.contains("\"pass\":true"));
    }

    #[test]
    fn health_report_includes_dtc_snapshot_and_extended() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        let first = &report.modules[0].dtcs[0];
        assert_eq!(first.code, brand.dtcs[0].0);
        let snap = first.snapshot.as_ref().expect("snapshot enriched");
        assert_eq!(snap.record, 0x01);
        let entries = crate::obd::snapshot_entries(&snap.data).expect("snapshot layout");
        assert_eq!(entries.len(), 4);
        let ext = first.extended.as_ref().expect("extended enriched");
        assert_eq!(ext.record, 0x01);
        assert_eq!(ext.data[0], 3); // occurrence counter
        let text = report.to_json_string();
        assert!(text.contains("\"snapshot\":{"), "snapshot missing in JSON");
        assert!(
            text.contains("\"occurrence_counter\":3"),
            "extended missing in JSON"
        );
        assert!(text.contains("1450"), "snapshot rpm missing in JSON");
    }

    #[test]
    fn health_imported_includes_bit_field_readings() {
        let brand = by_id("renault").unwrap();
        let db = crate::ddt4all_ecu::EcuDatabase::parse_json(
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],"requests":[{"name":"ReadStates","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4},"GearState":{"firstbyte":4,"bitoffset":0}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},"GearState":{"bitscount":4,"bytescount":1}}}"#,
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_with_imported(
            &mut mock,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Ddt4all(&db)),
        );
        let imp = report.imported.as_ref().unwrap();
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        let names: Vec<&str> = imp.readings.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"EngineSpeed"), "{names:?}");
        assert!(names.contains(&"GearState"), "{names:?}");
        assert!(report.to_json_string().contains("GearState"));
    }

    #[test]
    fn html_report_contains_modules_dtcs_mode06_and_live() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        let html = render_html_report(&report);
        assert!(html.starts_with("<!DOCTYPE html"), "not a standalone page");
        assert!(html.contains("Renault / Dacia"));
        assert!(html.contains(brand.vin));
        assert!(html.contains("P0301"));
        assert!(html.contains("Silindir 1")); // Turkish description
        assert!(html.contains("1450")); // snapshot rpm entry
        assert!(html.contains("Mode $06"));
        assert!(html.contains("Engine speed")); // live PID name
        assert!(html.contains("rpm"));
        assert_eq!(format_date_ms(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_date_ms(1798070305273), "2026-12-23 23:58:25 UTC");
        assert_eq!(esc_html("<a>&\"'"), "&lt;a&gt;&amp;&quot;&#39;");
    }

    #[test]
    fn sweep_ms_modules_finds_and_dedupes() {
        let brand = by_id("ford").unwrap();
        let mut mock = MockTransport::new(brand);
        let existing = vec![ModuleHealth {
            name: "PCM",
            request_id: 0x7E0,
            response_id: 0x7E8,
            online: true,
            vin: None,
            dtcs: Vec::new(),
            error: None,
        }];
        let found = sweep_ms_modules(
            &mut mock,
            SafetyMode::Simulation,
            &existing,
            MS_CAN_SWEEP_RANGES,
            None,
        );
        let ids: Vec<u32> = found.iter().map(|m| m.request_id).collect();
        assert!(ids.contains(&0x760) && ids.contains(&0x726), "{ids:?}");
        assert!(!ids.contains(&0x7E0));
        assert!(found
            .iter()
            .all(|m| m.online && m.name == "MS-CAN" && !m.dtcs.is_empty()));
        assert!(found[0].dtcs[0].snapshot.is_some());
    }

    #[test]
    fn health_report_enriches_dtcs_from_obdex() {
        let brand = by_id("renault").unwrap();
        let obdex = crate::obdex::ObdexDb::parse_yaml(
            "- code: P0301\n  title:\n    en: Cylinder 1 Misfire Detected\n  common_causes:\n    - id: coil\n      likelihood: high\n      label:\n        en: Ignition coil faulty\n",
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_full(
            &mut mock,
            brand,
            SafetyMode::Simulation,
            None,
            Some(&obdex),
        );
        let first = &report.modules[0].dtcs[0];
        assert_eq!(first.obdex_title.as_deref(), Some("Cylinder 1 Misfire Detected"));
        assert_eq!(first.obdex_causes, vec!["Ignition coil faulty".to_string()]);
        let text = report.to_json_string();
        assert!(text.contains("\"obdex_title\""), "json missing obdex_title");
        let html = render_html_report(&report);
        assert!(html.contains("Ignition coil faulty"), "html missing cause");
    }

    #[test]
    fn health_report_with_odx_imported_signals() {
        let brand = by_id("renault").unwrap();
        let db = crate::odx::OdxDatabase::parse(
            "<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID=\"ems.DOP.rpm\"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE=\"A_UINT32\"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE=\"A_UINT32\" /><UNIT-REF ID-REF=\"ems.unit.rpm\" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID=\"ems.RQ.read_rpm\"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type=\"CODED-CONST\"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type=\"CODED-CONST\"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type=\"CODED-CONST\"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID=\"ems.PR.read_rpm\"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type=\"CODED-CONST\"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type=\"VALUE\"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF=\"ems.DOP.rpm\"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID=\"ems.service.read_rpm\" SEMANTIC=\"READ\"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF=\"ems.RQ.read_rpm\"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF=\"ems.PR.read_rpm\"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID=\"ems.unit.rpm\"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>",
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_with_imported(
            &mut mock,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Odx(&db)),
        );
        let imp = report.imported.as_ref().expect("imported section");
        assert_eq!(imp.ecu_name, "EMS_TEST");
        assert_eq!(imp.did, Some(0x2001));
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].name, "rpm");
        assert!(imp.readings[0].text.ends_with("rpm"));
        assert!(report.to_json_string().contains("\"imported\":{"));
    }

    #[test]
    fn health_report_marks_unconfirmed_sources() {
        let brand = by_id("renault").unwrap();
        // Simulator report: flagged as simulated/unconfirmed in JSON + HTML.
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::Simulation);
        let text = report.to_json_string();
        assert!(text.contains("\"provenance\":\"simulator\""), "{text}");
        assert!(text.contains("\"unconfirmed\":true"), "{text}");
        let html = render_html_report(&report);
        assert!(html.contains("Unconfirmed"), "HTML missing banner");
        assert!(html.contains("simulated vehicle"), "HTML missing reason");

        // Real-mode report is a vehicle read, not flagged as simulated.
        let mut mock = MockTransport::new(brand);
        let report = build_health_report(&mut mock, brand, SafetyMode::RealReadOnly);
        let text = report.to_json_string();
        assert!(text.contains("\"provenance\":\"vehicle\""), "{text}");
        assert!(text.contains("\"unconfirmed\":false"), "{text}");
        let html = render_html_report(&report);
        assert!(!html.contains("simulated vehicle"), "{html}");

        // Imported sections stay unconfirmed in real mode too.
        let obdb_file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"7E0","rax":"7E8","cmd":{"22":"2001"},"signals":[
                {"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let mut mock = MockTransport::new(brand);
        let report = build_health_report_with_imported(
            &mut mock,
            brand,
            SafetyMode::RealReadOnly,
            Some(ImportedSource::Obdb(&obdb_file)),
        );
        let parsed = json::parse(&report.to_json_string()).unwrap();
        let imported = parsed.get("imported").expect("imported section");
        assert!(matches!(imported.get("unconfirmed"), Some(Json::Bool(true))));
        assert_eq!(imported.get("source").and_then(Json::as_str), Some("imported"));
        let html = render_html_report(&report);
        assert!(html.contains("unconfirmed"), "HTML imported badge missing");
    }

    #[test]
    fn health_report_survives_offline_transport() {
        struct Dead;
        impl Transport for Dead {
            fn send(
                &mut self,
                _frame: &crate::transport::Frame,
            ) -> std::result::Result<(), Error> {
                Ok(())
            }
            fn recv(
                &mut self,
            ) -> std::result::Result<Option<crate::transport::Frame>, Error> {
                Err(Error::Timeout)
            }
        }
        let brand = by_id("renault").unwrap();
        let mut dead = Dead;
        let report = build_health_report(&mut dead, brand, SafetyMode::RealReadOnly);
        assert!(report.modules.iter().all(|m| !m.online));
        assert!(report.obd.is_none());
        assert!(report.obd_error.is_some());
        assert_eq!(report.overall, "attention");
        assert!(json::parse(&report.to_json_string()).is_ok());
    }

    #[test]
    fn health_imported_ddt4all_foreign_ids_and_json() {
        let brand = by_id("renault").unwrap();
        let db = crate::ddt4all_ecu::EcuDatabase::parse_json(
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],"requests":[{"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}}}"#,
        )
        .unwrap();
        struct Recording {
            inner: crate::ddt4all_ecu::ImportedTransport,
            sent: Vec<crate::transport::Frame>,
            received: Vec<crate::transport::Frame>,
        }
        impl Transport for Recording {
            fn send(&mut self, frame: &crate::transport::Frame) -> std::result::Result<(), Error> {
                self.sent.push(frame.clone());
                self.inner.send(frame)
            }
            fn recv(&mut self) -> std::result::Result<Option<crate::transport::Frame>, Error> {
                let frame = self.inner.recv()?;
                if let Some(f) = &frame {
                    self.received.push(f.clone());
                }
                Ok(frame)
            }
        }
        let mut recording = Recording {
            inner: crate::ddt4all_ecu::ImportedTransport::with_ids(
                db.clone(),
                Some(0x700),
                Some(0x729),
            ),
            sent: Vec::new(),
            received: Vec::new(),
        };
        let selection = ImportedSelection {
            overrides: IdOverrides {
                request_id: Some(0x700),
                response_id: Some(0x729),
            },
            ecu_name: None,
            ecu_index: None,
        };
        let report = build_health_report_full_with_selection(
            &mut recording,
            brand,
            SafetyMode::Simulation,
            Some(ImportedSource::Ddt4all(&db)),
            None,
            selection,
        );
        let imp = report.imported.as_ref().expect("imported section");
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_index, 0);
        assert_eq!(imp.request_id, 0x700);
        assert_eq!(imp.response_id, Some(0x729));
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].name, "EngineSpeed");
        assert!(
            recording
                .sent
                .iter()
                .any(|f| f.id == 0x700 && f.data == vec![0x03, 0x22, 0x20, 0x01]),
            "foreign request not observed: {:?}",
            recording.sent
        );
        assert!(
            recording
                .received
                .iter()
                .any(|f| f.id == 0x729 && f.data.get(1) == Some(&0x62)),
            "foreign response not observed: {:?}",
            recording.received
        );
        let text = report.to_json_string();
        assert!(text.contains("\"request_id\":\"0x700\""), "{text}");
        assert!(text.contains("\"response_id\":\"0x729\""), "{text}");
    }

    #[test]
    fn health_imported_odx_embedded_ids_and_override() {
        let brand = by_id("renault").unwrap();
        let xml = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><COMPARAMS><COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x700</PHYSICAL-DEFAULT-VALUE></COMPARAM><COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanRespUSDTId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x729</PHYSICAL-DEFAULT-VALUE></COMPARAM></COMPARAMS><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="ems.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="ems.unit.rpm" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID="ems.RQ.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="ems.PR.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.read_rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID="ems.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>"#;
        let db = crate::odx::OdxDatabase::parse(xml).unwrap();
        assert_eq!(db.can_request_id, Some(0x700));
        assert_eq!(db.can_response_id, Some(0x729));

        let req = [0x22, 0x20, 0x01];
        let resp = [0x62, 0x20, 0x01, 0x03, 0xE8]; // 1000 / 4 = 250 rpm
        let mut transport = ScriptedTransport::new().rule(0x700, 0x729, &req, &resp);
        let imp = read_imported_odx_live_with_selection(
            &mut transport,
            brand,
            SafetyMode::Simulation,
            &db,
            ImportedSelection::default(),
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_index, 0);
        assert_eq!(imp.request_id, 0x700);
        assert_eq!(imp.response_id, Some(0x729));
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].value, Some(250.0));
        assert!(transport
            .sent
            .iter()
            .any(|f| f.id == 0x700 && f.data == vec![0x03, 0x22, 0x20, 0x01]));

        // Explicit request/response overrides replace the embedded ids.
        let mut transport = ScriptedTransport::new().rule(0x701, 0x72A, &req, &resp);
        let selection = ImportedSelection {
            overrides: IdOverrides {
                request_id: Some(0x701),
                response_id: Some(0x72A),
            },
            ecu_name: None,
            ecu_index: None,
        };
        let imp = read_imported_odx_live_with_selection(
            &mut transport,
            brand,
            SafetyMode::Simulation,
            &db,
            selection,
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.request_id, 0x701);
        assert_eq!(imp.response_id, Some(0x72A));
        assert_eq!(imp.readings.len(), 1);
        assert!(transport
            .sent
            .iter()
            .any(|f| f.id == 0x701 && f.data == vec![0x03, 0x22, 0x20, 0x01]));
    }

    #[test]
    fn health_imported_obdb_leaf_ids_and_override() {
        let brand = by_id("renault").unwrap();
        let file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"hdr":"79B","rax":"7BB","cmd":{"21":"61"},"signals":[{"id":"LEAF_HVBAT_SOH","name":"High voltage battery health","fmt":{"bix":16,"len":16,"max":100,"div":100,"unit":"percent"}}]}]}"#,
        )
        .unwrap();
        let req = [0x21, 0x61];
        let resp = [0x61, 0x61, 0x1A, 0x5E, 0x1F, 0x3B]; // 79.95 %
        let mut transport = ScriptedTransport::new().rule(0x79B, 0x7BB, &req, &resp);
        let imp = read_imported_obdb_live(&mut transport, brand, SafetyMode::Simulation, &file);
        assert_eq!(imp.ecu_name, "OBDb 0x79B");
        assert_eq!(imp.request_id, 0x79B);
        assert_eq!(imp.response_id, Some(0x7BB));
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].text, "79.95 percent");
        assert!(transport
            .sent
            .iter()
            .any(|f| f.id == 0x79B && f.data == vec![0x02, 0x21, 0x61]));

        let mut transport = ScriptedTransport::new().rule(0x79C, 0x7BC, &req, &resp);
        let selection = ImportedSelection {
            overrides: IdOverrides {
                request_id: Some(0x79C),
                response_id: Some(0x7BC),
            },
            ecu_name: None,
            ecu_index: None,
        };
        let imp = read_imported_obdb_live_with_selection(
            &mut transport,
            brand,
            SafetyMode::Simulation,
            &file,
            selection,
        );
        assert_eq!(imp.request_id, 0x79C);
        assert_eq!(imp.response_id, Some(0x7BC));
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].text, "79.95 percent");
        assert!(transport
            .sent
            .iter()
            .any(|f| f.id == 0x79C && f.data == vec![0x02, 0x21, 0x61]));
    }

    #[test]
    fn health_imported_selection_picks_pack_fallback() {
        let brand = by_id("renault").unwrap();
        // OBDb command without hdr/rax uses the selected pack ECU fallback.
        let obdb_file = crate::obdb::ObdbFile::parse(
            r#"{"commands":[{"cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let did_req = [0x22, 0x20, 0x01];
        let did_resp = [0x62, 0x20, 0x01, 0x03, 0xE8];
        let mut by_name = ScriptedTransport::new().rule(0x760, 0x768, &did_req, &did_resp);
        let selection = ImportedSelection {
            ecu_name: Some("  abs "),
            ..ImportedSelection::default()
        };
        let imp = read_imported_obdb_live_with_selection(
            &mut by_name,
            brand,
            SafetyMode::Simulation,
            &obdb_file,
            selection,
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_name, "OBDb 0x760");
        assert_eq!(imp.ecu_index, 1);
        assert_eq!(imp.request_id, 0x760);
        assert_eq!(imp.response_id, None);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].value, Some(250.0));
        assert!(by_name
            .sent
            .iter()
            .any(|f| f.id == 0x760 && f.data == vec![0x03, 0x22, 0x20, 0x01]));

        let mut by_index = ScriptedTransport::new().rule(0x720, 0x728, &did_req, &did_resp);
        let selection = ImportedSelection {
            ecu_index: Some(2),
            ..ImportedSelection::default()
        };
        let imp = read_imported_obdb_live_with_selection(
            &mut by_index,
            brand,
            SafetyMode::Simulation,
            &obdb_file,
            selection,
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_index, 2);
        assert_eq!(imp.request_id, 0x720);
        assert_eq!(imp.response_id, None);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].value, Some(250.0));

        // ddt4all definition without send/recv ids uses the selected pack
        // ECU as fallback too, and the JSON shows a null response id.
        let ddt = crate::ddt4all_ecu::EcuDatabase::parse_json(
            r#"{"endian":"Big","ecuname":"EMS_TEST","devices":[],"requests":[{"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}}}"#,
        )
        .unwrap();
        let mut ddt_transport = ScriptedTransport::new().rule(0x760, 0x768, &did_req, &did_resp);
        let selection = ImportedSelection {
            ecu_name: Some("ABS"),
            ..ImportedSelection::default()
        };
        let imp = read_imported_live_with_selection(
            &mut ddt_transport,
            brand,
            SafetyMode::Simulation,
            ImportedSource::Ddt4all(&ddt),
            selection,
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_index, 1);
        assert_eq!(imp.request_id, 0x760);
        assert_eq!(imp.response_id, None);
        assert_eq!(imp.readings.len(), 1);
        let json = crate::json::stringify(&imported_json(Some(&imp)));
        assert!(json.contains("\"request_id\":\"0x760\""), "{json}");
        assert!(json.contains("\"response_id\":null"), "{json}");

        // ODX database without CAN comparams also falls back to the pack ECU.
        let odx = crate::odx::OdxDatabase::parse(
            r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="ems.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID="ems.RQ.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="ems.PR.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.read_rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#,
        )
        .unwrap();
        assert_eq!(odx.can_request_id, None);
        assert_eq!(odx.can_response_id, None);
        let mut odx_transport = ScriptedTransport::new().rule(0x720, 0x728, &did_req, &did_resp);
        let selection = ImportedSelection {
            ecu_index: Some(2),
            ..ImportedSelection::default()
        };
        let imp = read_imported_odx_live_with_selection(
            &mut odx_transport,
            brand,
            SafetyMode::Simulation,
            &odx,
            selection,
        );
        assert!(imp.error.is_none(), "imported error: {:?}", imp.error);
        assert_eq!(imp.ecu_index, 2);
        assert_eq!(imp.request_id, 0x720);
        assert_eq!(imp.response_id, None);
        assert_eq!(imp.readings.len(), 1);
        assert_eq!(imp.readings[0].value, Some(250.0));
    }

    #[test]
    fn health_report_resolves_local_dtc_sources_and_preserves_sim_flag() {
        let brand = by_id("renault").unwrap();
        let baseline = build_health_report(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
        );
        let code = baseline.modules[0].dtcs[0].code.clone();
        let auto9 = Auto9Db::parse_json(
            "Renault",
            &format!(r#"{{"{code}":"Local Renault resolved fault"}}"#),
        )
        .unwrap();
        let mut tables = DtcTables::new();
        tables.insert(
            "renault",
            &code,
            "Brand table resolved fault",
            Some("Marka tablosu arıza"),
        );
        let report = build_health_report_full_with_dtc_sources(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
            None,
            ImportedSelection::default(),
            DtcSources {
                auto9: Some(&auto9),
                tables: Some(&tables),
                ..DtcSources::default()
            },
        );
        let record = &report.modules[0].dtcs[0];
        assert_eq!(record.dtc_source.as_deref(), Some("brand:renault"));
        assert_eq!(record.dtc_tier, Some(1));
        assert_eq!(
            record.local_description.as_deref(),
            Some("Brand table resolved fault")
        );
        assert_eq!(record.local_description_tr.as_deref(), Some("Marka tablosu arıza"));
        let text = report.to_json_string();
        assert!(text.contains("\"dtc_source\":\"brand:renault\""), "{text}");
        assert!(text.contains("\"dtc_tier\":1"), "{text}");
        assert!(text.contains("\"local_description\":\"Brand table resolved fault\""), "{text}");
        assert!(text.contains("\"unconfirmed\":true"), "{text}");
        let html = render_html_report(&report);
        assert!(html.contains("Marka tablosu arıza"), "{html}");
        assert!(html.contains("brand:renault"), "{html}");

        // Auto9-only resolution (tier 3) also fills local fields; default
        // report without sources keeps the legacy fields absent.
        let report = build_health_report_full_with_dtc_sources(
            &mut MockTransport::new(brand),
            brand,
            SafetyMode::Simulation,
            None,
            ImportedSelection::default(),
            DtcSources {
                auto9: Some(&auto9),
                ..DtcSources::default()
            },
        );
        let record = &report.modules[0].dtcs[0];
        assert_eq!(record.dtc_source.as_deref(), Some("auto9:Renault"));
        assert_eq!(record.local_description.as_deref(), Some("Local Renault resolved fault"));
        assert!(report.to_json_string().contains("\"dtc_tier\":3"));
        assert!(!baseline
            .modules[0]
            .dtcs[0]
            .dtc_source
            .is_some());
    }

    fn topology_row(ecu_name: &str, tx_id: u32, rx_id: u32) -> EcuTopologyRow {
        EcuTopologyRow {
            brand: "renault".into(),
            ecu_name: ecu_name.into(),
            protocol: "UDS".into(),
            tx_id,
            rx_id,
            addressing: "11bit".into(),
            bus: "CAN".into(),
            scope: "fixture".into(),
            source: "fixture".into(),
            license: "CC0-1.0".into(),
            confidence: "imported_unverified".into(),
            vehicle_verified: false,
            verification: None,
        }
    }

    /// Fault-injecting read-only transport: positive 0x62 for 0x22 F190 while
    /// 0x10 0x03 / 0x19 0x02 return NRC or silence as configured. Records
    /// every single-frame UDS payload sent by the client.
    struct FaultGateTransport {
        sent_payloads: Vec<Vec<u8>>,
        queue: std::collections::VecDeque<crate::transport::Frame>,
        extended_denial: Option<u8>,
        dtc_denial: Option<u8>,
    }

    impl FaultGateTransport {
        fn new(extended_denial: Option<u8>, dtc_denial: Option<u8>) -> Self {
            FaultGateTransport {
                sent_payloads: Vec::new(),
                queue: std::collections::VecDeque::new(),
                extended_denial,
                dtc_denial,
            }
        }
    }

    impl Transport for FaultGateTransport {
        fn send(&mut self, frame: &crate::transport::Frame) -> std::result::Result<(), Error> {
            if frame.data.first().is_some_and(|b| b >> 4 == 0) {
                let len = (frame.data[0] & 0x0F) as usize;
                let payload = frame
                    .data
                    .get(1..1 + len)
                    .map(|slice| slice.to_vec())
                    .unwrap_or_default();
                self.sent_payloads.push(payload.clone());
                let sid = payload.first().copied().unwrap_or(0);
                let response: Option<Vec<u8>> = match sid {
                    0x22 => Some(vec![0x62, 0xF1, 0x90, b'T', b'E', b'S', b'T']),
                    0x10 => {
                        let sub = payload.get(1).copied().unwrap_or(0);
                        match sub {
                            0x01 => Some(vec![0x50, 0x01]),
                            0x03 => match self.extended_denial {
                                Some(0) => None,
                                Some(nrc) => Some(vec![0x7F, 0x10, nrc]),
                                None => Some(vec![0x50, 0x03]),
                            },
                            _ => Some(vec![0x7F, 0x10, 0x12]),
                        }
                    }
                    0x19 => match self.dtc_denial {
                        Some(0) => None,
                        Some(nrc) => Some(vec![0x7F, 0x19, nrc]),
                        None => Some(vec![0x59, 0x02, 0xFF]),
                    },
                    0x3E => Some(vec![0x7E, 0x00]),
                    other => Some(vec![0x7F, other, 0x11]),
                };
                if let Some(resp) = response {
                    if let Ok(encoded) = crate::isotp::encode_frames(&resp) {
                        for frame in encoded {
                            self.queue
                                .push_back(crate::transport::Frame::for_id(0x7E8, frame));
                        }
                    }
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> std::result::Result<Option<crate::transport::Frame>, Error> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn topology_health_gate_fault_injection_classifies_fca_renault_vag_readonly() {
        type GateCase = (
            &'static str,
            &'static str,
            Option<u8>,
            Option<u8>,
            SecurityGate,
            &'static str,
        );
        let cases: [GateCase; 4] = [
            ("fiat", "fiat", Some(0x33), Some(0x7F), SecurityGate::FcaSgw, "12+8"),
            (
                "renault",
                "renault",
                Some(0),
                Some(0),
                SecurityGate::RenaultSgw,
                "16+32",
            ),
            (
                "renault",
                "dacia",
                Some(0x7F),
                Some(0),
                SecurityGate::RenaultSgw,
                "16+32",
            ),
            ("vag", "vag", Some(0x33), Some(0x7F), SecurityGate::VagSfd, "SFD"),
        ];
        for (profile_id, raw_brand, extended_denial, dtc_denial, expected_gate, wire) in cases {
            let profile = by_id(profile_id).unwrap();
            let rows = vec![topology_row("Engine", 0x7E0, 0x7E8)];
            let mut transport = FaultGateTransport::new(extended_denial, dtc_denial);
            let report = build_topology_health_report(
                &mut transport,
                profile_id,
                profile.display,
                SafetyMode::RealReadOnly,
                &rows,
                None,
                raw_brand,
            );
            assert!(!transport.sent_payloads.is_empty(), "{raw_brand}");
            for payload in &transport.sent_payloads {
                let sid = *payload.first().expect("non-empty payload");
                assert!(
                    matches!(sid, 0x10 | 0x19 | 0x22 | 0x3E),
                    "{raw_brand}: forbidden service 0x{sid:02X} sent: {payload:02X?}"
                );
                if sid == 0x10 {
                    let sub = payload.get(1).copied().unwrap_or(0);
                    assert!(
                        matches!(sub, 0x01 | 0x03),
                        "{raw_brand}: forbidden session subfunction 0x{sub:02X}"
                    );
                }
            }
            for forbidden in [0x27u8, 0x14, 0x31, 0x2E] {
                assert!(
                    transport
                        .sent_payloads
                        .iter()
                        .all(|payload| payload.first() != Some(&forbidden)),
                    "{raw_brand}: forbidden service 0x{forbidden:02X} was sent"
                );
            }

            let gate_report = report
                .security_gate
                .as_ref()
                .expect("readonly scan always carries security_gate");
            assert_eq!(gate_report.gate, expected_gate, "{raw_brand}");
            assert!(!gate_report.vehicle_verified);
            assert!(gate_report.advice_tr.contains(wire), "{raw_brand}: {}", gate_report.advice_tr);
            assert!(gate_report.advice_tr.contains("salt-okunur"));
            assert!(gate_report.advice_tr.contains("vehicle_verified: false"));
            assert!(!gate_report.evidence.is_empty());
            assert!(gate_report
                .evidence
                .iter()
                .any(|line| line.contains("gönderilmedi")));
            assert!(!report.cable_guide.vehicle_verified);
            assert!(report
                .cable_guide
                .warnings_tr
                .iter()
                .any(|line| line.contains(wire)));
            assert!(!report.sgw_sfd_warning.vehicle_verified);
            assert!(report.sgw_sfd_warning.read_only);
            assert_eq!(report.sgw_sfd_warning.live_gate, Some(expected_gate));
            assert!(report.sgw_sfd_warning.warning_tr.contains(wire));
            assert!(report
                .sgw_sfd_warning
                .wires
                .iter()
                .any(|item| item.contains(wire)));
            assert!(!report.sgw_sfd_warning.next_step_tr.is_empty());

            let json_text = report.to_json_string();
            assert!(json_text.contains("\"security_gate\":"));
            assert!(json_text.contains("\"cable_guide\":"));
            assert!(json_text.contains("\"sgw_sfd_warning\":"));
            assert!(!json_text.contains("\"vehicle_verified\":true"));
            let value = json::parse(&json_text).expect("valid topology report JSON");
            for key in ["security_gate", "cable_guide", "sgw_sfd_warning"] {
                let section = value.get(key).expect("section present");
                assert_eq!(
                    section.get("vehicle_verified"),
                    Some(&Json::Bool(false)),
                    "{raw_brand} {key}"
                );
            }
            let html = render_topology_html_report(&report);
            for needle in ["SGW/SFD", "Güvenlik Kapısı", wire, "vehicle_verified: false"] {
                assert!(html.contains(needle), "{raw_brand} HTML missing {needle}");
            }
            assert!(!html.contains("vehicle_verified: true"));
        }
    }

    #[test]
    fn topology_health_simulator_has_no_gate_but_proactive_sgw_sfd_warning() {
        for (profile_id, raw_brand, wire) in [
            ("fiat", "fiat", "12+8"),
            ("renault", "renault", "16+32"),
            ("vag", "vag", "SFD"),
        ] {
            let profile = by_id(profile_id).unwrap();
            let ecu = &profile.ecus[0];
            let rows = vec![topology_row("Engine", ecu.request_id, ecu.response_id)];
            let mut sim = MockTransport::new(profile);
            let report = build_topology_health_report(
                &mut sim,
                profile_id,
                profile.display,
                SafetyMode::RealReadOnly,
                &rows,
                None,
                raw_brand,
            );
            assert!(report.modules[0].online, "{raw_brand}");
            let gate = report.security_gate.as_ref().unwrap();
            assert_eq!(gate.gate, SecurityGate::None, "{raw_brand}");
            assert!(!gate.vehicle_verified);
            assert!(!report.cable_guide.vehicle_verified);
            assert!(!report.sgw_sfd_warning.vehicle_verified);
            assert!(report.sgw_sfd_warning.read_only);
            assert_eq!(report.sgw_sfd_warning.live_gate, Some(SecurityGate::None));
            assert!(
                report.sgw_sfd_warning.warning_tr.contains(wire),
                "{raw_brand}: {}",
                report.sgw_sfd_warning.warning_tr
            );
            assert!(
                report
                    .sgw_sfd_warning
                    .wires
                    .iter()
                    .any(|item| item.contains(wire)),
                "{raw_brand}: {:?}",
                report.sgw_sfd_warning.wires
            );
            assert!(!report.sgw_sfd_warning.next_step_tr.is_empty());

            let mut guide_text = report.cable_guide.summary_tr.clone();
            for part in report
                .cable_guide
                .interfaces
                .iter()
                .chain(report.cable_guide.cables.iter())
                .chain(report.cable_guide.steps_tr.iter())
                .chain(report.cable_guide.warnings_tr.iter())
            {
                guide_text.push('\n');
                guide_text.push_str(part);
            }
            assert!(
                guide_text.contains(wire),
                "{raw_brand}: cable guide missing {wire}: {guide_text}"
            );

            let value = report.to_json();
            for key in ["security_gate", "cable_guide", "sgw_sfd_warning"] {
                let section = value.get(key).expect("section present");
                assert_eq!(
                    section.get("vehicle_verified"),
                    Some(&Json::Bool(false)),
                    "{raw_brand} {key}"
                );
            }
            let warning = value.get("sgw_sfd_warning").unwrap();
            assert!(warning
                .get("wires")
                .and_then(Json::as_array)
                .unwrap()
                .iter()
                .any(|item| item
                    .as_str()
                    .is_some_and(|text| text.contains(wire))));
            assert_eq!(
                warning.get("live_gate").and_then(Json::as_str),
                Some("none")
            );

            let json_text = report.to_json_string();
            assert!(!json_text.contains("\"vehicle_verified\":true"));
            let html = render_topology_html_report(&report);
            for needle in ["SGW/SFD", "Güvenlik Kapısı", wire, "vehicle_verified: false"] {
                assert!(html.contains(needle), "{raw_brand} HTML missing {needle}");
            }
            assert!(!html.contains("vehicle_verified: true"));
        }
    }

    #[test]
    fn topology_health_report_builder_online_dtcs_and_json() {
        let brand = by_id("renault").unwrap();
        let fixture = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/unified_mini.sqlite"
        ));
        let db = UnifiedDb::open_read_only(fixture).expect("open mini fixture");
        let rows = vec![
            topology_row("Engine", 0x7E0, 0x7E8),
            topology_row("UCH", 0x745, 0x765),
        ];
        let mut mock = MockTransport::new(brand);
        let report = build_topology_health_report(
            &mut mock,
            "renault",
            brand.display,
            SafetyMode::Simulation,
            &rows,
            Some(&db),
            "renault",
        );
        assert_eq!(report.modules.len(), 2);
        assert!(report.modules[0].online);
        assert_eq!(report.modules[0].dtcs.len(), brand.dtcs.len());
        assert!(report.modules[0].dtcs.iter().all(|d| {
            dtc_record_json(d)
                .get("description_tr")
                .and_then(Json::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        }));
        // The unknown 0x745 row is offline with a recorded error, not a panic.
        assert!(!report.modules[1].online);
        assert!(report.modules[1].error.is_some());
        assert_eq!(report.overall, "faults");
        assert_eq!(report.topology_source, "unified_db");

        let value = json::parse(&report.to_json_string()).expect("valid report JSON");
        assert_eq!(value.get("topology_source").and_then(Json::as_str), Some("unified_db"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("brand_profile").and_then(Json::as_str), Some("renault"));
        let modules = value.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(modules.len(), 2);
        let dtcs = modules[0].get("dtcs").and_then(Json::as_array).unwrap();
        assert!(!dtcs.is_empty());
        for dtc in dtcs {
            let tr = dtc.get("description_tr").and_then(Json::as_str).unwrap();
            assert!(!tr.trim().is_empty(), "empty description_tr: {dtc:?}");
            assert!(dtc.get("failure_type").is_some());
            assert!(dtc.get("failure_type_name").is_some());
        }
        let html = render_topology_html_report(&report);
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("unified_db"));
    }

    #[test]
    fn topology_health_report_enriches_p0100_from_unified_db() {
        let brand = by_id("renault").unwrap();
        let fixture = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/unified_mini.sqlite"
        ));
        let db = UnifiedDb::open_read_only(fixture).expect("open mini fixture");
        let encoded = crate::dtc::encode_uds("P0100", 0x2F).unwrap();
        let mut dtc_response = vec![0x59, 0x02, 0xFF];
        dtc_response.extend_from_slice(&encoded);
        dtc_response.push(0x2F);
        let mut transport = ScriptedTransport::new()
            .rule(0x7E0, 0x7E8, &[0x10, 0x01], &[0x50, 0x01])
            .rule(0x7E0, 0x7E8, &[0x19, 0x02, 0xFF], &dtc_response);
        let rows = vec![topology_row("Engine", 0x7E0, 0x7E8)];
        let report = build_topology_health_report(
            &mut transport,
            "renault",
            brand.display,
            SafetyMode::Simulation,
            &rows,
            Some(&db),
            "renault",
        );
        assert!(report.modules[0].online);
        let record = &report.modules[0].dtcs[0];
        assert_eq!(record.code, "P0100");
        assert_eq!(
            record.local_description_tr.as_deref(),
            Some("Hava kütle ölçer devresi arızası")
        );
        let value = report.to_json();
        let dtc = &value.get("modules").and_then(Json::as_array).unwrap()[0]
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap()[0];
        assert_eq!(
            dtc.get("description_tr").and_then(Json::as_str),
            Some("Hava kütle ölçer devresi arızası")
        );
        assert_eq!(
            dtc.get("db_description_tr").and_then(Json::as_str),
            Some("Hava kütle ölçer devresi arızası")
        );
    }

    fn report_diff_before_health() -> &'static str {
        r#"{
          "command":"health",
          "brand":"renault",
          "brand_display":"Renault / Dacia",
          "mode":"real",
          "generated_at_ms":1700000000000,
          "overall":"faults",
          "vehicle_verified":true,
          "summary":{"modules_total":2,"modules_online":2,"uds_dtc_count":3},
          "modules":[
            {"name":"Motor","vin":"VF1BEFORE000000001","dtcs":[
              {"code":"P0301","description_tr":"Silindir 1 ateşleme hatası","description":"Cylinder 1 misfire detected","status":"0x2F","failure_type":"0x2F","failure_type_name":"Signal invalid"},
              {"code":"P0171","description_tr":"Özel Türkçe karışım açıklaması","description":"System too lean"}
            ]},
            {"name":"ABS","dtcs":[
              {"code":"C0035","description":"Left front wheel speed sensor circuit"}
            ]}
          ]
        }"#
    }

    fn report_diff_after_health() -> &'static str {
        r#"{
          "command":"health",
          "brand":"renault",
          "brand_display":"Renault / Dacia",
          "mode":"real",
          "generated_at_ms":1700003600000,
          "overall":"attention",
          "vehicle_verified":true,
          "modules":[
            {"name":"Motor","vin":"VF1BEFORE000000001","dtcs":[
              {"code":"P0301","description":"Cylinder 1 misfire detected","status":"0x08"}
            ]},
            {"name":"ABS","dtcs":[
              {"code":"C0035","description_tr":"Sol ön teker hız sensörü","description":"Left front wheel speed sensor circuit"},
              {"code":"P0420","description_tr":"Katalizör verimi düşük","description":"Catalyst efficiency below threshold","status":"0x09"}
            ]}
          ]
        }"#
    }

    #[test]
    fn report_diff_resolves_remaining_persistent_and_new_dtcs() {
        let diff = build_report_diff(report_diff_before_health(), report_diff_after_health()).unwrap();
        assert_eq!(diff.vin, "VF1BEFORE000000001");
        assert_eq!(diff.brand, "Renault / Dacia");
        assert_eq!(diff.brand_raw, "renault");
        assert_eq!(diff.before_generated_at_ms, Some(1_700_000_000_000));
        assert_eq!(diff.after_generated_at_ms, Some(1_700_003_600_000));
        assert_eq!(diff.before_overall.as_deref(), Some("faults"));
        assert_eq!(diff.after_overall.as_deref(), Some("attention"));
        assert_eq!(diff.summary.before_total, 3);
        assert_eq!(diff.summary.after_total, 3);
        assert_eq!(diff.summary.resolved, 1);
        assert_eq!(diff.summary.remaining, 3);
        assert_eq!(diff.summary.persistent, 2);
        assert_eq!(diff.summary.new, 1);
        assert_eq!(diff.summary.before_modules, 2);
        assert_eq!(diff.summary.after_modules, 2);

        assert_eq!(diff.resolved.len(), 1);
        let resolved = &diff.resolved[0];
        assert_eq!(resolved.code, "P0171");
        assert_eq!(resolved.module, "Motor");
        assert_eq!(resolved.description_tr, "Özel Türkçe karışım açıklaması");
        assert_eq!(resolved.description_en, "System too lean");
        assert_eq!(resolved.category, ReportDiffCategory::Resolved);

        assert_eq!(diff.remaining.len(), 3);
        let p0301 = diff.remaining.iter().find(|d| d.code == "P0301").unwrap();
        assert_eq!(p0301.module, "Motor");
        assert_eq!(p0301.category, ReportDiffCategory::Persistent);
        assert_eq!(p0301.status.as_deref(), Some("0x08"));
        let expected_tr = dtc::describe_tr("P0301")
            .map(str::to_string)
            .unwrap_or_else(|| dtc::describe_or_generic_tr("P0301").to_string());
        assert_eq!(p0301.description_tr, expected_tr);
        assert_eq!(p0301.description_en, "Cylinder 1 misfire detected");
        let c0035 = diff.remaining.iter().find(|d| d.code == "C0035").unwrap();
        assert_eq!(c0035.module, "ABS");
        assert_eq!(c0035.category, ReportDiffCategory::Persistent);
        assert_eq!(c0035.description_tr, "Sol ön teker hız sensörü");
        let p0420 = diff.remaining.iter().find(|d| d.code == "P0420").unwrap();
        assert_eq!(p0420.module, "ABS");
        assert_eq!(p0420.category, ReportDiffCategory::New);
        assert_eq!(p0420.description_tr, "Katalizör verimi düşük");

        assert_eq!(diff.resolved_codes(), vec!["P0171"]);
        assert_eq!(
            diff.remaining_codes(),
            vec!["P0301", "C0035", "P0420"]
        );
        assert_eq!(diff.persistent_codes(), vec!["P0301", "C0035"]);
        assert_eq!(diff.new_codes(), vec!["P0420"]);
    }

    #[test]
    fn report_diff_supports_scan_ecus_shape_vin_and_brand_fallbacks() {
        let before = r#"{
          "command":"scan",
          "brand":"alfa",
          "brand_display":"Alfa Romeo",
          "brand_profile":"fiat",
          "generated_at_ms":1700000000000,
          "overall":"faults",
          "obd":{"info":{"vin":"ZARALFA0000000001"}},
          "ecus":[
            {"ecu_name":"ABS","vin":"ZARECU00000000002","dtcs":[{"code":"C1234","description_tr":"ABS sensör arızası"}]},
            {"name":"Motor","dtcs":[{"code":"P0100","description":"MAF circuit"}]}
          ]
        }"#;
        let after = r#"{
          "command":"scan",
          "brand":"alfa",
          "generated_at_ms":1700003600000,
          "overall":"healthy",
          "ecus":[
            {"name":"ABS","dtcs":[]},
            {"name":"Motor","dtcs":[]}
          ]
        }"#;
        let diff = build_report_diff(before, after).unwrap();
        assert_eq!(diff.before_vin, "ZARALFA0000000001");
        assert_eq!(diff.after_vin, "");
        assert_eq!(diff.vin, "ZARALFA0000000001");
        assert_eq!(diff.brand, "Alfa Romeo");
        assert_eq!(diff.brand_raw, "alfa");
        assert_eq!(diff.summary.before_total, 2);
        assert_eq!(diff.summary.after_total, 0);
        assert_eq!(diff.summary.resolved, 2);
        assert_eq!(diff.summary.remaining, 0);
        assert_eq!(diff.before_overall.as_deref(), Some("faults"));
        assert_eq!(diff.after_overall.as_deref(), Some("healthy"));
        assert_eq!(diff.resolved[0].module, "ABS");
        assert_eq!(diff.resolved[0].description_tr, "ABS sensör arızası");
        assert_eq!(diff.resolved[1].module, "Motor");
        assert_eq!(diff.resolved[1].description_en, "MAF circuit");

        // Top-level VIN wins over module VIN; module VIN is used when no
        // top-level or obd.info VIN exists; brand_display wins over raw.
        let with_top = r#"{"vin":"TOPLEVELVIN0000001","brand":"fiat","brand_display":"Fiat","ecus":[{"name":"ECU","vin":"ECUVIN000000000002","dtcs":[]}]}"#;
        let diff = build_report_diff(with_top, with_top).unwrap();
        assert_eq!(diff.vin, "TOPLEVELVIN0000001");
        assert_eq!(diff.brand, "Fiat");
        let with_module = r#"{"brand_profile":"fiat","ecus":[{"name":"ECU","vin":"ECUVIN000000000002","dtcs":[]}]}"#;
        let diff = build_report_diff(with_module, with_module).unwrap();
        assert_eq!(diff.vin, "ECUVIN000000000002");
        assert_eq!(diff.brand, "fiat");
        assert_eq!(diff.brand_raw, "fiat");
    }

    #[test]
    fn report_diff_deduplicates_by_code_and_module() {
        let before = r#"{"brand":"x","modules":[
          {"name":"Motor","dtcs":[{"code":"p0301","description_tr":"ön açıklama"}]},
          {"name":"Yedek Motor","dtcs":[{"code":"P0301"}]}
        ]}"#;
        let after = r#"{"brand":"x","modules":[
          {"name":"motor","dtcs":[
            {"code":"p0301","description_tr":"ilk açıklama"},
            {"code":"P0301","description_tr":"ikinci açıklama"},
            {"code":"P0301"}
          ]}
        ]}"#;
        let diff = build_report_diff(before, after).unwrap();
        // "Motor" and "motor" match case-insensitively; same-module duplicates
        // collapse to the first occurrence, while another module stays distinct.
        assert_eq!(diff.summary.before_total, 2);
        assert_eq!(diff.summary.after_total, 1);
        assert_eq!(diff.summary.resolved, 1);
        assert_eq!(diff.summary.remaining, 1);
        assert_eq!(diff.summary.persistent, 1);
        assert_eq!(diff.summary.new, 0);
        assert_eq!(diff.resolved[0].module, "Yedek Motor");
        assert_eq!(diff.remaining[0].module, "motor");
        assert_eq!(diff.remaining[0].code, "P0301");
        assert_eq!(diff.remaining[0].description_tr, "ilk açıklama");
    }

    #[test]
    fn report_diff_tolerates_missing_and_malformed_fields_and_reports_errors() {
        let valid = r#"{"brand":"x","modules":[]}"#;
        for (before, after, needle) in [
            ("{broken", valid, "before"),
            (valid, "{broken", "after"),
            ("[]", valid, "before"),
            (valid, "\"text\"", "after"),
            ("", valid, "before"),
        ] {
            let err = build_report_diff(before, after).expect_err("invalid input must error");
            assert!(err.contains("JSON"), "{err}");
            assert!(err.contains(needle), "{err}");
        }
        let empty = build_report_diff("{}", "{}").unwrap();
        assert_eq!(empty.vin, "");
        assert_eq!(empty.brand, "Bilinmiyor");
        assert_eq!(empty.summary.before_total, 0);
        assert_eq!(empty.summary.after_total, 0);
        assert_eq!(empty.resolved.len(), 0);
        assert_eq!(empty.remaining.len(), 0);

        let messy = r#"{"modules":[{"name":"A","dtcs":[42,{"code":""},{"code":"P0100"},null]}],"ecus":[]}"#;
        let diff = build_report_diff(messy, "{}").unwrap();
        assert_eq!(diff.summary.before_total, 1);
        assert_eq!(diff.resolved[0].code, "P0100");
        assert_eq!(diff.resolved[0].module, "A");

        // Scan-style ecus entries without a `name` field fall back to ecu_name.
        let unnamed = r#"{"ecus":[{"dtcs":[{"code":"P0200"}]}]}"#;
        let diff = build_report_diff(unnamed, unnamed).unwrap();
        assert_eq!(diff.remaining[0].module, "Bilinmeyen Modül");
        assert_eq!(diff.remaining[0].category, ReportDiffCategory::Persistent);
    }

    #[test]
    fn report_diff_html_is_turkish_printable_and_escaped() {
        let before = r#"{
          "brand":"<script>alert('brand')</script>",
          "brand_display":"Kötü & <b>\"Marka\"</b>",
          "vin":"VIN<script>alert(1)</script>&\"'",
          "generated_at_ms": 0,
          "overall":"faults\" onmouseover=\"x",
          "vehicle_verified": true,
          "modules":[{"name":"Motor<img src=x onerror=1>","dtcs":[
            {"code":"P0171","description_tr":"<script>alert('tr')</script> & \"tırnak\"","description":"<i>Lean</i> & \"quote\"","status":"0x2F","failure_type":"0x2F","failure_type_name":"<b>ft</b>"}
          ]}]
        }"#;
        let after = r#"{
          "brand":"x",
          "vin":"VIN2",
          "generated_at_ms": 86400000,
          "overall":"healthy",
          "modules":[]
        }"#;
        let mut diff = build_report_diff(before, after).unwrap();
        diff.report_generated_at_ms = 172_800_000;
        let html = render_diff_html_report(&diff);
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("lang=\"tr\""));
        assert!(html.contains("Ön Tarama / Son Tarama Karşılaştırma Raporu"));
        assert!(html.contains("Ön Tarama vs. Son Tarama"));
        assert!(html.contains("Doğrulanmamış"));
        assert!(html.contains("vehicle_verified: false"));
        assert!(!html.contains("vehicle_verified: true"));
        assert!(html.contains("@media print"));
        assert!(html.contains("Çözülen DTC'ler"));
        assert!(html.contains("Kalan DTC'ler"));
        assert!(html.contains("Olumlu gelişme"));
        assert!(html.contains("1970-01-01 00:00:00 UTC"));
        assert!(html.contains("1970-01-02 00:00:00 UTC"));
        assert!(html.contains("1970-01-03 00:00:00 UTC"));
        assert!(!html.contains("<script>"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("<i>Lean</i>"), "{html}");
        assert!(!html.contains("<b>ft</b>"), "{html}");
        assert!(!html.contains("onmouseover=\"x\""), "{html}");
        assert!(html.contains("&lt;script&gt;alert(&#39;tr&#39;)&lt;/script&gt;"));
        assert!(html.contains("&lt;b&gt;ft&lt;/b&gt;"));
        assert!(html.contains("&lt;img src=x onerror=1&gt;"));
        assert!(html.contains("Kötü &amp; &lt;b&gt;&quot;Marka&quot;&lt;/b&gt;"));
        assert!(html.contains("VIN&lt;script&gt;alert(1)&lt;/script&gt;&amp;&quot;&#39;"));
        assert!(html.contains("&lt;i&gt;Lean&lt;/i&gt; &amp; &quot;quote&quot;"));
        assert!(html.contains("Güç aktarma organı") || html.contains("P0171"));

        let html = render_diff_report_html(report_diff_before_health(), report_diff_after_health())
            .unwrap();
        assert!(html.contains("Renault / Dacia"));
        assert!(html.contains("VF1BEFORE000000001"));
        assert!(html.contains("Karışım") || html.contains("Özel Türkçe karışım açıklaması"));
        assert!(html.contains("Katalizör verimi düşük"));
        assert!(html.contains("Çözülen DTC'ler"));
        assert!(html.contains("Kalan DTC'ler"));
        assert!(html.contains("Devam eden: 2 · Yeni: 1"));
        assert!(html.contains("Arıza Var"));
        assert!(html.contains("Dikkat Gerekli"));
        assert!(html.contains("Olumlu gelişme"));
        assert!(html.contains("Dikkat:"));
        assert!(render_diff_report_html("{bad", report_diff_after_health()).is_err());
    }

    struct IsoScriptedTransport {
        rules: Vec<(u32, u32, Vec<u8>, Vec<u8>)>,
        sent: Vec<crate::transport::Frame>,
        queue: std::collections::VecDeque<crate::transport::Frame>,
    }

    impl IsoScriptedTransport {
        fn new() -> Self {
            IsoScriptedTransport {
                rules: Vec::new(),
                sent: Vec::new(),
                queue: std::collections::VecDeque::new(),
            }
        }

        fn rule(
            mut self,
            request_id: u32,
            response_id: u32,
            request_payload: &[u8],
            response_payload: &[u8],
        ) -> Self {
            self.rules.push((
                request_id,
                response_id,
                request_payload.to_vec(),
                response_payload.to_vec(),
            ));
            self
        }
    }

    fn single_frame_payload(frame: &crate::transport::Frame) -> Option<Vec<u8>> {
        let first = *frame.data.first()?;
        if first >> 4 != 0 {
            return None;
        }
        let len = usize::from(first & 0x0F);
        frame.data.get(1..1 + len).map(|slice| slice.to_vec())
    }

    impl Transport for IsoScriptedTransport {
        fn send(&mut self, frame: &crate::transport::Frame) -> std::result::Result<(), Error> {
            self.sent.push(frame.clone());
            let Some(payload) = single_frame_payload(frame) else {
                return Ok(());
            };
            for (req_id, resp_id, req, resp) in &self.rules {
                if frame.id == *req_id && payload == *req {
                    let encoded = crate::isotp::encode_frames(resp).expect("encode response");
                    for data in encoded {
                        self.queue
                            .push_back(crate::transport::Frame::standard(*resp_id, data));
                    }
                    break;
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> std::result::Result<Option<crate::transport::Frame>, Error> {
            Ok(self.queue.pop_front())
        }
    }

    fn wp27_fixture_db(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "openlaunch_health_wp27_{tag}_{}_{nanos}_{}.sqlite",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let fixture = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/unified_mini.sqlite"
        ));
        std::fs::copy(fixture, &path).expect("copy mini fixture");
        let conn = rusqlite::Connection::open(&path).expect("open fixture for inserts");
        let rows = [
            (
                "18E4",
                "Rail pressure",
                "bar",
                "{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}",
            ),
            ("18E5", "Engine speed (OEM)", "rpm", "((A*256)+B)/4"),
            (
                "18E6",
                "Intake pressure",
                "kPa",
                "service=0x22; scale=1.0/4.0; offset=0",
            ),
        ];
        for (identifier, name, unit, formula) in rows {
            conn.execute(
                "INSERT INTO dids_pids(kind, identifier, name, description, brand, unit, \
                 formula, source, confidence, vehicle_verified) \
                 VALUES ('wp27_did', ?1, ?2, ?3, 'renault', ?4, ?5, 'wp27-fixture', \
                 'imported_unverified', 0)",
                rusqlite::params![
                    identifier,
                    name,
                    format!("{name} fixture description"),
                    unit,
                    formula,
                ],
            )
            .expect("insert wp27 DID row");
        }
        path
    }

    #[test]
    fn freeze_frame_parser_handles_obd_length_fixed_chain_and_raw_fallback() {
        // Existing OBD-style [count, 0x01, pid, bytes...] layout stays
        // byte-for-byte compatible (PID 04 load, PID 0C rpm 1450).
        let obd = vec![
            0x02, 0x01, 0x04, 0x2D, 0x01, 0x0C, 0x16, 0xA8,
        ];
        let entries = parse_snapshot_dids(&obd).expect("OBD snapshot layout");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, 0x0104);
        assert_eq!(entries[0].1, vec![0x2D]);
        assert_eq!(entries[1].0, 0x010C);
        assert_eq!(entries[1].1, vec![0x16, 0xA8]);
        let decoded = decode_freeze_frame_entries(&obd, None, "renault").expect("OBD decode");
        assert_eq!(decoded[1].did, 0x010C);
        assert_eq!(decoded[1].name.as_deref(), Some("Engine speed"));
        assert_eq!(decoded[1].value, Some(1450.0));
        assert_eq!(decoded[1].unit.as_deref(), Some("rpm"));
        assert_eq!(decoded[1].source.as_deref(), Some("obd_pid"));
        assert!(!decoded[1].vehicle_verified);

        // Count-prefixed length-delimited OEM entries.
        let length_prefixed = vec![
            0x02, 0x18, 0xE4, 0x02, 0x12, 0x34, 0x18, 0xE5, 0x01, 0x7B,
        ];
        let entries = parse_snapshot_dids(&length_prefixed).expect("length-prefixed layout");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], (0x18E4, vec![0x12, 0x34]));
        assert_eq!(entries[1], (0x18E5, vec![0x7B]));

        // Count-prefixed fixed-width entries (DID + 2 data bytes each).
        let fixed = vec![
            0x02, 0x18, 0xE4, 0x12, 0x34, 0x18, 0xE5, 0x56, 0x78,
        ];
        let entries = parse_snapshot_dids(&fixed).expect("fixed-width layout");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0], (0x18E4, vec![0x12, 0x34]));
        assert_eq!(entries[1], (0x18E5, vec![0x56, 0x78]));

        // Count-less length-delimited chain (single OEM entry).
        let chain = vec![0x18, 0xE4, 0x02, 0x12, 0x34];
        let entries = parse_snapshot_dids(&chain).expect("count-less chain");
        assert_eq!(entries, vec![(0x18E4, vec![0x12, 0x34])]);

        // Unknown layout returns None so callers preserve raw hex.
        let unknown = [0xDE, 0xAD, 0xBE, 0xEF];
        assert!(parse_snapshot_dids(&unknown).is_none());
        assert!(decode_freeze_frame_entries(&unknown, None, "renault").is_none());
        assert!(parse_extended_dids(&[0x03, 0x0C, 0, 1, 0xE2, 0x40, 0x37, 0x14]).is_none());
    }

    #[test]
    fn topology_health_decodes_oem_snapshot_and_extended_via_db() {
        let db_path = wp27_fixture_db("snapshot");
        let db = UnifiedDb::open_read_only(&db_path).expect("open wp27 fixture");
        let meta_before = std::fs::metadata(&db_path).expect("fixture metadata");
        let (len_before, mtime_before) = (meta_before.len(), meta_before.modified().unwrap());
        let brand = by_id("renault").unwrap();
        let encoded = crate::dtc::encode_uds("P0100", 0x2F).expect("encode P0100");
        let dtc_bytes = [encoded[0], encoded[1], encoded[2]];
        let mut dtc_response = vec![0x59, 0x02, 0xFF];
        dtc_response.extend_from_slice(&dtc_bytes);
        dtc_response.push(0x2F);
        let snapshot_data = vec![
            0x02, 0x18, 0xE4, 0x02, 0x0F, 0xA0, 0x18, 0xE5, 0x02, 0x0C, 0x30,
        ];
        let mut snapshot_response =
            vec![0x59, 0x04, dtc_bytes[0], dtc_bytes[1], dtc_bytes[2], 0x2F, 0x01];
        snapshot_response.extend_from_slice(&snapshot_data);
        let mut extended_data = vec![3, 12, 0x00, 0x01, 0xE2, 0x40, 0x37, 0x14];
        extended_data.extend_from_slice(&[
            0x01, 0x18, 0xE6, 0x02, 0x00, 0x64,
        ]);
        let mut extended_response =
            vec![0x59, 0x06, dtc_bytes[0], dtc_bytes[1], dtc_bytes[2], 0x2F, 0x01];
        extended_response.extend_from_slice(&extended_data);
        let mut transport = IsoScriptedTransport::new()
            .rule(0x7E0, 0x7E8, &[0x10, 0x01], &[0x50, 0x01])
            .rule(0x7E0, 0x7E8, &[0x19, 0x02, 0xFF], &dtc_response)
            .rule(
                0x7E0,
                0x7E8,
                &[0x19, 0x04, dtc_bytes[0], dtc_bytes[1], dtc_bytes[2], 0x01],
                &snapshot_response,
            )
            .rule(
                0x7E0,
                0x7E8,
                &[0x19, 0x06, dtc_bytes[0], dtc_bytes[1], dtc_bytes[2], 0x01],
                &extended_response,
            );
        let rows = vec![topology_row("Engine", 0x7E0, 0x7E8)];
        let report = build_topology_health_report(
            &mut transport,
            "renault",
            brand.display,
            SafetyMode::Simulation,
            &rows,
            Some(&db),
            "renault",
        );
        let record = &report.modules[0].dtcs[0];
        assert_eq!(record.code, "P0100");
        assert_eq!(
            record.local_description_tr.as_deref(),
            Some("Hava kütle ölçer devresi arızası")
        );
        assert_eq!(record.snapshot_entries.len(), 2);
        let rail = &record.snapshot_entries[0];
        assert_eq!(rail.did, 0x18E4);
        assert_eq!(rail.name.as_deref(), Some("Rail pressure"));
        assert_eq!(rail.value, Some(400.0));
        assert_eq!(rail.unit.as_deref(), Some("bar"));
        assert_eq!(rail.raw, "0FA0");
        assert_eq!(
            rail.formula.as_deref(),
            Some("{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}")
        );
        assert_eq!(rail.source.as_deref(), Some("wp27-fixture"));
        assert_eq!(rail.confidence.as_deref(), Some("imported_unverified"));
        assert_eq!(rail.brand.as_deref(), Some("renault"));
        assert!(!rail.vehicle_verified);
        let speed = &record.snapshot_entries[1];
        assert_eq!(speed.did, 0x18E5);
        assert_eq!(speed.value, Some(780.0));
        assert_eq!(speed.unit.as_deref(), Some("rpm"));

        assert_eq!(record.extended_entries.len(), 1);
        let intake = &record.extended_entries[0];
        assert_eq!(intake.did, 0x18E6);
        assert_eq!(intake.name.as_deref(), Some("Intake pressure"));
        assert_eq!(intake.value, Some(25.0));
        assert_eq!(intake.unit.as_deref(), Some("kPa"));

        // Both the report JSON and the shared dtc_record_json (used by
        // scan --from-db) expose the decoded fields while preserving the
        // existing occurrence/aging/odometer/battery fields.
        let report_json = report.to_json();
        let dtc_json = &report_json
            .get("modules")
            .and_then(Json::as_array)
            .unwrap()[0]
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap()[0];
        let snap_entries = dtc_json
            .get("snapshot")
            .and_then(|s| s.get("entries"))
            .and_then(Json::as_array)
            .expect("snapshot entries JSON");
        assert_eq!(snap_entries.len(), 2);
        assert_eq!(snap_entries[0].get("did").and_then(Json::as_str), Some("0x18E4"));
        assert_eq!(
            snap_entries[0].get("name").and_then(Json::as_str),
            Some("Rail pressure")
        );
        assert_eq!(snap_entries[0].get("value").and_then(Json::as_f64), Some(400.0));
        assert_eq!(snap_entries[0].get("unit").and_then(Json::as_str), Some("bar"));
        assert_eq!(snap_entries[0].get("text").and_then(Json::as_str), Some("400"));
        assert_eq!(snap_entries[0].get("raw").and_then(Json::as_str), Some("0FA0"));
        assert!(snap_entries[0].get("formula").and_then(Json::as_str).is_some());
        assert_eq!(
            snap_entries[0].get("source").and_then(Json::as_str),
            Some("wp27-fixture")
        );
        assert_eq!(
            snap_entries[0].get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        let extended = dtc_json.get("extended").expect("extended JSON");
        assert_eq!(
            extended.get("occurrence_counter").and_then(Json::as_f64),
            Some(3.0)
        );
        assert_eq!(
            extended.get("aging_counter").and_then(Json::as_f64),
            Some(12.0)
        );
        assert_eq!(
            extended.get("odometer_km").and_then(Json::as_f64),
            Some(123_456.0)
        );
        assert_eq!(
            extended.get("battery_mv").and_then(Json::as_f64),
            Some(14_100.0)
        );
        let ext_entries = extended
            .get("entries")
            .and_then(Json::as_array)
            .expect("extended entries JSON");
        assert_eq!(ext_entries.len(), 1);
        assert_eq!(
            ext_entries[0].get("name").and_then(Json::as_str),
            Some("Intake pressure")
        );
        assert_eq!(
            ext_entries[0].get("value").and_then(Json::as_f64),
            Some(25.0)
        );
        let shared = dtc_record_json(record);
        assert_eq!(
            shared
                .get("snapshot")
                .and_then(|s| s.get("entries"))
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(2)
        );

        // Read-only proof: fixture DB copy untouched.
        let meta_after = std::fs::metadata(&db_path).expect("fixture metadata after");
        assert_eq!(meta_after.len(), len_before);
        assert_eq!(meta_after.modified().unwrap(), mtime_before);
        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn fault_vs_live_delta_pure_live_and_readonly_gating() {
        let db_path = wp27_fixture_db("fault_vs_live");
        let db = UnifiedDb::open_read_only(&db_path).expect("open wp27 fixture");
        let snapshot_data = vec![
            0x02, 0x18, 0xE4, 0x02, 0x0F, 0xA0, 0x18, 0xE5, 0x02, 0x0C, 0x30,
        ];
        let fault_entries =
            decode_freeze_frame_entries(&snapshot_data, Some(&db), "renault")
                .expect("decode snapshot");
        assert_eq!(fault_entries.len(), 2);
        let mut transport = IsoScriptedTransport::new()
            .rule(
                0x7E0,
                0x7E8,
                &[0x22, 0x18, 0xE4],
                &[0x62, 0x18, 0xE4, 0x10, 0x00],
            )
            .rule(
                0x7E0,
                0x7E8,
                &[0x22, 0x18, 0xE5],
                &[0x62, 0x18, 0xE5, 0x0B, 0xB8],
            );
        let report = read_fault_vs_live_with_transport(
            &mut transport,
            SafetyMode::RealReadOnly,
            0x7E0,
            Some(&db),
            "renault",
            &fault_entries,
            Some("P0100"),
            Some("Engine"),
        );
        assert_eq!(report.dtc_code.as_deref(), Some("P0100"));
        assert_eq!(report.ecu.as_deref(), Some("Engine"));
        assert_eq!(report.brand.as_deref(), Some("renault"));
        assert_eq!(report.rows.len(), 2);
        let rail = &report.rows[0];
        assert_eq!(rail.did, 0x18E4);
        assert_eq!(rail.name.as_deref(), Some("Rail pressure"));
        assert_eq!(rail.fault_raw, "0FA0");
        assert_eq!(rail.fault_value, Some(400.0));
        assert_eq!(rail.fault_text, "400");
        assert_eq!(rail.fault_unit.as_deref(), Some("bar"));
        assert_eq!(rail.live_raw.as_deref(), Some("1000"));
        assert_eq!(rail.live_value, Some(409.6));
        assert_eq!(rail.live_unit.as_deref(), Some("bar"));
        let delta = rail.delta.expect("rail delta");
        assert!((delta - 9.6).abs() < 1e-6, "delta {delta}");
        assert_eq!(rail.delta_unit.as_deref(), Some("bar"));
        assert!(rail.error.is_none());
        let speed = &report.rows[1];
        assert_eq!(speed.did, 0x18E5);
        assert_eq!(speed.fault_value, Some(780.0));
        assert_eq!(speed.live_value, Some(750.0));
        assert_eq!(speed.delta, Some(-30.0));
        assert_eq!(speed.delta_unit.as_deref(), Some("rpm"));
        let json = report.to_json();
        assert_eq!(json.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(json.get("read_only"), Some(&Json::Bool(true)));

        // Safety gate: RealReadOnly only emitted read-class 0x22 requests
        // (single-frame payloads; no 0x10 session writes or 0x10 0x02).
        for frame in &transport.sent {
            let payload = single_frame_payload(frame).expect("single-frame request");
            assert_eq!(payload.first().copied(), Some(0x22), "payload {payload:02X?}");
            assert!(
                !(payload.first() == Some(&0x10) && payload.get(1) == Some(&0x02)),
                "unexpected 0x10 0x02"
            );
        }

        // Pure supplied-live computation: missing live DID becomes null/error
        // and does not prevent deltas for the others.
        let supplied = vec![
            LiveDidReading::from_value(0x18E4, Some(410.0), Some("410".into()), Some("bar".into())),
            LiveDidReading::decoded(
                0x18E5,
                &[0x0B, 0xB8],
                Some("((A*256)+B)/4"),
                Some("rpm"),
            ),
        ];
        let pure = build_fault_vs_live_report(&fault_entries, &supplied);
        assert_eq!(pure.rows[0].delta, Some(10.0));
        assert_eq!(pure.rows[0].delta_unit.as_deref(), Some("bar"));
        assert_eq!(pure.rows[1].live_value, Some(750.0));
        assert_eq!(pure.rows[1].delta, Some(-30.0));

        let extended_data = vec![
            3, 12, 0x00, 0x01, 0xE2, 0x40, 0x37, 0x14, 0x01, 0x18, 0xE6, 0x02, 0x00, 0x64,
        ];
        let extended_entries = decode_extended_did_entries(&extended_data, Some(&db), "renault");
        let mut combined = fault_entries.clone();
        combined.extend(extended_entries);
        let partial = build_fault_vs_live_report(&combined, &supplied);
        assert_eq!(partial.rows.len(), 3);
        let missing = &partial.rows[2];
        assert_eq!(missing.did, 0x18E6);
        assert_eq!(missing.live_value, None);
        assert_eq!(missing.delta, None);
        assert!(missing.error.is_some());
        assert!(missing.live_raw.is_none());

        let meta_before = std::fs::metadata(&db_path).expect("metadata");
        drop(db);
        assert_eq!(meta_before.len(), std::fs::metadata(&db_path).unwrap().len());
        let _ = std::fs::remove_file(&db_path);
    }
}
