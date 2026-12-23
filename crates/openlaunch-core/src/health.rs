//! Vehicle health report: read-only aggregation of UDS module health and
//! generic OBD-II emissions/live data into one JSON-serializable snapshot.
//!
//! Everything in this module uses read-class services only (`0x22`, `0x19`,
//! `0x3E`, OBD modes 01/02/03/07/09/0A), so it works in both simulation and
//! real-vehicle read-only mode.

use crate::brands::BrandProfile;
use crate::dtc;
use crate::json::{self, Json};
use crate::obd::{FreezeFrame, MonitorStatus, ObdClient, PidReading, VehicleInfo};
use crate::transport::{SafetyMode, Transport};
use crate::uds::{DtcRecord, UdsClient};
use std::time::{SystemTime, UNIX_EPOCH};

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
    pub live_data: Vec<PidReading>,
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
pub fn build_health_report<T: Transport>(
    transport: &mut T,
    brand: &'static BrandProfile,
    mode: SafetyMode,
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
                Ok(records) => {
                    module.online = true;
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

    HealthReport {
        brand_id: brand.id,
        brand_display: brand.display,
        mode,
        generated_at_ms: now_ms(),
        overall,
        modules,
        obd,
        obd_error,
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

fn uds_dtc_json(record: &DtcRecord) -> Json {
    Json::Object(vec![
        ("code".into(), Json::String(record.code.clone())),
        (
            "description".into(),
            Json::String(dtc::describe_or_generic(&record.code).to_string()),
        ),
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
    ])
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
                "generated_at_ms".into(),
                Json::Number(self.generated_at_ms as f64),
            ),
            ("overall".into(), Json::String(self.overall.to_string())),
            ("summary".into(), Json::Object(summary)),
            ("modules".into(), Json::Array(modules)),
            ("obd".into(), obd_json),
            ("obd_error".into(), opt_string(self.obd_error.as_deref())),
        ])
    }

    /// Compact JSON text for the report.
    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::{Error, SafetyMode};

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
}
