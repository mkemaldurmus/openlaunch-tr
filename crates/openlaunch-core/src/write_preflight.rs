//! Real-vehicle write preflight: battery voltage and engine speed (KOEO).
//!
//! Before any write/control service in [`SafetyMode::RealWrite`] the client
//! reads OBD-II Mode 01:
//!
//! * PID `0x42` (control module voltage) — must be **>= 11.8 V**;
//! * PID `0x0C` (engine speed) — must be **0 RPM** (key-on, engine-off).
//!
//! A weak battery is the number-one cause of ECU bricking during coding, and
//! an engine that is running makes bus voltage/flash timing unsafe. If either
//! PID cannot be read or fails the thresholds the write is refused with
//! [`Error::Blocked`] before any write frame reaches the bus.

use crate::json::Json;
use crate::obd::decode_pid;
use crate::transport::{Error, Result};
use crate::transport::SafetyMode;

/// Minimum battery/control-module voltage accepted for a real write.
pub const MIN_WRITE_VOLTAGE_V: f64 = 11.8;
/// OBD-II Mode 01 PID carrying control module voltage (2 bytes, /1000 V).
pub const BATTERY_VOLTAGE_PID: u8 = 0x42;
/// OBD-II Mode 01 PID carrying engine speed (2 bytes, /4 rpm).
pub const ENGINE_RPM_PID: u8 = 0x0C;

/// Request ids tried in order for the preflight PIDs: 11-bit physical engine
/// ECU, 11-bit functional OBD, then Fiat/Stellantis 29-bit physical engine
/// ECU (`0x18DA10F1`).
pub const PREFLIGHT_REQUEST_IDS: &[u32] = &[0x7E0, 0x7DF, 0x18DA10F1];

/// Result of a successful battery/RPM preflight.
#[derive(Clone, Debug, PartialEq)]
pub struct WritePreflight {
    pub voltage_v: f64,
    pub rpm: f64,
    pub voltage_ok: bool,
    pub rpm_ok: bool,
    /// Request id that answered both PID reads.
    pub request_id: u32,
    /// Always `false`: software preflight is never a vehicle-verified claim.
    pub vehicle_verified: bool,
}

