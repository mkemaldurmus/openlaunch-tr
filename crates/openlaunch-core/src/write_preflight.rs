//! Real-vehicle write preflight: battery voltage, engine speed and
//! profile-specific preconditions.
//!
//! Before any write/control service in [`SafetyMode::RealWrite`] the client
//! reads OBD-II Mode 01:
//!
//! * PID `0x42` (control module voltage);
//! * PID `0x0C` (engine speed);
//! * PID `0x0D` (vehicle speed) and PID `0x05` (coolant temperature) for
//!   profile-aware checks.
//!
//! Three [`PreflightProfile`]s are supported:
//!
//! * [`PreflightProfile::KoeoStandard`] — `RPM == 0`, `voltage >= 11.8 V`,
//!   `vehicle_speed == 0 km/h` (default for `0x2E` coding/adaptations);
//! * [`PreflightProfile::KoeoHighVoltage`] — `RPM == 0`,
//!   `voltage >= 12.5 V`, `vehicle_speed == 0 km/h` (EPB retract/calibrate,
//!   PROXI write, long coding);
//! * [`PreflightProfile::KoerStationary`] — `RPM > 400`,
//!   `vehicle_speed == 0 km/h`, `coolant_temp >= 70 °C` (DPF forced regen,
//!   injector cutout).
//!
//! A weak battery is the number-one cause of ECU bricking during coding, and
//! an engine that is running makes bus voltage/flash timing unsafe for KOEO
//! operations. If any required PID cannot be read or fails the thresholds
//! the operation is refused with [`Error::Blocked`] before any write frame
//! reaches the bus. All reports keep `vehicle_verified: false`.

use crate::json::Json;
use crate::obd::decode_pid;
use crate::transport::SafetyMode;
use crate::transport::{Error, Result};
use std::fmt;

/// Minimum battery/control-module voltage accepted for a standard KOEO write.
pub const MIN_WRITE_VOLTAGE_V: f64 = 11.8;
/// Minimum battery/control-module voltage for high-voltage KOEO operations
/// (EPB retract/calibrate, PROXI write, long coding).
pub const MIN_HIGH_VOLTAGE_V: f64 = 12.5;
/// Minimum engine speed for KOER stationary operations (strictly greater than
/// this value is required; exactly 400 RPM fails).
pub const KOER_MIN_RPM: f64 = 400.0;
/// Minimum coolant temperature for KOER stationary operations.
pub const KOER_MIN_COOLANT_C: f64 = 70.0;
/// OBD-II Mode 01 PID carrying control module voltage (2 bytes, /1000 V).
pub const BATTERY_VOLTAGE_PID: u8 = 0x42;
/// OBD-II Mode 01 PID carrying engine speed (2 bytes, /4 rpm).
pub const ENGINE_RPM_PID: u8 = 0x0C;
/// OBD-II Mode 01 PID carrying vehicle speed (1 byte, km/h).
pub const VEHICLE_SPEED_PID: u8 = 0x0D;
/// OBD-II Mode 01 PID carrying engine coolant temperature (1 byte, °C + 40).
pub const COOLANT_TEMP_PID: u8 = 0x05;

/// Request ids tried in order for the preflight PIDs: 11-bit physical engine
/// ECU, 11-bit functional OBD, then Fiat/Stellantis 29-bit physical engine
/// ECU (`0x18DA10F1`).
pub const PREFLIGHT_REQUEST_IDS: &[u32] = &[0x7E0, 0x7DF, 0x18DA10F1];

/// Precondition profile for a real-vehicle write/control operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreflightProfile {
    /// `RPM == 0`, battery voltage `>= 11.8 V`, vehicle stationary
    /// (default for `0x2E` coding/adaptations).
    KoeoStandard,
    /// `RPM == 0`, battery voltage `>= 12.5 V`, vehicle stationary
    /// (EPB retract/calibrate, PROXI write, long coding).
    KoeoHighVoltage,
    /// `RPM > 400`, vehicle speed `== 0 km/h`, coolant `>= 70 °C`
    /// (DPF forced regen, injector cutout).
    KoerStationary,
}

