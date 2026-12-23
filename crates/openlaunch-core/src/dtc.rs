//! Diagnostic Trouble Code (DTC) encoding, decoding and an offline description
//! lookup for common SAE J2012 / ISO 14229 codes.
//!
//! SAE J2012 / OBD-II uses 2 bytes per code (`U0158` -> `C1 58`), while UDS
//! (ISO 14229-1) uses 3 bytes: the same 2 bytes plus a Failure Type Byte (FTB)
//! such as `2F` for "signal invalid" / general failure.

use crate::transport::{Error, Result};

const DTC_DESCRIPTIONS: &[(&str, &str)] = &[
    ("P0011", "Intake camshaft position timing over-advanced or system performance (bank 1)"),
    ("P0016", "Crankshaft/camshaft position correlation (bank 1 sensor A)"),
    ("P0030", "Heated oxygen sensor heater control circuit (bank 1 sensor 1)"),
    ("P0100", "Mass or volume air flow circuit malfunction"),
    ("P0101", "Mass or volume air flow circuit range/performance"),
    ("P0102", "Mass or volume air flow circuit low input"),
    ("P0103", "Mass or volume air flow circuit high input"),
    ("P0106", "Manifold absolute pressure/barometric pressure circuit range/performance"),
    ("P0107", "Manifold absolute pressure/barometric pressure circuit low input"),
    ("P0108", "Manifold absolute pressure/barometric pressure circuit high input"),
    ("P0110", "Intake air temperature circuit malfunction"),
    ("P0112", "Intake air temperature circuit low input"),
    ("P0113", "Intake air temperature circuit high input"),
    ("P0115", "Engine coolant temperature circuit malfunction"),
    ("P0116", "Engine coolant temperature circuit range/performance"),
    ("P0117", "Engine coolant temperature circuit low input"),
    ("P0118", "Engine coolant temperature circuit high input"),
    ("P0120", "Throttle/pedal position sensor/switch A circuit malfunction"),
    ("P0121", "Throttle/pedal position sensor/switch A circuit range/performance"),
    ("P0122", "Throttle/pedal position sensor/switch A circuit low input"),
    ("P0123", "Throttle/pedal position sensor/switch A circuit high input"),
    ("P0125", "Insufficient coolant temperature for closed loop fuel control"),
    ("P0128", "Coolant thermostat (coolant temperature below regulating temperature)"),
    ("P0130", "Oxygen sensor circuit malfunction (bank 1 sensor 1)"),
    ("P0131", "Oxygen sensor circuit low voltage (bank 1 sensor 1)"),
    ("P0132", "Oxygen sensor circuit high voltage (bank 1 sensor 1)"),
    ("P0133", "Oxygen sensor circuit slow response (bank 1 sensor 1)"),
    ("P0134", "Oxygen sensor circuit no activity detected (bank 1 sensor 1)"),
    ("P0135", "Oxygen sensor heater circuit malfunction (bank 1 sensor 1)"),
    ("P0136", "Oxygen sensor circuit malfunction (bank 1 sensor 2)"),
    ("P0141", "Oxygen sensor heater circuit malfunction (bank 1 sensor 2)"),
    ("P0171", "System too lean (bank 1)"),
    ("P0172", "System too rich (bank 1)"),
    ("P0174", "System too lean (bank 2)"),
    ("P0175", "System too rich (bank 2)"),
    ("P0200", "Injector circuit malfunction"),
    ("P0201", "Injector circuit/open - cylinder 1"),
    ("P0202", "Injector circuit/open - cylinder 2"),
    ("P0203", "Injector circuit/open - cylinder 3"),
    ("P0204", "Injector circuit/open - cylinder 4"),
    ("P0230", "Fuel pump primary circuit malfunction"),
    ("P0234", "Turbocharger/supercharger overboost condition"),
    ("P0243", "Turbocharger/supercharger wastegate solenoid A"),
    ("P0299", "Turbocharger/supercharger underboost condition"),
    ("P0300", "Random or multiple cylinder misfire detected"),
    ("P0301", "Cylinder 1 misfire detected"),
    ("P0302", "Cylinder 2 misfire detected"),
    ("P0303", "Cylinder 3 misfire detected"),
    ("P0304", "Cylinder 4 misfire detected"),
    ("P0305", "Cylinder 5 misfire detected"),
    ("P0306", "Cylinder 6 misfire detected"),
    ("P0307", "Cylinder 7 misfire detected"),
    ("P0308", "Cylinder 8 misfire detected"),
    ("P0325", "Knock sensor 1 circuit malfunction (bank 1 or single sensor)"),
    ("P0335", "Crankshaft position sensor A circuit malfunction"),
    ("P0340", "Camshaft position sensor A circuit malfunction (bank 1 or single sensor)"),
    ("P0350", "Ignition coil primary/secondary circuit malfunction"),
    ("P0351", "Ignition coil A primary/secondary circuit malfunction"),
    ("P0352", "Ignition coil B primary/secondary circuit malfunction"),
    ("P0353", "Ignition coil C primary/secondary circuit malfunction"),
    ("P0354", "Ignition coil D primary/secondary circuit malfunction"),
    ("P0400", "Exhaust gas recirculation flow malfunction"),
    ("P0401", "Exhaust gas recirculation flow insufficient detected"),
    ("P0402", "Exhaust gas recirculation flow excessive detected"),
    ("P0420", "Catalyst system efficiency below threshold (bank 1)"),
    ("P0430", "Catalyst system efficiency below threshold (bank 2)"),
    ("P0440", "Evaporative emission control system malfunction"),
    ("P0441", "Evaporative emission control system incorrect purge flow"),
    ("P0442", "Evaporative emission control system leak detected (small leak)"),
    ("P0443", "Evaporative emission control system purge control valve circuit"),
    ("P0446", "Evaporative emission control system vent control circuit"),
    ("P0455", "Evaporative emission control system leak detected (large leak)"),
    ("P0456", "Evaporative emission control system leak detected (very small leak)"),
    ("P0500", "Vehicle speed sensor malfunction"),
    ("P0505", "Idle control system malfunction"),
    ("P0506", "Idle control system RPM lower than expected"),
    ("P0507", "Idle control system RPM higher than expected"),
    ("P0560", "System voltage malfunction"),
    ("P0562", "System voltage low"),
    ("P0563", "System voltage high"),
    ("P0571", "Brake switch A circuit malfunction"),
    ("P0600", "Serial communication link malfunction"),
    ("P0601", "Internal control module memory check sum error"),
    ("P0603", "Internal control module keep alive memory (KAM) error"),
    ("P0604", "Internal control module random access memory (RAM) error"),
    ("P0606", "ECM/PCM processor fault"),
    ("P0620", "Generator control circuit malfunction"),
    ("P0625", "Generator field terminal circuit low"),
    ("P0700", "Transmission control system malfunction (MIL request)"),
    ("P0705", "Transmission range sensor circuit malfunction"),
    ("P0715", "Input/turbine speed sensor A circuit malfunction"),
    ("P0720", "Output speed sensor circuit malfunction"),
    ("P0740", "Torque converter clutch circuit malfunction"),
    ("P0741", "Torque converter clutch circuit performance or stuck off"),
    ("P0750", "Shift solenoid A malfunction"),
    ("P0755", "Shift solenoid B malfunction"),
    ("P0760", "Shift solenoid C malfunction"),
    ("P0A80", "Replace hybrid battery pack"),
    ("C0035", "Left front wheel speed sensor circuit malfunction"),
    ("C0040", "Right front wheel speed sensor circuit malfunction"),
    ("C0110", "Pump motor circuit malfunction"),
    ("C1200", "Left front wheel speed sensor malfunction"),
    ("C1234", "Wheel speed sensor input signal missing"),
    ("B1000", "Electronic control unit malfunction"),
    ("U0001", "High speed CAN communication bus"),
    ("U0073", "Control module communication bus A off"),
    ("U0100", "Lost communication with ECM/PCM A"),
    ("U0101", "Lost communication with transmission control module"),
    ("U0121", "Lost communication with anti-lock brake system (ABS) control module"),
    ("U0155", "Lost communication with instrument panel cluster (IPC) control module"),
    ("U0401", "Invalid data received from ECM/PCM A"),
];

