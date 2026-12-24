//! Brand-less automatic vehicle detection ("one-click Auto-VIN").
//!
//! Tries the common diagnostic links in order within a 3-second budget:
//!
//! 1. 11-bit CAN 500 kbps: OBD-II functional `0x7DF` Mode 09 PID 02 VIN,
//!    then UDS physical `0x7E0` DID `0xF190`;
//! 2. 29-bit CAN 500 kbps: OBD-II functional `0x18DB33F1` Mode 09 PID 02,
//!    then UDS physical `0x18DA10F1` (Fiat Egea/Doblo and other 29-bit
//!    Stellantis ECUs);
//! 3. 11-bit CAN 250 kbps (`0x7DF` / `0x7E0`);
//! 4. K-Line: ISO 9141-2 (`ATSP3`), KWP2000 5-baud (`ATSP4`) and KWP2000
//!    fast-init (`ATSP5`) via ELM327 Mode 09 PID 02.
//!
//! The transport adapter (`Elm327Transport`, SocketCAN, ...) reconfigures the
//! physical link in [`AutoTransport::prepare_auto_phase`]. The returned VIN
//! is decoded with ISO 3779; callers enrich it with the unified SQLite WMI
//! table (913 WMIs), the vPIC VDS rules (398,670 patterns) and the brand
//! pack ECU list. `vehicle_verified` is always `false`.

use crate::json::Json;
use crate::transport::{Error, Result, Transport};
#[cfg(test)]
use crate::transport::Frame;
use crate::uds::UdsClient;
use crate::vin::{decode_vin, find_vin_in_bytes};
use std::time::{Duration, Instant};

/// Total nominal auto-detection budget across all phases.
pub const AUTO_VIN_BUDGET: Duration = Duration::from_secs(3);
/// OBD-II functional request id, 11-bit CAN.
pub const OBD_FUNCTIONAL_11: u32 = 0x7DF;
/// UDS physical request id, 11-bit CAN (generic engine ECU).
pub const UDS_PHYSICAL_11: u32 = 0x7E0;
/// OBD-II functional request id, 29-bit CAN (ISO 15765-4 normal fixed).
pub const OBD_FUNCTIONAL_29: u32 = 0x18DB33F1;
/// UDS physical request id, 29-bit CAN (tester 0xF1 -> ECU 0x10, Fiat Egea).
pub const UDS_PHYSICAL_29: u32 = 0x18DA10F1;

/// Link phase probed by [`auto_detect_vin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoPhase {
    Can11Bit500k,
    Can29Bit500k,
    Can11Bit250k,
    KLine,
}

impl AutoPhase {
    pub const ALL: [AutoPhase; 4] = [
        AutoPhase::Can11Bit500k,
        AutoPhase::Can29Bit500k,
        AutoPhase::Can11Bit250k,
        AutoPhase::KLine,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoPhase::Can11Bit500k => "11bit_500k",
            AutoPhase::Can29Bit500k => "29bit_500k",
            AutoPhase::Can11Bit250k => "11bit_250k",
            AutoPhase::KLine => "kline",
        }
    }

    pub fn protocol_description(self) -> &'static str {
        match self {
            AutoPhase::Can11Bit500k => "ISO 15765-4 CAN 11-bit 500 kbps",
            AutoPhase::Can29Bit500k => "ISO 15765-4 CAN 29-bit 500 kbps",
            AutoPhase::Can11Bit250k => "ISO 15765-4 CAN 11-bit 250 kbps",
            AutoPhase::KLine => "ISO 9141-2 / ISO 14230 K-Line",
        }
    }
}

/// Transport capability needed by automatic VIN detection.
pub trait AutoTransport: Transport {
    /// Configure the underlying link for `phase` (ELM `ATSP6`/`ATSP7`/
    /// `ATSP8`/K-Line protocols, etc.). Fixed transports can leave the
    /// default no-op implementation.
    fn prepare_auto_phase(&mut self, _phase: AutoPhase) -> Result<()> {
        Ok(())
    }

    /// Attempt the K-Line phase: try ISO 9141-2 (`ATSP3`), KWP2000 5-baud
    /// (`ATSP4`) and KWP2000 fast-init (`ATSP5`) with `0902`, restoring
    /// `ATH1` + `ATSP6` afterwards. The default reports that the transport
    /// has no K-Line support.
    fn probe_kline_vin(&mut self) -> Result<String> {
        Err(Error::Protocol(
            "K-Line VIN probe is not supported by this transport".into(),
        ))
    }
}