impl PreflightProfile {
    /// All profiles in display/iteration order.
    pub const ALL: [PreflightProfile; 3] = [
        PreflightProfile::KoeoStandard,
        PreflightProfile::KoeoHighVoltage,
        PreflightProfile::KoerStationary,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PreflightProfile::KoeoStandard => "koeo-standard",
            PreflightProfile::KoeoHighVoltage => "koeo-high-voltage",
            PreflightProfile::KoerStationary => "koer-stationary",
        }
    }

    /// Parse a profile name from CLI/JSON-style input.
    pub fn parse_cli(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "koeo-standard" | "koeo-standard-11-8" | "koeo" | "standard" => {
                Some(PreflightProfile::KoeoStandard)
            }
            "koeo-high-voltage" | "koeo-high" | "koeo-high-voltage-12-5" | "high-voltage" | "epb" => {
                Some(PreflightProfile::KoeoHighVoltage)
            }
            "koer-stationary" | "koer" | "stationary" => {
                Some(PreflightProfile::KoerStationary)
            }
            _ => None,
        }
    }

    /// Minimum battery voltage for this profile (`None` for KOER profiles,
    /// which run with the engine/alternator on and do not apply a KOEO-style
    /// battery threshold).
    pub fn min_voltage_v(self) -> Option<f64> {
        match self {
            PreflightProfile::KoeoStandard => Some(MIN_WRITE_VOLTAGE_V),
            PreflightProfile::KoeoHighVoltage => Some(MIN_HIGH_VOLTAGE_V),
            PreflightProfile::KoerStationary => None,
        }
    }

    /// Whether this profile requires the engine off (KOEO) or running (KOER).
    pub fn engine_off(self) -> bool {
        !matches!(self, PreflightProfile::KoerStationary)
    }

    pub fn description(self) -> &'static str {
        match self {
            PreflightProfile::KoeoStandard => {
                "KOEO standard: RPM == 0, battery voltage >= 11.8 V, vehicle speed == 0 km/h (default for 0x2E coding/adaptations)"
            }
            PreflightProfile::KoeoHighVoltage => {
                "KOEO high voltage: RPM == 0, battery voltage >= 12.5 V, vehicle speed == 0 km/h (EPB retract/calibrate, PROXI write, long coding)"
            }
            PreflightProfile::KoerStationary => {
                "KOER stationary: RPM > 400, vehicle speed == 0 km/h, coolant >= 70 C (DPF forced regen, injector cutout)"
            }
        }
    }

    pub fn to_json(self) -> Json {
        Json::String(self.as_str().into())
    }
}

impl fmt::Display for PreflightProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured result of evaluating a [`PreflightProfile`] against raw PID
/// readings. `vehicle_verified` is always `false`.
#[derive(Clone, Debug, PartialEq)]
pub struct PreflightReport {
    pub profile: PreflightProfile,
    pub voltage_v: f64,
    pub rpm: f64,
    pub speed_kmh: f64,
    pub coolant_c: f64,
    pub voltage_ok: bool,
    pub rpm_ok: bool,
    pub speed_ok: bool,
    pub coolant_ok: bool,
    /// True only when every check required by the profile passed.
    pub passed: bool,
    /// Human-readable blocked reasons; empty when `passed` is true.
    pub blocked_reasons: Vec<String>,
    /// Always `false`: software preflight is never a vehicle-verified claim.
    pub vehicle_verified: bool,
}

