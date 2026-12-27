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
use crate::transport::{Error, Result, Transport};
use crate::transport::SafetyMode;
use crate::uds::UdsClient;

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
    "RealWrite allows explicit backup-guarded 0x2E writes, 0x27 SecurityAccess, and guarded 0x2F/0x31 via PreflightProfile + IoControlGuard (other write/control services blocked) and requires >= 11.8 V battery voltage and 0 RPM (KOEO), checked via OBD-II Mode 01 PID 0x42/0x0C; vehicle_verified=false"
}

// ---------------------------------------------------------------------------
// WP28 write-preflight profiles (minimal core equivalent; Track 1 may extend)
// ---------------------------------------------------------------------------

/// Workshop precondition profile for an active routine/actuator write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreflightProfile {
    /// Key-on, engine-off: RPM == 0 and battery voltage >= 11.8 V.
    KoeoStandard,
    /// Key-on, engine-off with a charger: RPM == 0 and voltage >= 12.5 V
    /// (EPB service mode / long coding / PROXI write).
    KoeoHighVoltage,
    /// Key-on, engine-running, stationary: RPM > 400, speed == 0 km/h and
    /// coolant >= 70 C (DPF forced regeneration, injector cut-out tests).
    KoerStationary,
}

impl PreflightProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            PreflightProfile::KoeoStandard => "koeo-standard",
            PreflightProfile::KoeoHighVoltage => "koeo-high-voltage",
            PreflightProfile::KoerStationary => "koer-stationary",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "koeo" | "koeo-standard" | "standard" => Some(PreflightProfile::KoeoStandard),
            "koeo-high-voltage" | "high-voltage" | "epb" | "charger" => {
                Some(PreflightProfile::KoeoHighVoltage)
            }
            "koer" | "koer-stationary" | "stationary" => {
                Some(PreflightProfile::KoerStationary)
            }
            _ => None,
        }
    }

    pub fn min_voltage_v(self) -> f64 {
        match self {
            PreflightProfile::KoeoStandard => 11.8,
            PreflightProfile::KoeoHighVoltage => 12.5,
            PreflightProfile::KoerStationary => 11.8,
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            PreflightProfile::KoeoStandard => {
                "KOEO: RPM == 0, battery voltage >= 11.8 V, vehicle stationary"
            }
            PreflightProfile::KoeoHighVoltage => {
                "KOEO + charger: RPM == 0, battery voltage >= 12.5 V, vehicle stationary"
            }
            PreflightProfile::KoerStationary => {
                "KOER stationary: RPM > 400, vehicle speed == 0 km/h, coolant >= 70 C; park outdoors"
            }
        }
    }
}

/// Report of a profile-specific RealWrite preflight.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfilePreflight {
    pub profile: PreflightProfile,
    pub request_id: u32,
    pub voltage_v: f64,
    pub rpm: f64,
    pub speed_kmh: Option<f64>,
    pub coolant_c: Option<f64>,
    /// Always `false`: software preflight is never a vehicle-verified claim.
    pub vehicle_verified: bool,
}