/// One probed method/phase in the auto-detection sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoAttempt {
    pub phase: &'static str,
    pub method: &'static str,
    pub request_id: Option<u32>,
    pub ok: bool,
    pub vin: Option<String>,
    pub error: Option<String>,
    pub elapsed_ms: u128,
}

impl AutoAttempt {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("phase".into(), Json::String(self.phase.to_string())),
            ("method".into(), Json::String(self.method.to_string())),
            (
                "request_id".into(),
                self.request_id
                    .map(|id| Json::String(format!("0x{id:X}")))
                    .unwrap_or(Json::Null),
            ),
            ("ok".into(), Json::Bool(self.ok)),
            (
                "vin".into(),
                self.vin.clone().map(Json::String).unwrap_or(Json::Null),
            ),
            (
                "error".into(),
                self.error.clone().map(Json::String).unwrap_or(Json::Null),
            ),
            (
                "elapsed_ms".into(),
                Json::Number(self.elapsed_ms as f64),
            ),
        ])
    }
}

/// Successful automatic detection result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoDetection {
    pub vin: String,
    pub phase: AutoPhase,
    pub method: &'static str,
    pub request_id: Option<u32>,
    pub attempts: Vec<AutoAttempt>,
    pub elapsed_ms: u128,
    pub vehicle_verified: bool,
}

impl AutoDetection {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("vin".into(), Json::String(self.vin.clone())),
            ("phase".into(), Json::String(self.phase.label().to_string())),
            ("protocol".into(), Json::String(self.phase.protocol_description().to_string())),
            ("method".into(), Json::String(self.method.to_string())),
            (
                "request_id".into(),
                self.request_id
                    .map(|id| Json::String(format!("0x{id:X}")))
                    .unwrap_or(Json::Null),
            ),
            (
                "elapsed_ms".into(),
                Json::Number(self.elapsed_ms as f64),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "attempts".into(),
                Json::Array(self.attempts.iter().map(AutoAttempt::to_json).collect()),
            ),
        ])
    }
}

/// Run the sequential 11-bit/29-bit/250k/K-Line VIN probe within `budget`.
pub fn auto_detect_vin<T: AutoTransport>(
    transport: &mut T,
    budget: Duration,
) -> Result<AutoDetection> {
    let overall = Instant::now();
    let mut attempts: Vec<AutoAttempt> = Vec::new();
    for phase in AutoPhase::ALL {
        if overall.elapsed() >= budget {
            attempts.push(AutoAttempt {
                phase: phase.label(),
                method: "skipped_budget",
                request_id: None,
                ok: false,
                vin: None,
                error: Some(format!(
                    "auto budget {} ms exhausted before phase",
                    budget.as_millis()
                )),
                elapsed_ms: overall.elapsed().as_millis(),
            });
            break;
        }
        if let Err(e) = transport.prepare_auto_phase(phase) {
            attempts.push(AutoAttempt {
                phase: phase.label(),
                method: "prepare",
                request_id: None,
                ok: false,
                vin: None,
                error: Some(e.to_string()),
                elapsed_ms: overall.elapsed().as_millis(),
            });
            continue;
        }
        if phase == AutoPhase::KLine {
            let started = Instant::now();
            let result = transport.probe_kline_vin();
            let elapsed_ms = started.elapsed().as_millis();
            match result.and_then(|vin| validate_and_decode(&vin).map(|i| i.vin)) {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "kline_obd_mode09",
                        request_id: None,
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "kline_obd_mode09",
                        request_id: None,
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "kline_obd_mode09",
                        request_id: None,
                        ok: false,
                        vin: None,
                        error: Some(e.to_string()),
                        elapsed_ms,
                    });
                    continue;
                }
            }
        }
        let (obd_id, uds_id) = match phase {
            AutoPhase::Can11Bit500k | AutoPhase::Can11Bit250k => {
                (OBD_FUNCTIONAL_11, UDS_PHYSICAL_11)
            }
            AutoPhase::Can29Bit500k => (OBD_FUNCTIONAL_29, UDS_PHYSICAL_29),
            AutoPhase::KLine => unreachable!(),
        };
        // 1) OBD-II Mode 09 PID 02 VIN.
        if overall.elapsed() < budget {
            let started = Instant::now();
            let result = probe_obd_mode09(transport, obd_id);
            let elapsed_ms = started.elapsed().as_millis();
            match result {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "obd_mode09_pid02",
                        request_id: Some(obd_id),
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "obd_mode09_pid02",
                        request_id: Some(obd_id),
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => attempts.push(AutoAttempt {
                    phase: phase.label(),
                    method: "obd_mode09_pid02",
                    request_id: Some(obd_id),
                    ok: false,
                    vin: None,
                    error: Some(e.to_string()),
                    elapsed_ms,
                }),
            }
        }
        // 2) UDS ReadDataByIdentifier DID 0xF190.
        if overall.elapsed() < budget {
            let started = Instant::now();
            let result = probe_uds_f190(transport, uds_id);
            let elapsed_ms = started.elapsed().as_millis();
            match result {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "uds_did_f190",
                        request_id: Some(uds_id),
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "uds_did_f190",
                        request_id: Some(uds_id),
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => attempts.push(AutoAttempt {
                    phase: phase.label(),
                    method: "uds_did_f190",
                    request_id: Some(uds_id),
                    ok: false,
                    vin: None,
                    error: Some(e.to_string()),
                    elapsed_ms,
                }),
            }
        }
    }
    Err(Error::Protocol(format!(
        "auto: no readable VIN on 11-bit/29-bit 500k, 250k or K-Line within {} ms ({} attempts)",
        budget.as_millis(),
        attempts.len()
    )))
}