/// Human-readable description for a 5-character DTC, if known offline.
pub fn describe(code: &str) -> Option<&'static str> {
    let upper = code.to_ascii_uppercase();
    DTC_DESCRIPTIONS
        .iter()
        .find(|(c, _)| *c == upper)
        .map(|(_, d)| *d)
}

/// Description or a generic category fallback for unknown codes.
pub fn describe_or_generic(code: &str) -> &'static str {
    if let Some(d) = describe(code) {
        return d;
    }
    match code.as_bytes().first().map(|b| b.to_ascii_uppercase()) {
        Some(b'P') => "Powertrain code (manufacturer-specific or not in offline table)",
        Some(b'C') => "Chassis code (manufacturer-specific or not in offline table)",
        Some(b'B') => "Body code (manufacturer-specific or not in offline table)",
        Some(b'U') => "Network/communication code (manufacturer-specific or not in offline table)",
        _ => "Unknown DTC",
    }
}

/// Description for a UDS Failure Type Byte (FTB), for common SAE J2012 values.
pub fn failure_type_name(ftb: u8) -> &'static str {
    match ftb {
        0x00 => "No sub-type information",
        0x11 => "Circuit short to ground",
        0x12 => "Circuit short to power",
        0x13 => "Circuit open",
        0x14 => "Circuit short to ground or open",
        0x15 => "Circuit short to battery or open",
        0x16 => "Circuit voltage below threshold",
        0x17 => "Circuit voltage above threshold",
        0x1F => "Circuit intermittent",
        0x2F => "Signal invalid / general failure",
        _ => "Failure type",
    }
}