impl ProfilePreflight {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("profile".into(), Json::String(self.profile.as_str().into())),
            (
                "request_id".into(),
                Json::String(format!("0x{:X}", self.request_id)),
            ),
            ("voltage_v".into(), Json::Number(self.voltage_v)),
            ("rpm".into(), Json::Number(self.rpm)),
            (
                "speed_kmh".into(),
                self.speed_kmh.map_or(Json::Null, Json::Number),
            ),
            (
                "coolant_c".into(),
                self.coolant_c.map_or(Json::Null, Json::Number),
            ),
            ("passed".into(), Json::Bool(true)),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

/// Validate raw readings against a [`PreflightProfile`].
pub fn validate_preflight_profile(
    profile: PreflightProfile,
    voltage_v: f64,
    rpm: f64,
    speed_kmh: Option<f64>,
    coolant_c: Option<f64>,
    request_id: u32,
) -> Result<ProfilePreflight> {
    if !voltage_v.is_finite() || !rpm.is_finite() {
        return Err(Error::Blocked(
            "RealWrite profile preflight refused: non-finite battery/RPM reading".into(),
        ));
    }
    let mut reasons: Vec<String> = Vec::new();
    if voltage_v < profile.min_voltage_v() {
        reasons.push(format!(
            "battery voltage {voltage_v:.2} V < {:.1} V ({})",
            profile.min_voltage_v(),
            profile.as_str()
        ));
    }
    match profile {
        PreflightProfile::KoeoStandard | PreflightProfile::KoeoHighVoltage => {
            if rpm != 0.0 {
                reasons.push(format!(
                    "engine speed {rpm:.0} RPM != 0 RPM (KOEO required for {})",
                    profile.as_str()
                ));
            }
            if let Some(speed) = speed_kmh {
                if speed.is_finite() && speed != 0.0 {
                    reasons.push(format!("vehicle speed {speed:.1} km/h != 0 km/h"));
                }
            }
        }
        PreflightProfile::KoerStationary => {
            if rpm <= 400.0 {
                reasons.push(format!(
                    "engine speed {rpm:.0} RPM <= 400 RPM (KOER stationary required for {})",
                    profile.as_str()
                ));
            }
            match speed_kmh {
                Some(speed) if speed.is_finite() && speed == 0.0 => {}
                Some(speed) => reasons.push(format!(
                    "vehicle speed {speed:.1} km/h != 0 km/h (stationary required)"
                )),
                None => reasons.push("vehicle speed could not be read (PID 0x0D)".into()),
            }
            match coolant_c {
                Some(temp) if temp.is_finite() && temp >= 70.0 => {}
                Some(temp) => reasons.push(format!(
                    "coolant temperature {temp:.1} C < 70 C (PID 0x05)"
                )),
                None => reasons.push("coolant temperature could not be read (PID 0x05)".into()),
            }
        }
    }
    if !reasons.is_empty() {
        return Err(Error::Blocked(format!(
            "RealWrite profile preflight refused: {}",
            reasons.join("; ")
        )));
    }
    Ok(ProfilePreflight {
        profile,
        request_id,
        voltage_v,
        rpm,
        speed_kmh,
        coolant_c,
        vehicle_verified: false,
    })
}

fn read_pid_value<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    pid: u8,
) -> Result<f64> {
    let data = client.request(request_id, &[0x01, pid])?;
    decode_pid_response(pid, &data)
}

/// Read the OBD-II readings needed for `profile` and validate them. Only
/// callable in [`SafetyMode::RealWrite`]; any read failure or threshold
/// violation returns [`Error::Blocked`] before a routine/actuator frame can
/// be sent.
pub fn enforce_profile_preflight<T: Transport>(
    client: &mut UdsClient<T>,
    profile: PreflightProfile,
    preferred_request_id: u32,
) -> Result<ProfilePreflight> {
    if client.mode() != SafetyMode::RealWrite {
        return Err(Error::Blocked(format!(
            "profile preflight only applies to RealWrite mode (current mode {:?})",
            client.mode()
        )));
    }
    let mut candidates: Vec<u32> = vec![preferred_request_id];
    for id in PREFLIGHT_REQUEST_IDS {
        if !candidates.contains(id) {
            candidates.push(*id);
        }
    }
    let mut errors: Vec<String> = Vec::new();
    for request_id in candidates {
        let voltage = match read_pid_value(client, request_id, BATTERY_VOLTAGE_PID) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("0x{request_id:X} PID 0x42: {err}"));
                continue;
            }
        };
        let rpm = match read_pid_value(client, request_id, ENGINE_RPM_PID) {
            Ok(v) => v,
            Err(err) => {
                errors.push(format!("0x{request_id:X} PID 0x0C: {err}"));
                continue;
            }
        };
        let (speed, coolant) = match profile {
            PreflightProfile::KoerStationary => {
                let speed = read_pid_value(client, request_id, 0x0D).ok();
                let coolant = read_pid_value(client, request_id, 0x05).ok();
                (speed, coolant)
            }
            PreflightProfile::KoeoStandard | PreflightProfile::KoeoHighVoltage => (None, None),
        };
        let report =
            validate_preflight_profile(profile, voltage, rpm, speed, coolant, request_id)?;
        client.mark_profile_preflight_passed();
        return Ok(report);
    }
    Err(Error::Blocked(format!(
        "RealWrite profile preflight refused: could not read OBD-II PIDs for {} ({})",
        profile.as_str(),
        errors.join("; ")
    )))
}