fn validate_and_decode(vin: &str) -> Result<crate::vin::VinInfo> {
    let cleaned = vin.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    decode_vin(cleaned)
}

fn probe_obd_mode09<T: AutoTransport>(transport: &mut T, request_id: u32) -> Result<String> {
    let data = {
        let mut client = UdsClient::new(transport, crate::transport::SafetyMode::RealReadOnly);
        client.request_with_id(request_id, &[0x09, 0x02])?.1
    };
    if data.first() != Some(&0x49) {
        return Err(Error::Protocol(
            "OBD Mode 09 PID 02 response did not start with 0x49".into(),
        ));
    }
    let raw = find_vin_in_bytes(&data)
        .ok_or_else(|| Error::Protocol("OBD Mode 09 PID 02 response has no 17-char VIN".into()))?;
    Ok(validate_and_decode(&raw)?.vin)
}

fn probe_uds_f190<T: AutoTransport>(transport: &mut T, request_id: u32) -> Result<String> {
    let vin = {
        let mut client = UdsClient::new(transport, crate::transport::SafetyMode::RealReadOnly);
        client.read_vin(request_id)?
    };
    Ok(validate_and_decode(&vin)?.vin)
}

/// Test/helper transport that serves a single canned VIN response over
/// ISO-TP when a particular phase is active. Used by unit tests.
#[cfg(test)]
struct ScriptedAutoTransport {
    vin: String,
    answer_phase: AutoPhase,
    answer_id: u32,
    obd_style: bool,
    active_phase: Option<AutoPhase>,
    phases_seen: Vec<AutoPhase>,
    inbox: std::collections::VecDeque<Frame>,
    kline_vin: Option<String>,
    saw_kline_prepare: bool,
}

#[cfg(test)]
impl ScriptedAutoTransport {
    fn new(vin: &str, phase: AutoPhase, id: u32, obd_style: bool) -> Self {
        ScriptedAutoTransport {
            vin: vin.to_string(),
            answer_phase: phase,
            answer_id: id,
            obd_style,
            active_phase: None,
            phases_seen: Vec::new(),
            inbox: std::collections::VecDeque::new(),
            kline_vin: None,
            saw_kline_prepare: false,
        }
    }
}