fn digit_value(b: u8) -> Result<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(Error::Protocol(format!("bad DTC digit '{}'", b as char))),
    }
}

/// Encode a 5-character DTC such as `P0301` into the 2-byte SAE J2012 /
/// OBD-II wire format (`[0x03, 0x01]`).
pub fn encode_sae(code: &str) -> Result<[u8; 2]> {
    let b = code.as_bytes();
    if b.len() != 5 {
        return Err(Error::Protocol(format!(
            "bad DTC '{code}' (expected 5 characters, e.g. P0301)"
        )));
    }
    let kind: u8 = match b[0].to_ascii_uppercase() {
        b'P' => 0,
        b'C' => 1,
        b'B' => 2,
        b'U' => 3,
        other => {
            return Err(Error::Protocol(format!(
                "bad DTC prefix '{}'",
                other as char
            )))
        }
    };
    let d0 = digit_value(b[1])?;
    if d0 > 3 {
        return Err(Error::Protocol(format!(
            "bad DTC '{code}': second character must be 0-3"
        )));
    }
    // SAE J2012 digits after the first one may be hexadecimal (e.g. P0A80,
    // P1A2B), which is why the decoder formats them as uppercase hex.
    let d1 = digit_value(b[2])?;
    let d2 = digit_value(b[3])?;
    let d3 = digit_value(b[4])?;
    Ok([(kind << 6) | (d0 << 4) | d1, (d2 << 4) | d3])
}

/// Decode the 2-byte SAE J2012 / OBD-II wire format into `P0301` style.
pub fn decode_sae(a: u8, b: u8) -> String {
    let prefix = match a >> 6 {
        0 => 'P',
        1 => 'C',
        2 => 'B',
        _ => 'U',
    };
    let d0 = (a >> 4) & 0x03;
    let d1 = a & 0x0F;
    let d2 = b >> 4;
    let d3 = b & 0x0F;
    format!("{prefix}{d0}{d1:X}{d2:X}{d3:X}")
}

/// Encode a 5-character DTC into the 3-byte ISO 14229 UDS format
/// (`[SAE hi, SAE lo, failure_type]`).
pub fn encode_uds(code: &str, failure_type: u8) -> Result<[u8; 3]> {
    let [a, b] = encode_sae(code)?;
    Ok([a, b, failure_type])
}

/// Decode the 3-byte ISO 14229 UDS DTC record into its 5-character code.
pub fn decode_uds(bytes: &[u8]) -> Result<String> {
    if bytes.len() < 3 {
        return Err(Error::Protocol("bad UDS DTC record length".into()));
    }
    Ok(decode_sae(bytes[0], bytes[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sae_roundtrip() {
        assert_eq!(encode_sae("P0301").unwrap(), [0x03, 0x01]);
        assert_eq!(encode_sae("P0420").unwrap(), [0x04, 0x20]);
        assert_eq!(encode_sae("U0158").unwrap(), [0xC1, 0x58]);
        assert_eq!(decode_sae(0x03, 0x01), "P0301");
        assert_eq!(decode_sae(0xC1, 0x58), "U0158");
        for code in ["P0301", "C1234", "B1000", "U0100", "P0A80", "C0035"] {
            let [a, b] = encode_sae(code).unwrap();
            assert_eq!(decode_sae(a, b), code);
        }
    }

    #[test]
    fn uds_roundtrip_with_failure_type() {
        let raw = encode_uds("P0301", 0x2F).unwrap();
        assert_eq!(raw, [0x03, 0x01, 0x2F]);
        assert_eq!(decode_uds(&raw).unwrap(), "P0301");
        assert_eq!(failure_type_name(0x2F), "Signal invalid / general failure");
    }

    #[test]
    fn rejects_malformed_codes() {
        assert!(encode_sae("P301").is_err());
        assert!(encode_sae("X0301").is_err());
        assert!(encode_sae("P4301").is_err());
        assert!(encode_sae("P0G01").is_err());
        assert!(decode_uds(&[0x03, 0x01]).is_err());
    }

    #[test]
    fn descriptions_cover_common_and_brand_codes() {
        assert!(describe("P0301").unwrap().contains("Cylinder 1 misfire"));
        assert!(describe("C1234").unwrap().contains("Wheel speed"));
        assert!(describe("p0420").unwrap().contains("Catalyst"));
        assert!(describe("P9999").is_none());
        assert!(describe_or_generic("P9999").contains("Powertrain"));
    }
}