impl PreflightReport {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("profile".into(), self.profile.to_json()),
            ("voltage_v".into(), Json::Number(self.voltage_v)),
            ("rpm".into(), Json::Number(self.rpm)),
            ("speed_kmh".into(), Json::Number(self.speed_kmh)),
            ("coolant_c".into(), Json::Number(self.coolant_c)),
            ("voltage_ok".into(), Json::Bool(self.voltage_ok)),
            ("rpm_ok".into(), Json::Bool(self.rpm_ok)),
            ("speed_ok".into(), Json::Bool(self.speed_ok)),
            ("coolant_ok".into(), Json::Bool(self.coolant_ok)),
            ("passed".into(), Json::Bool(self.passed)),
            (
                "blocked_reasons".into(),
                Json::Array(
                    self.blocked_reasons
                        .iter()
                        .map(|r| Json::String(r.clone()))
                        .collect(),
                ),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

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
    /// Profile against which the readings were checked.
    pub profile: PreflightProfile,
    pub speed_kmh: f64,
    pub coolant_c: f64,
    pub speed_ok: bool,
    pub coolant_ok: bool,
}

impl WritePreflight {
    fn from_report(report: &PreflightReport, request_id: u32) -> Self {
        WritePreflight {
            voltage_v: report.voltage_v,
            rpm: report.rpm,
            voltage_ok: report.voltage_ok,
            rpm_ok: report.rpm_ok,
            request_id,
            vehicle_verified: false,
            profile: report.profile,
            speed_kmh: report.speed_kmh,
            coolant_c: report.coolant_c,
            speed_ok: report.speed_ok,
            coolant_ok: report.coolant_ok,
        }
    }

    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("voltage_v".into(), Json::Number(self.voltage_v)),
            ("rpm".into(), Json::Number(self.rpm)),
            ("voltage_ok".into(), Json::Bool(self.voltage_ok)),
            ("rpm_ok".into(), Json::Bool(self.rpm_ok)),
            ("koeo".into(), Json::Bool(self.profile.engine_off() && self.rpm_ok)),
            (
                "min_voltage_v".into(),
                Json::Number(
                    self.profile
                        .min_voltage_v()
                        .unwrap_or(MIN_WRITE_VOLTAGE_V),
                ),
            ),
            ("profile".into(), self.profile.to_json()),
            ("speed_kmh".into(), Json::Number(self.speed_kmh)),
            ("coolant_c".into(), Json::Number(self.coolant_c)),
            ("speed_ok".into(), Json::Bool(self.speed_ok)),
            ("coolant_ok".into(), Json::Bool(self.coolant_ok)),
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

/// Evaluate `profile` against raw readings and return a structured report.
///
/// Never panics and never returns an unblocked report for a non-finite or
/// out-of-range reading. `vehicle_verified` is always `false`.
pub fn evaluate_preflight_profile(
    profile: PreflightProfile,
    voltage_v: f64,
    rpm: f64,
    speed_kmh: f64,
    coolant_c: f64,
) -> PreflightReport {
    let mut blocked_reasons = Vec::new();
    if !voltage_v.is_finite() {
        blocked_reasons.push("non-finite battery voltage reading".into());
    }
    if !rpm.is_finite() {
        blocked_reasons.push("non-finite engine speed reading".into());
    }
    if !speed_kmh.is_finite() {
        blocked_reasons.push("non-finite vehicle speed reading".into());
    }
    if !coolant_c.is_finite() {
        blocked_reasons.push("non-finite coolant temperature reading".into());
    }

    let min_voltage = profile.min_voltage_v();
    let voltage_ok = match min_voltage {
        Some(min) => voltage_v.is_finite() && voltage_v >= min,
        None => voltage_v.is_finite(),
    };
    let rpm_ok = rpm.is_finite()
        && match profile {
            PreflightProfile::KoerStationary => rpm > KOER_MIN_RPM,
            PreflightProfile::KoeoStandard | PreflightProfile::KoeoHighVoltage => rpm == 0.0,
        };
    let speed_ok = speed_kmh.is_finite() && speed_kmh == 0.0;
    let coolant_ok = coolant_c.is_finite()
        && match profile {
            PreflightProfile::KoerStationary => coolant_c >= KOER_MIN_COOLANT_C,
            PreflightProfile::KoeoStandard | PreflightProfile::KoeoHighVoltage => true,
        };

    if voltage_v.is_finite() {
        if let Some(min) = min_voltage {
            if !voltage_ok {
                blocked_reasons.push(format!(
                    "battery voltage {voltage_v:.2} V < {min:.1} V"
                ));
            }
        }
    }
    if rpm.is_finite() && !rpm_ok {
        match profile {
            PreflightProfile::KoerStationary => blocked_reasons.push(format!(
                "engine speed {rpm:.0} RPM <= {KOER_MIN_RPM:.0} RPM (KOER: engine running required)"
            )),
            PreflightProfile::KoeoStandard | PreflightProfile::KoeoHighVoltage => {
                blocked_reasons.push(format!(
                    "engine speed {rpm:.0} RPM != 0 RPM (KOEO: ignition on, engine off required)"
                ))
            }
        }
    }
    if speed_kmh.is_finite() && !speed_ok {
        blocked_reasons.push(format!(
            "vehicle speed {speed_kmh:.1} km/h != 0 km/h (vehicle must be stationary)"
        ));
    }
    if coolant_c.is_finite() && !coolant_ok {
        blocked_reasons.push(format!(
            "coolant temperature {coolant_c:.1} °C < {KOER_MIN_COOLANT_C:.1} °C (KOER: engine at operating temperature required)"
        ));
    }

    PreflightReport {
        profile,
        voltage_v,
        rpm,
        speed_kmh,
        coolant_c,
        voltage_ok,
        rpm_ok,
        speed_ok,
        coolant_ok,
        passed: blocked_reasons.is_empty(),
        blocked_reasons,
        vehicle_verified: false,
    }
}

/// Validate raw readings against a [`PreflightProfile`] and return the
/// structured report or [`Error::Blocked`] with every failed precondition.
pub fn validate_preflight_profile(
    profile: PreflightProfile,
    voltage_v: f64,
    rpm: f64,
    speed_kmh: f64,
    coolant_c: f64,
) -> Result<PreflightReport> {
    let report = evaluate_preflight_profile(profile, voltage_v, rpm, speed_kmh, coolant_c);
    if !report.passed {
        return Err(Error::Blocked(format!(
            "RealWrite preflight refused [{}]: {}",
            profile.as_str(),
            report.blocked_reasons.join("; ")
        )));
    }
    Ok(report)
}

/// Validate raw voltage/RPM readings against the legacy KoeoStandard
/// thresholds and produce either the preflight report or [`Error::Blocked`].
pub fn validate_preflight(
    voltage_v: f64,
    rpm: f64,
    request_id: u32,
) -> Result<WritePreflight> {
    let report =
        validate_preflight_profile(PreflightProfile::KoeoStandard, voltage_v, rpm, 0.0, 0.0)?;
    Ok(WritePreflight::from_report(&report, request_id))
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

/// Decode Mode 01 PID responses for voltage (0x42), RPM (0x0C), vehicle speed
/// (0x0D) and coolant temperature (0x05) and validate against `profile`.
pub fn validate_profile_pid_responses(
    profile: PreflightProfile,
    voltage_response: &[u8],
    rpm_response: &[u8],
    speed_response: &[u8],
    coolant_response: &[u8],
) -> Result<PreflightReport> {
    let voltage = decode_pid_response(BATTERY_VOLTAGE_PID, voltage_response)?;
    let rpm = decode_pid_response(ENGINE_RPM_PID, rpm_response)?;
    let speed = decode_pid_response(VEHICLE_SPEED_PID, speed_response)?;
    let coolant = decode_pid_response(COOLANT_TEMP_PID, coolant_response)?;
    validate_preflight_profile(profile, voltage, rpm, speed, coolant)
}

/// Human-readable policy note for reports/docs.
pub fn policy_note() -> &'static str {
    "RealWrite allows only explicit backup-guarded 0x2E writes and 0x27 SecurityAccess (other write/control services blocked) with PreflightProfile checks: KoeoStandard >= 11.8 V / RPM 0 / speed 0, KoeoHighVoltage >= 12.5 V / RPM 0 / speed 0, KoerStationary RPM > 400 / speed 0 / coolant >= 70 C; checked via OBD-II Mode 01 PID 0x42/0x0C/0x0D/0x05; vehicle_verified=false"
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

    fn blocked_message(
        profile: PreflightProfile,
        voltage_v: f64,
        rpm: f64,
        speed_kmh: f64,
        coolant_c: f64,
    ) -> String {
        match validate_preflight_profile(profile, voltage_v, rpm, speed_kmh, coolant_c) {
            Err(Error::Blocked(msg)) => msg,
            other => panic!("expected Blocked for {profile} at {voltage_v}V/{rpm}rpm/{speed_kmh}km/h/{coolant_c}C, got {other:?}"),
        }
    }

    #[test]
    fn extracts_and_validates_obd_pid_values() {
        // 12.6 V -> 12600 = 0x3138; 800 rpm -> 3200 = 0x0C80.
        let v = decode_pid_response(0x42, &[0x41, 0x42, 0x31, 0x38]).unwrap();
        let r = decode_pid_response(0x0C, &[0x41, 0x0C, 0x0C, 0x80]).unwrap();
        assert!((v - 12.6).abs() < 1e-9);
        assert!((r - 800.0).abs() < 1e-9);
        let speed = decode_pid_response(0x0D, &[0x41, 0x0D, 0x00]).unwrap();
        assert_eq!(speed, 0.0);
        // Coolant raw 0x6E = 110 -> 70 °C.
        let coolant = decode_pid_response(0x05, &[0x41, 0x05, 0x6E]).unwrap();
        assert_eq!(coolant, 70.0);
        assert!(decode_pid_response(0x42, &[0x41, 0x0C, 0, 0]).is_err());
        assert!(decode_pid_response(0x42, &[0x7F, 0x01, 0x11]).is_err());
    }

    #[test]
    fn validates_voltage_and_koeo_thresholds() {
        let ok = validate_preflight(12.6, 0.0, 0x7E0).unwrap();
        assert!(ok.voltage_ok && ok.rpm_ok && !ok.vehicle_verified);
        assert_eq!(ok.request_id, 0x7E0);
        assert_eq!(ok.profile, PreflightProfile::KoeoStandard);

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
        assert!(policy_note().contains("12.5"));
        assert!(policy_note().contains("70"));
    }

    #[test]
    fn preflight_profile_names_and_descriptions() {
        for profile in PreflightProfile::ALL {
            assert_eq!(PreflightProfile::parse_cli(profile.as_str()), Some(profile));
            assert_eq!(profile.to_string(), profile.as_str());
            assert_eq!(profile.to_json(), Json::String(profile.as_str().into()));
            assert!(profile.description().contains("vehicle speed == 0 km/h"));
            assert!(!profile.description().is_empty());
        }
        assert_eq!(
            PreflightProfile::parse_cli("KOEO_HIGH_VOLTAGE"),
            Some(PreflightProfile::KoeoHighVoltage)
        );
        assert_eq!(
            PreflightProfile::parse_cli("koer"),
            Some(PreflightProfile::KoerStationary)
        );
        assert_eq!(PreflightProfile::parse_cli("bogus"), None);
        assert_eq!(PreflightProfile::KoeoStandard.min_voltage_v(), Some(11.8));
        assert_eq!(PreflightProfile::KoeoHighVoltage.min_voltage_v(), Some(12.5));
        assert_eq!(PreflightProfile::KoerStationary.min_voltage_v(), None);
    }

    #[test]
    fn koeo_standard_profile_boundaries() {
        let profile = PreflightProfile::KoeoStandard;
        let pass = validate_preflight_profile(profile, 11.8, 0.0, 0.0, 20.0).unwrap();
        assert!(pass.passed && pass.voltage_ok && pass.rpm_ok && pass.speed_ok);
        assert!(!pass.vehicle_verified);
        assert!(pass.blocked_reasons.is_empty());

        let low = blocked_message(profile, 11.799, 0.0, 0.0, 20.0);
        assert!(low.contains("battery voltage") && low.contains("11.80"), "{low}");
        assert!(low.contains("11.8"), "{low}");
        let low_7 = blocked_message(profile, 11.7, 0.0, 0.0, 20.0);
        assert!(low_7.contains("11.7") && low_7.contains("11.8"), "{low_7}");

        // Any engine speed above 0 fails KOEO.
        let rpm = blocked_message(profile, 12.6, 1.0, 0.0, 20.0);
        assert!(rpm.contains("engine speed") && rpm.contains("KOEO"), "{rpm}");
        assert!(blocked_message(profile, 12.6, 780.0, 0.0, 20.0).contains("780"));

        // Moving vehicle fails even at valid voltage/RPM.
        let moving = blocked_message(profile, 12.6, 0.0, 5.0, 20.0);
        assert!(moving.contains("vehicle speed") && moving.contains("5.0"), "{moving}");
    }

    #[test]
    fn koeo_high_voltage_profile_boundaries() {
        let profile = PreflightProfile::KoeoHighVoltage;
        let pass = validate_preflight_profile(profile, 12.5, 0.0, 0.0, 20.0).unwrap();
        assert!(pass.passed && pass.voltage_ok && pass.rpm_ok && !pass.vehicle_verified);

        // Exactly 11.8 V passes KoeoStandard but fails KoeoHighVoltage.
        assert!(validate_preflight_profile(PreflightProfile::KoeoStandard, 11.8, 0.0, 0.0, 20.0).is_ok());
        let mid = blocked_message(profile, 11.8, 0.0, 0.0, 20.0);
        assert!(mid.contains("battery voltage") && mid.contains("12.5"), "{mid}");
        let just_below = blocked_message(profile, 12.499, 0.0, 0.0, 20.0);
        assert!(just_below.contains("battery voltage") && just_below.contains("12.5"), "{just_below}");

        assert!(blocked_message(profile, 12.6, 0.25, 0.0, 20.0).contains("KOEO"));
        assert!(blocked_message(profile, 12.6, 0.0, 1.0, 20.0).contains("vehicle speed"));
    }

    #[test]
    fn koer_stationary_profile_boundaries() {
        let profile = PreflightProfile::KoerStationary;
        let pass = validate_preflight_profile(profile, 13.8, 400.25, 0.0, 70.0).unwrap();
        assert!(pass.passed && pass.rpm_ok && pass.speed_ok && pass.coolant_ok);
        assert!(!pass.vehicle_verified);

        // RPM boundary: exactly 400 fails, > 400 passes.
        let at_400 = blocked_message(profile, 13.8, 400.0, 0.0, 70.0);
        assert!(at_400.contains("engine speed") && at_400.contains("400") && at_400.contains("KOER"), "{at_400}");
        let below = blocked_message(profile, 13.8, 399.75, 0.0, 70.0);
        assert!(below.contains("KOER"), "{below}");
        // Engine off (KOEO) is wrong for KOER.
        assert!(blocked_message(profile, 13.8, 0.0, 0.0, 70.0).contains("engine speed"));

        // Vehicle must be stationary and coolant at operating temperature.
        let moving = blocked_message(profile, 13.8, 800.0, 0.1, 70.0);
        assert!(moving.contains("vehicle speed") && moving.contains("0.1"), "{moving}");
        let cold = blocked_message(profile, 13.8, 800.0, 0.0, 69.9);
        assert!(cold.contains("coolant temperature") && cold.contains("69.9") && cold.contains("70.0"), "{cold}");

        // 70.0 °C exactly passes, 69.9 fails.
        assert!(validate_preflight_profile(profile, 13.8, 800.0, 0.0, 70.0).is_ok());
    }

    #[test]
    fn preflight_reports_blocked_reasons_and_never_claims_verification() {
        let report = evaluate_preflight_profile(PreflightProfile::KoerStationary, 13.8, 400.0, 2.0, 69.9);
        assert!(!report.passed);
        assert!(!report.vehicle_verified);
        assert!(!report.rpm_ok && !report.speed_ok && !report.coolant_ok);
        assert_eq!(report.blocked_reasons.len(), 3, "{:?}", report.blocked_reasons);
        let json = report.to_json();
        assert_eq!(json.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(json.get("passed"), Some(&Json::Bool(false)));

        // Non-finite readings fail closed for every profile.
        for profile in PreflightProfile::ALL {
            for (v, rpm, speed, coolant) in [
                (f64::NAN, 0.0, 0.0, 70.0),
                (12.6, f64::INFINITY, 0.0, 70.0),
                (12.6, 800.0, f64::NAN, 70.0),
                (12.6, 800.0, 0.0, f64::NEG_INFINITY),
            ] {
                let report = evaluate_preflight_profile(profile, v, rpm, speed, coolant);
                assert!(!report.passed, "{profile} accepted non-finite reading");
                assert!(!report.blocked_reasons.is_empty());
                assert!(!report.vehicle_verified);
                assert!(matches!(
                    validate_preflight_profile(profile, v, rpm, speed, coolant),
                    Err(Error::Blocked(_))
                ));
            }
        }

        let report = evaluate_preflight_profile(PreflightProfile::KoeoStandard, 11.8, 0.0, 0.0, 0.0);
        assert!(report.passed && report.blocked_reasons.is_empty());
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn profile_pid_responses_validate_all_four_modes() {
        let voltage_ok = [0x41, 0x42, 0x31, 0x38]; // 12.6 V
        let rpm_running = [0x41, 0x0C, 0x0C, 0x80]; // 800 rpm
        let rpm_zero = [0x41, 0x0C, 0x00, 0x00];
        let speed_zero = [0x41, 0x0D, 0x00];
        let speed_moving = [0x41, 0x0D, 0x0A]; // 10 km/h
        let coolant_70 = [0x41, 0x05, 0x6E]; // 110 - 40 = 70 C
        let coolant_cold = [0x41, 0x05, 0x6D]; // 109 - 40 = 69 C

        let report = validate_profile_pid_responses(
            PreflightProfile::KoerStationary,
            &voltage_ok,
            &rpm_running,
            &speed_zero,
            &coolant_70,
        )
        .unwrap();
        assert!(report.passed && !report.vehicle_verified);
        assert_eq!(report.rpm, 800.0);
        assert_eq!(report.speed_kmh, 0.0);
        assert_eq!(report.coolant_c, 70.0);

        assert!(matches!(
            validate_profile_pid_responses(
                PreflightProfile::KoerStationary,
                &voltage_ok,
                &rpm_running,
                &speed_moving,
                &coolant_70
            ),
            Err(Error::Blocked(ref m)) if m.contains("vehicle speed")
        ));
        assert!(matches!(
            validate_profile_pid_responses(
                PreflightProfile::KoerStationary,
                &voltage_ok,
                &rpm_running,
                &speed_zero,
                &coolant_cold
            ),
            Err(Error::Blocked(ref m)) if m.contains("coolant temperature")
        ));
        assert!(validate_profile_pid_responses(
            PreflightProfile::KoeoHighVoltage,
            &voltage_ok,
            &rpm_zero,
            &speed_zero,
            &coolant_cold,
        )
        .is_ok());
        // Malformed PID response fails closed with a protocol error.
        assert!(validate_profile_pid_responses(
            PreflightProfile::KoeoStandard,
            &voltage_ok,
            &rpm_zero,
            &[0x41, 0x0D],
            &coolant_70,
        )
        .is_err());
    }
}