#[cfg(test)]
impl Transport for ScriptedAutoTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        if self.active_phase != Some(self.answer_phase) || frame.id != self.answer_id {
            return Ok(());
        }
        let payload = if self.obd_style {
            let mut p = vec![0x49, 0x02, 0x01];
            p.extend_from_slice(self.vin.as_bytes());
            p
        } else {
            let mut p = vec![0x62, 0xF1, 0x90];
            p.extend_from_slice(self.vin.as_bytes());
            p
        };
        let response_id = if frame.extended || frame.id > 0x7FF {
            0x18DAF110
        } else {
            0x7E8
        };
        for data in crate::isotp::encode_frames(&payload)? {
            let resp = if response_id > 0x7FF {
                Frame::extended(response_id, data)
            } else {
                Frame::standard(response_id, data)
            };
            self.inbox.push_back(resp);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inbox.pop_front())
    }
}

#[cfg(test)]
impl AutoTransport for ScriptedAutoTransport {
    fn prepare_auto_phase(&mut self, phase: AutoPhase) -> Result<()> {
        self.phases_seen.push(phase);
        self.active_phase = Some(phase);
        if phase == AutoPhase::KLine {
            self.saw_kline_prepare = true;
        }
        Ok(())
    }

    fn probe_kline_vin(&mut self) -> Result<String> {
        self.kline_vin
            .clone()
            .ok_or_else(|| Error::Protocol("no K-Line ECU answered".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;

    #[test]
    fn detects_vin_on_11bit_500k_with_simulator() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let det = auto_detect_vin(&mut mock, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.vin, brand.vin);
        assert_eq!(det.phase, AutoPhase::Can11Bit500k);
        assert_eq!(det.method, "obd_mode09_pid02");
        assert_eq!(det.request_id, Some(OBD_FUNCTIONAL_11));
        assert!(!det.vehicle_verified);
        assert_eq!(det.attempts.len(), 1);
        assert!(det.attempts[0].ok);
    }

    #[test]
    fn detects_29bit_fiat_uds_f190_when_11bit_silent() {
        let brand = by_id("fiat").unwrap();
        let mut transport =
            ScriptedAutoTransport::new(brand.vin, AutoPhase::Can29Bit500k, UDS_PHYSICAL_29, false);
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.vin, brand.vin);
        assert_eq!(det.phase, AutoPhase::Can29Bit500k);
        assert_eq!(det.method, "uds_did_f190");
        assert_eq!(det.request_id, Some(0x18DA10F1));
        // 11-bit attempts were tried and failed before 29-bit succeeded.
        assert!(det
            .attempts
            .iter()
            .any(|a| a.phase == "11bit_500k" && !a.ok));
        assert_eq!(
            transport.phases_seen,
            vec![AutoPhase::Can11Bit500k, AutoPhase::Can29Bit500k]
        );
    }

    #[test]
    fn tolerates_29bit_obd_and_250k_phases() {
        let brand = by_id("renault").unwrap();
        let mut transport =
            ScriptedAutoTransport::new(brand.vin, AutoPhase::Can11Bit250k, OBD_FUNCTIONAL_11, true);
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.phase, AutoPhase::Can11Bit250k);
        assert_eq!(det.method, "obd_mode09_pid02");
        assert_eq!(
            transport.phases_seen,
            vec![
                AutoPhase::Can11Bit500k,
                AutoPhase::Can29Bit500k,
                AutoPhase::Can11Bit250k
            ]
        );
    }

    #[test]
    fn kline_phase_runs_when_can_phases_fail() {
        let brand = by_id("fiat").unwrap();
        let mut transport =
            ScriptedAutoTransport::new("", AutoPhase::Can11Bit500k, 0, true);
        // Answer nothing on CAN, return a VIN on K-Line probe.
        transport.answer_phase = AutoPhase::Can29Bit500k; // never matched by ids
        transport.kline_vin = Some(brand.vin.to_string());
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.phase, AutoPhase::KLine);
        assert_eq!(det.method, "kline_obd_mode09");
        assert_eq!(det.vin, brand.vin);
        assert!(transport.saw_kline_prepare);
    }

    #[test]
    fn reports_failure_when_no_vin_and_respects_budget() {
        let brand = by_id("renault").unwrap();
        let mut transport =
            ScriptedAutoTransport::new("", AutoPhase::Can11Bit500k, 0, true);
        transport.answer_phase = AutoPhase::Can29Bit500k;
        let err = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("no readable VIN")), "{err:?}");

        let mut mock = MockTransport::new(brand);
        let err = auto_detect_vin(&mut mock, Duration::ZERO).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("no readable VIN")), "{err:?}");
    }
}