impl WritePreflight {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("voltage_v".into(), Json::Number(self.voltage_v)),
            ("rpm".into(), Json::Number(self.rpm)),
            ("voltage_ok".into(), Json::Bool(self.voltage_ok)),
            ("rpm_ok".into(), Json::Bool(self.rpm_ok)),
            ("koeo".into(), Json::Bool(self.rpm_ok)),
            (
                "min_voltage_v".into(),
                Json::Number(MIN_WRITE_VOLTAGE_V),
            ),
            (
                "request_id".into(),
                Json::String(format!("0x{:X}", self.request_id)),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// Decode a numeric Mode 01 PID value from a full UDS/OBD response payload
/// (`[0x41, pid, data...]`).
pub fn decode_pid_response(pid: u8, response: &[u8]) -> Result<f64> {
    if response.len() < 3 || response[0] != 0x41 || response[1] != pid {
        return Err(Error::Protocol(format!(
            "write preflight: unexpected Mode 01 response for PID 0x{pid:02X}"
        )));
    }
    let reading = decode_pid(pid, &response[2..])?;
    reading.value.filter(|v| v.is_finite()).ok_or_else(|| {
        Error::Protocol(format!(
            "write preflight: PID 0x{pid:02X} response has no numeric value"
        ))
    })
}

/// Validate raw voltage/RPM readings against the RealWrite thresholds and
/// produce either the preflight report or [`Error::Blocked`].
pub fn validate_preflight(
    voltage_v: f64,
    rpm: f64,
    request_id: u32,
) -> Result<WritePreflight> {
    if !voltage_v.is_finite() || !rpm.is_finite() {
        return Err(Error::Blocked(
            "RealWrite preflight refused: non-finite battery/RPM reading".into(),
        ));
    }
    let voltage_ok = voltage_v >= MIN_WRITE_VOLTAGE_V;
    let rpm_ok = rpm == 0.0;
    let mut reasons = Vec::new();
    if !voltage_ok {
        reasons.push(format!(
            "battery voltage {voltage_v:.2} V < {MIN_WRITE_VOLTAGE_V:.1} V"
        ));
    }
    if !rpm_ok {
        reasons.push(format!(
            "engine speed {rpm:.0} RPM != 0 RPM (KOEO: ignition on, engine off required)"
        ));
    }
    if !reasons.is_empty() {
        return Err(Error::Blocked(format!(
            "RealWrite preflight refused: {}",
            reasons.join("; ")
        )));
    }
    Ok(WritePreflight {
        voltage_v,
        rpm,
        voltage_ok,
        rpm_ok,
        request_id,
        vehicle_verified: false,
    })
}

/// Decode the full Mode 01 response pair for PID 0x42 and 0x0C and validate.
pub fn validate_pid_responses(
    voltage_response: &[u8],
    rpm_response: &[u8],
    request_id: u32,
) -> Result<WritePreflight> {
    let voltage = decode_pid_response(BATTERY_VOLTAGE_PID, voltage_response)?;
    let rpm = decode_pid_response(ENGINE_RPM_PID, rpm_response)?;
    validate_preflight(voltage, rpm, request_id)
}

/// Human-readable policy note for reports/docs.
pub fn policy_note() -> &'static str {
    "RealWrite allows only explicit backup-guarded 0x2E writes and 0x27 SecurityAccess (other write/control services blocked) and requires >= 11.8 V battery voltage and 0 RPM (KOEO), checked via OBD-II Mode 01 PID 0x42/0x0C; vehicle_verified=false"
}

/// Whether a UDS service id triggers the RealWrite battery/RPM preflight.
/// With unbacked write/control services blocked by the RealWrite gate, only
/// `0x27` SecurityAccess and backup-guarded `0x2E` writes require it; reads,
/// DTC clearing and session control do not (clear has its own DTC backup gate).
pub fn service_requires_preflight(mode: SafetyMode, sid: u8) -> bool {
    mode == SafetyMode::RealWrite && matches!(sid, 0x27 | 0x2E)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_and_validates_obd_pid_values() {
        // 12.6 V -> 12600 = 0x3138; 800 rpm -> 3200 = 0x0C80.
        let v = decode_pid_response(0x42, &[0x41, 0x42, 0x31, 0x38]).unwrap();
        let r = decode_pid_response(0x0C, &[0x41, 0x0C, 0x0C, 0x80]).unwrap();
        assert!((v - 12.6).abs() < 1e-9);
        assert!((r - 800.0).abs() < 1e-9);
        assert!(decode_pid_response(0x42, &[0x41, 0x0C, 0, 0]).is_err());
        assert!(decode_pid_response(0x42, &[0x7F, 0x01, 0x11]).is_err());
    }

    #[test]
    fn validates_voltage_and_koeo_thresholds() {
        let ok = validate_preflight(12.6, 0.0, 0x7E0).unwrap();
        assert!(ok.voltage_ok && ok.rpm_ok && !ok.vehicle_verified);
        assert_eq!(ok.request_id, 0x7E0);

        let low = validate_preflight(11.7, 0.0, 0x7E0).unwrap_err();
        assert!(matches!(low, Error::Blocked(ref m) if m.contains("11.7") && m.contains("11.8")), "{low:?}");

        let running = validate_preflight(12.6, 780.0, 0x7E0).unwrap_err();
        assert!(matches!(running, Error::Blocked(ref m) if m.contains("780") && m.contains("KOEO")), "{running:?}");

        let both = validate_preflight(11.5, 900.0, 0x7E0).unwrap_err();
        assert!(matches!(both, Error::Blocked(ref m) if m.contains("battery") && m.contains("engine speed")), "{both:?}");

        // Boundary: exactly 11.8 V and 0 RPM passes.
        assert!(validate_preflight(11.8, 0.0, 0x7E0).is_ok());
    }

    #[test]
    fn decodes_response_pairs_and_policy() {
        let ok = validate_pid_responses(
            &[0x41, 0x42, 0x31, 0x38],
            &[0x41, 0x0C, 0x00, 0x00],
            0x18DA10F1,
        )
        .unwrap();
        assert_eq!(ok.request_id, 0x18DA10F1);
        assert!(validate_pid_responses(
            &[0x41, 0x42, 0x2D, 0xD0], // 11.728 V
            &[0x41, 0x0C, 0x00, 0x00],
            0x7E0,
        )
        .is_err());
        assert!(service_requires_preflight(SafetyMode::RealWrite, 0x2E));
        assert!(service_requires_preflight(SafetyMode::RealWrite, 0x27));
        assert!(!service_requires_preflight(SafetyMode::RealReadOnly, 0x2E));
        assert!(!service_requires_preflight(SafetyMode::RealWrite, 0x14));
        for sid in [0x31, 0x2F, 0x11, 0x85, 0x28] {
            assert!(
                !service_requires_preflight(SafetyMode::RealWrite, sid),
                "sid 0x{sid:02X}"
            );
        }
        assert!(policy_note().contains("11.8"));
        assert!(policy_note().contains("0x2E"));
    }
}
