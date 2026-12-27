//! Vehicle health report: read-only aggregation of UDS module health and
//! generic OBD-II emissions/live data into one JSON-serializable snapshot.
//!
//! Everything in this module uses read-class services only (`0x22`, `0x19`,
//! `0x3E`, OBD modes 01/02/03/07/09/0A), so it works in both simulation and
//! real-vehicle read-only mode.

use crate::automotive9::Auto9Db;
use crate::brands::BrandProfile;
use crate::ddt4all_ecu::EcuDatabase;
use crate::dtc_resolver::{self, DtcTables};
use crate::imported_ids::{self, IdOverrides, ResolvedIds};
use crate::obdex::ObdexDb;
use crate::oem::OemHealth;
use crate::dtc;
use crate::json::{self, Json};
use crate::obd::{
    decode_pid, snapshot_entries, FreezeFrame, Mode06Result, MonitorStatus, ObdClient,
    PidReading, VehicleInfo,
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
/// `0x19 0x02`, `0x3E 0x00`, `0x22 F190`). When a [`UnifiedDb`] handle is
/// available each DTC is enriched with its Turkish DB description.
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
            let _ = uds.diagnostic_session_control(row.tx_id, 0x01);
            match uds.read_dtc_records(row.tx_id) {
                Ok(mut records) => {
                    module.online = true;
                    if let Some(db) = db {
                        for record in &mut records {
                            enrich_dtc_from_unified_db(record, db, brand_query);
                        }
                    }
                    module.dtcs = records;
                }
                Err(Error::Nrc { .. }) => {
                    // Module answers but does not implement 0x19; probe alive.
                    match uds.tester_present(row.tx_id) {
                        Ok(()) => module.online = true,
                        Err(e) => module.error = Some(e.to_string()),
                    }
                }
                Err(e) => module.error = Some(e.to_string()),
            }
            if module.online {
                if let Ok(vin) = uds.read_vin(row.tx_id) {
                    if !vin.is_empty() {
                        module.vin = Some(vin);
                    }
                }
            }
            modules.push(module);
        }
    }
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

fn snapshot_json(record: &crate::uds::DtcSnapshotRecord) -> Json {
    let entries = match crate::obd::snapshot_entries(&record.data) {
        Some(entries) => Json::Array(
            entries
                .iter()
                .map(|(did, bytes)| {
                    let pid = (*did & 0xFF) as u8;
                    match crate::obd::decode_pid(pid, bytes) {
                        Ok(r) => Json::Object(vec![
                            ("did".into(), Json::String(format!("0x{did:04X}"))),
                            ("pid".into(), Json::String(format!("0x{pid:02X}"))),
                            ("name".into(), Json::String(r.name.to_string())),
                            (
                                "value".into(),
                                match r.value {
                                    Some(v) if v.is_finite() => Json::Number(v),
                                    _ => Json::Null,
                                },
                            ),
                            ("unit".into(), Json::String(r.unit.to_string())),
                            ("text".into(), Json::String(r.text.clone())),
                            ("raw".into(), Json::String(hex(bytes))),
                        ]),
                        Err(_) => Json::Object(vec![
                            ("did".into(), Json::String(format!("0x{did:04X}"))),
                            ("raw".into(), Json::String(hex(bytes))),
                        ]),
                    }
                })
                .collect(),
        ),
        None => Json::Null,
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

fn extended_json(record: &crate::uds::DtcExtendedDataRecord) -> Json {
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
    Json::Object(vec![
        ("record".into(), Json::Number(record.record as f64)),
        ("raw".into(), Json::String(hex(&record.data))),
        ("occurrence_counter".into(), num(0)),
        ("aging_counter".into(), num(1)),
        ("odometer_km".into(), u32_at(2)),
        ("battery_mv".into(), u16_at(6)),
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
    })?;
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
                Some(snap) => snapshot_json(snap),
                None => Json::Null,
            },
        ),
        (
            "extended".into(),
            match &record.extended {
                Some(ext) => extended_json(ext),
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
                        match snapshot_entries(&snap.data) {
                            Some(entries) => {
                                let parts: Vec<String> = entries
                                    .iter()
                                    .filter_map(|(did, bytes)| {
                                        let pid = (*did & 0xFF) as u8;
                                        decode_pid(pid, bytes).ok().map(|r| {
                                            format!(
                                                "{} {}",
                                                esc_html(r.name),
                                                esc_html(&r.text)
                                            )
                                        })
                                    })
                                    .collect();
                                cell.push_str(&esc_html(&parts.join("; ")));
                            }
                            None => {
                                cell.push_str(&format!("raw {}", esc_html(&hex(&snap.data))));
                            }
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
         th{background:#eee} code{font-family:monospace}",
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
                    format!(
                        "<code>{}</code> {} [0x{:02X}/0x{:02X}]",
                        esc_html(&d.code),
                        esc_html(&tr_text),
                        d.failure_type,
                        d.status
                    )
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

#[cfg(test)]
mod tests {
    use super::*;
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
}