/// Whether a UDS service id triggers the RealWrite battery/RPM preflight.
/// With unbacked write/control services blocked by the RealWrite gate, only
/// `0x27` SecurityAccess and backup-guarded `0x2E` writes require it; reads,
/// DTC clearing and session control do not (clear has its own DTC backup gate).
pub fn service_requires_preflight(mode: SafetyMode, sid: u8) -> bool {
    mode == SafetyMode::RealWrite && matches!(sid, 0x27 | 0x2E)
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::isotp::{decode_single_frame, encode_frames};
    use crate::transport::Frame;
    use std::collections::VecDeque;

    /// Scripted UDS/OBD transport for profile-preflight and gated-write unit
    /// tests. Answers Mode 01 PIDs, session, SecurityAccess, RoutineControl
    /// (0x31) and IOControl (0x2F) deterministically while recording every
    /// decoded TX payload.
    pub struct ScriptedProfileTransport {
        pub request_id: u32,
        pub response_id: u32,
        pub voltage_mv: u16,
        /// Raw PID 0x0C value (RPM * 4).
        pub rpm_raw: u16,
        pub speed_kmh: u8,
        /// Raw PID 0x05 coolant byte (deg C + 40).
        pub coolant_raw: u8,
        pub sent: Vec<Vec<u8>>,
        queue: VecDeque<Frame>,
    }

    impl ScriptedProfileTransport {
        pub fn new(request_id: u32, response_id: u32) -> Self {
            ScriptedProfileTransport {
                request_id,
                response_id,
                voltage_mv: 12_600,
                rpm_raw: 0,
                speed_kmh: 0,
                coolant_raw: 140, // 100 C
                sent: Vec::new(),
                queue: VecDeque::new(),
            }
        }

        pub fn set_rpm(&mut self, rpm: f64) {
            self.rpm_raw = (rpm * 4.0).round() as u16;
        }

        pub fn set_voltage(&mut self, volts: f64) {
            self.voltage_mv = (volts * 1000.0).round() as u16;
        }

        pub fn set_coolant_c(&mut self, celsius: f64) {
            self.coolant_raw = ((celsius + 40.0).round().clamp(0.0, 255.0)) as u8;
        }
    }

    impl Transport for ScriptedProfileTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            if frame.id != self.request_id {
                return Ok(());
            }
            let Ok(payload) = decode_single_frame(&frame.data) else {
                return Ok(());
            };
            self.sent.push(payload.clone());
            let response: Vec<u8> = match payload.as_slice() {
                [0x01, 0x42] => {
                    let [hi, lo] = self.voltage_mv.to_be_bytes();
                    vec![0x41, 0x42, hi, lo]
                }
                [0x01, 0x0C] => {
                    let [hi, lo] = self.rpm_raw.to_be_bytes();
                    vec![0x41, 0x0C, hi, lo]
                }
                [0x01, 0x0D] => vec![0x41, 0x0D, self.speed_kmh],
                [0x01, 0x05] => vec![0x41, 0x05, self.coolant_raw],
                [0x10, sub] => vec![0x50, *sub],
                [0x27, 0x01] => vec![0x67, 0x01, 0x12, 0x34, 0x56, 0x78],
                [0x27, 0x02, ..] => vec![0x67, 0x02],
                [0x3E, 0x00] => vec![0x7E, 0x00],
                [0x31, sub, hi, lo, ..] => {
                    let status = if *sub == 0x02 { 0x02 } else { 0x01 };
                    vec![0x71, *sub, *hi, *lo, status]
                }
                [0x2F, hi, lo, control, rest @ ..] => {
                    let mut r = vec![0x6F, *hi, *lo, *control];
                    if *control != 0x00 {
                        r.extend_from_slice(rest);
                    }
                    r
                }
                _ => vec![0x7F, payload.first().copied().unwrap_or(0), 0x11],
            };
            if let Ok(frames) = encode_frames(&response) {
                for bytes in frames {
                    self.queue.push_back(Frame::for_id(self.response_id, bytes));
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp28_preflight_profiles_validate_boundaries() {
        assert!(validate_preflight_profile(
            PreflightProfile::KoeoStandard,
            11.8,
            0.0,
            None,
            None,
            0x7E0
        )
        .is_ok());
        let low = validate_preflight_profile(
            PreflightProfile::KoeoStandard,
            11.7,
            0.0,
            None,
            None,
            0x7E0,
        )
        .unwrap_err();
        assert!(matches!(low, Error::Blocked(ref m) if m.contains("11.8")));
        let running = validate_preflight_profile(
            PreflightProfile::KoeoStandard,
            12.6,
            780.0,
            None,
            None,
            0x7E0,
        )
        .unwrap_err();
        assert!(matches!(running, Error::Blocked(ref m) if m.contains("KOEO")));

        assert!(validate_preflight_profile(
            PreflightProfile::KoeoHighVoltage,
            12.5,
            0.0,
            Some(0.0),
            None,
            0x7E0,
        )
        .is_ok());
        assert!(validate_preflight_profile(
            PreflightProfile::KoeoHighVoltage,
            12.4,
            0.0,
            None,
            None,
            0x7E0,
        )
        .is_err());

        assert!(validate_preflight_profile(
            PreflightProfile::KoerStationary,
            12.6,
            700.0,
            Some(0.0),
            Some(80.0),
            0x7E0,
        )
        .is_ok());
        assert!(validate_preflight_profile(
            PreflightProfile::KoerStationary,
            12.6,
            400.0,
            Some(0.0),
            Some(80.0),
            0x7E0,
        )
        .is_err());
        assert!(validate_preflight_profile(
            PreflightProfile::KoerStationary,
            12.6,
            700.0,
            Some(5.0),
            Some(80.0),
            0x7E0,
        )
        .is_err());
        assert!(validate_preflight_profile(
            PreflightProfile::KoerStationary,
            12.6,
            700.0,
            Some(0.0),
            Some(69.0),
            0x7E0,
        )
        .is_err());
        assert_eq!(
            PreflightProfile::parse("koeo-high-voltage"),
            Some(PreflightProfile::KoeoHighVoltage)
        );
        assert_eq!(PreflightProfile::parse("nope"), None);
    }

    #[test]
    fn enforce_profile_preflight_reads_obd_pids_only_in_real_write() {
        use super::test_support::ScriptedProfileTransport;
        let mut transport = ScriptedProfileTransport::new(0x7E0, 0x7E8);
        transport.set_voltage(12.6);
        transport.set_rpm(0.0);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
        let report = enforce_profile_preflight(
            &mut client,
            PreflightProfile::KoeoStandard,
            0x7E0,
        )
        .unwrap();
        assert!((report.voltage_v - 12.6).abs() < 1e-9);
        assert!((report.rpm - 0.0).abs() < 1e-9);
        assert!(!report.vehicle_verified);
        drop(client);
        assert_eq!(
            transport.sent,
            vec![vec![0x01, 0x42], vec![0x01, 0x0C]]
        );

        let mut transport = ScriptedProfileTransport::new(0x7E0, 0x7E8);
        transport.set_voltage(13.0);
        transport.set_rpm(800.0);
        transport.set_coolant_c(85.0);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
        let report = enforce_profile_preflight(
            &mut client,
            PreflightProfile::KoerStationary,
            0x7E0,
        )
        .unwrap();
        assert!((report.rpm - 800.0).abs() < 1e-9);
        assert_eq!(report.speed_kmh, Some(0.0));
        assert_eq!(report.coolant_c, Some(85.0));

        // RealReadOnly never sends any PID frame.
        let mut transport = ScriptedProfileTransport::new(0x7E0, 0x7E8);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert!(matches!(
            enforce_profile_preflight(&mut client, PreflightProfile::KoeoStandard, 0x7E0),
            Err(Error::Blocked(_))
        ));
        drop(client);
        assert!(transport.sent.is_empty());
    }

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
