//! Generic SAE J1979 / EOBD-II diagnostics (Modes 01, 02, 03, 04, 07, 09, 0A).
//!
//! Built on the same ISO-TP transport as UDS: requests normally go to the
//! functional OBD id `0x7DF`, and responses arrive from the ECU's physical
//! response id (typically `0x7E8`). The [`SafetyMode`] gate of the underlying
//! UDS client applies before any frame is sent: in `RealReadOnly` mode all
//! read-class OBD modes are allowed and Mode 04 (clear DTCs) is blocked.

use crate::dtc;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;

/// Functional OBD-II request CAN id (11-bit).
pub const OBD_FUNCTIONAL_ID: u32 = 0x7DF;

/// Standard OBD-II / EOBD PIDs with a scalar or compound value we can decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PidMeta {
    pub pid: u8,
    pub name: &'static str,
    pub unit: &'static str,
    pub bytes: usize,
}

/// One decoded Mode 01 / Mode 02 PID reading.
#[derive(Clone, Debug, PartialEq)]
pub struct PidReading {
    pub pid: u8,
    pub name: &'static str,
    pub unit: &'static str,
    /// Numeric value for scalar PIDs; `None` for bitfields/enumerations/multi-field readings.
    pub value: Option<f64>,
    /// Human-readable formatted value (always populated).
    pub text: String,
    pub raw: Vec<u8>,
}

/// One readiness monitor from PID 01 / PID 41.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorReadiness {
    pub name: &'static str,
    pub supported: bool,
    /// For completeness bits, 0 means complete in SAE J1979; normalised here.
    pub complete: bool,
}

/// Decoded Service 01 PID 01 (or PID 41) monitor status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorStatus {
    pub mil_on: bool,
    pub dtc_count: u8,
    /// `true` for compression ignition (diesel), `false` for spark ignition.
    pub compression_ignition: bool,
    pub monitors: Vec<MonitorReadiness>,
}

impl MonitorStatus {
    /// True when every supported monitor is complete.
    pub fn readiness_complete(&self) -> bool {
        self.monitors.iter().all(|m| !m.supported || m.complete)
    }
}

/// One Mode $06 on-board monitor test result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode06Result {
    pub test_id: u8,
    pub component_id: u8,
    /// Minimum permitted test value (limit bytes are sign-magnitude /256).
    pub min: f64,
    /// Maximum permitted test value.
    pub max: f64,
    /// Measured test value (sign-magnitude word /256).
    pub value: f64,
}

/// Decode a Mode $06 limit byte (sign-magnitude, scaled by 1/256).
pub fn decode_mode06_limit(byte: u8) -> f64 {
    let mag = (byte & 0x7F) as f64 / 256.0;
    if byte & 0x80 != 0 {
        -mag
    } else {
        mag
    }
}

/// Encode a Mode $06 limit byte (clamped to ±127/256).
pub fn encode_mode06_limit(value: f64) -> u8 {
    let mag = (value.abs() * 256.0).round().min(127.0) as u8;
    if value < 0.0 && mag > 0 {
        mag | 0x80
    } else {
        mag
    }
}

/// Decode a Mode $06 test-value word (sign-magnitude, scaled by 1/256).
pub fn decode_mode06_value(bytes: &[u8; 2]) -> f64 {
    let mag = (((bytes[0] & 0x7F) as u16) << 8 | bytes[1] as u16) as f64 / 256.0;
    if bytes[0] & 0x80 != 0 {
        -mag
    } else {
        mag
    }
}

/// Encode a Mode $06 test-value word (clamped to ±32767/256).
pub fn encode_mode06_value(value: f64) -> [u8; 2] {
    let mag = (value.abs() * 256.0).round().min(32767.0) as u16;
    let hi = ((mag >> 8) as u8) & 0x7F;
    let sign = if value < 0.0 && mag > 0 { 0x80 } else { 0 };
    [sign | hi, (mag & 0xFF) as u8]
}

/// Freeze-frame snapshot (Mode 02) with the triggering DTC and available PIDs.
#[derive(Clone, Debug, PartialEq)]
pub struct FreezeFrame {
    pub dtc: String,
    pub pids: Vec<PidReading>,
}

/// Vehicle information from Mode 09.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VehicleInfo {
    pub vin: String,
    pub calibration_ids: Vec<String>,
    pub cvns: Vec<[u8; 4]>,
    pub ecu_name: String,
}

/// Common freeze-frame PIDs requested by [`ObdClient::read_freeze_frame`].
pub const FREEZE_FRAME_PIDS: &[u8] = &[
    0x04, 0x05, 0x0B, 0x0C, 0x0D, 0x0F, 0x10, 0x11, 0x42, 0x46,
];

// ---------------------------------------------------------------------------
// PID metadata
// ---------------------------------------------------------------------------

const PID_TABLE: &[PidMeta] = &[
    PidMeta { pid: 0x00, name: "PIDs supported [01-20]", unit: "", bytes: 4 },
    PidMeta { pid: 0x01, name: "Monitor status since DTCs cleared", unit: "", bytes: 4 },
    PidMeta { pid: 0x02, name: "Freeze frame DTC", unit: "", bytes: 2 },
    PidMeta { pid: 0x03, name: "Fuel system status", unit: "", bytes: 2 },
    PidMeta { pid: 0x04, name: "Calculated engine load", unit: "%", bytes: 1 },
    PidMeta { pid: 0x05, name: "Engine coolant temperature", unit: "°C", bytes: 1 },
    PidMeta { pid: 0x06, name: "Short term fuel trim - Bank 1", unit: "%", bytes: 1 },
    PidMeta { pid: 0x07, name: "Long term fuel trim - Bank 1", unit: "%", bytes: 1 },
    PidMeta { pid: 0x08, name: "Short term fuel trim - Bank 2", unit: "%", bytes: 1 },
    PidMeta { pid: 0x09, name: "Long term fuel trim - Bank 2", unit: "%", bytes: 1 },
    PidMeta { pid: 0x0A, name: "Fuel pressure (gauge)", unit: "kPa", bytes: 1 },
    PidMeta { pid: 0x0B, name: "Intake manifold absolute pressure", unit: "kPa", bytes: 1 },
    PidMeta { pid: 0x0C, name: "Engine speed", unit: "rpm", bytes: 2 },
    PidMeta { pid: 0x0D, name: "Vehicle speed", unit: "km/h", bytes: 1 },
    PidMeta { pid: 0x0E, name: "Timing advance", unit: "° BTDC", bytes: 1 },
    PidMeta { pid: 0x0F, name: "Intake air temperature", unit: "°C", bytes: 1 },
    PidMeta { pid: 0x10, name: "Mass air flow rate", unit: "g/s", bytes: 2 },
    PidMeta { pid: 0x11, name: "Throttle position", unit: "%", bytes: 1 },
    PidMeta { pid: 0x12, name: "Commanded secondary air status", unit: "", bytes: 1 },
    PidMeta { pid: 0x13, name: "Oxygen sensors present (2 banks)", unit: "", bytes: 1 },
    PidMeta { pid: 0x14, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x15, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x16, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x17, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x18, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x19, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x1A, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x1B, name: "Oxygen sensor (voltage / fuel trim)", unit: "", bytes: 2 },
    PidMeta { pid: 0x1C, name: "OBD standard", unit: "", bytes: 1 },
    PidMeta { pid: 0x1D, name: "Oxygen sensors present (4 banks)", unit: "", bytes: 1 },
    PidMeta { pid: 0x1E, name: "Auxiliary input status", unit: "", bytes: 1 },
    PidMeta { pid: 0x1F, name: "Run time since engine start", unit: "s", bytes: 2 },
    PidMeta { pid: 0x20, name: "PIDs supported [21-40]", unit: "", bytes: 4 },
    PidMeta { pid: 0x21, name: "Distance traveled with MIL on", unit: "km", bytes: 2 },
    PidMeta { pid: 0x22, name: "Fuel rail pressure (relative)", unit: "kPa", bytes: 2 },
    PidMeta { pid: 0x23, name: "Fuel rail gauge pressure", unit: "kPa", bytes: 2 },
    PidMeta { pid: 0x24, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x25, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x26, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x27, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x28, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x29, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x2A, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x2B, name: "Oxygen sensor (lambda / voltage)", unit: "", bytes: 4 },
    PidMeta { pid: 0x2C, name: "Commanded EGR", unit: "%", bytes: 1 },
    PidMeta { pid: 0x2D, name: "EGR error", unit: "%", bytes: 1 },
    PidMeta { pid: 0x2E, name: "Commanded evaporative purge", unit: "%", bytes: 1 },
    PidMeta { pid: 0x2F, name: "Fuel tank level", unit: "%", bytes: 1 },
    PidMeta { pid: 0x30, name: "Warm-ups since codes cleared", unit: "", bytes: 1 },
    PidMeta { pid: 0x31, name: "Distance traveled since codes cleared", unit: "km", bytes: 2 },
    PidMeta { pid: 0x32, name: "Evaporative system vapor pressure", unit: "Pa", bytes: 2 },
    PidMeta { pid: 0x33, name: "Absolute barometric pressure", unit: "kPa", bytes: 1 },
    PidMeta { pid: 0x34, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x35, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x36, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x37, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x38, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x39, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x3A, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x3B, name: "Oxygen sensor (lambda / current)", unit: "", bytes: 4 },
    PidMeta { pid: 0x3C, name: "Catalyst temperature - Bank 1 Sensor 1", unit: "°C", bytes: 2 },
    PidMeta { pid: 0x3D, name: "Catalyst temperature - Bank 2 Sensor 1", unit: "°C", bytes: 2 },
    PidMeta { pid: 0x3E, name: "Catalyst temperature - Bank 1 Sensor 2", unit: "°C", bytes: 2 },
    PidMeta { pid: 0x3F, name: "Catalyst temperature - Bank 2 Sensor 2", unit: "°C", bytes: 2 },
    PidMeta { pid: 0x40, name: "PIDs supported [41-60]", unit: "", bytes: 4 },
    PidMeta { pid: 0x41, name: "Monitor status this drive cycle", unit: "", bytes: 4 },
    PidMeta { pid: 0x42, name: "Control module voltage", unit: "V", bytes: 2 },
    PidMeta { pid: 0x43, name: "Absolute load value", unit: "%", bytes: 2 },
    PidMeta { pid: 0x44, name: "Commanded air-fuel equivalence ratio", unit: "λ", bytes: 2 },
    PidMeta { pid: 0x45, name: "Relative throttle position", unit: "%", bytes: 1 },
    PidMeta { pid: 0x46, name: "Ambient air temperature", unit: "°C", bytes: 1 },
    PidMeta { pid: 0x47, name: "Absolute throttle position B", unit: "%", bytes: 1 },
    PidMeta { pid: 0x48, name: "Absolute throttle position C", unit: "%", bytes: 1 },
    PidMeta { pid: 0x49, name: "Accelerator pedal position D", unit: "%", bytes: 1 },
    PidMeta { pid: 0x4A, name: "Accelerator pedal position E", unit: "%", bytes: 1 },
    PidMeta { pid: 0x4B, name: "Accelerator pedal position F", unit: "%", bytes: 1 },
    PidMeta { pid: 0x4C, name: "Commanded throttle actuator", unit: "%", bytes: 1 },
    PidMeta { pid: 0x4D, name: "Time run with MIL on", unit: "min", bytes: 2 },
    PidMeta { pid: 0x4E, name: "Time since trouble codes cleared", unit: "min", bytes: 2 },
    PidMeta { pid: 0x4F, name: "Maximum values (lambda, O2 voltage, O2 current, MAP)", unit: "", bytes: 4 },
    PidMeta { pid: 0x50, name: "Maximum MAF air flow rate", unit: "g/s", bytes: 4 },
    PidMeta { pid: 0x51, name: "Fuel type", unit: "", bytes: 1 },
    PidMeta { pid: 0x52, name: "Ethanol fuel percentage", unit: "%", bytes: 1 },
    PidMeta { pid: 0x53, name: "Absolute evaporative system vapor pressure", unit: "kPa", bytes: 2 },
    PidMeta { pid: 0x54, name: "Evaporative system vapor pressure", unit: "Pa", bytes: 2 },
    PidMeta { pid: 0x59, name: "Fuel rail absolute pressure", unit: "kPa", bytes: 2 },
    PidMeta { pid: 0x5A, name: "Relative accelerator pedal position", unit: "%", bytes: 1 },
    PidMeta { pid: 0x5B, name: "Hybrid battery pack remaining life", unit: "%", bytes: 1 },
    PidMeta { pid: 0x5C, name: "Engine oil temperature", unit: "°C", bytes: 1 },
    PidMeta { pid: 0x5D, name: "Fuel injection timing", unit: "°", bytes: 2 },
    PidMeta { pid: 0x5E, name: "Engine fuel rate", unit: "L/h", bytes: 2 },
    PidMeta { pid: 0x5F, name: "Emission requirements", unit: "", bytes: 1 },
    PidMeta { pid: 0x61, name: "Driver's demand engine percent torque", unit: "%", bytes: 1 },
    PidMeta { pid: 0x62, name: "Actual engine percent torque", unit: "%", bytes: 1 },
    PidMeta { pid: 0x63, name: "Engine reference torque", unit: "Nm", bytes: 2 },
];

/// Look up metadata for a standard OBD-II PID.
pub fn pid_meta(pid: u8) -> Option<&'static PidMeta> {
    PID_TABLE.iter().find(|m| m.pid == pid)
}

// ---------------------------------------------------------------------------
// Decoding helpers
// ---------------------------------------------------------------------------

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_string()
    } else {
        s.to_string()
    }
}

fn pad_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn fuel_system_name(v: u8) -> &'static str {
    match v {
        0 => "Off",
        1 => "Open loop (engine cold)",
        2 => "Closed loop (O2 feedback)",
        4 => "Open loop (load/decel)",
        8 => "Open loop (system failure)",
        16 => "Closed loop (feedback fault)",
        _ => "Invalid/reserved",
    }
}

fn secondary_air_name(v: u8) -> &'static str {
    match v {
        1 => "Upstream",
        2 => "Downstream of catalytic converter",
        4 => "From atmosphere / off",
        8 => "Pump commanded on for diagnostics",
        _ => "Invalid/reserved",
    }
}

fn obd_standard_name(v: u8) -> &'static str {
    match v {
        1 => "OBD-II (CARB)",
        2 => "OBD (EPA)",
        3 => "OBD and OBD-II",
        4 => "OBD-I",
        5 => "Not OBD compliant",
        6 => "EOBD (Europe)",
        7 => "EOBD and OBD-II",
        8 => "EOBD and OBD",
        9 => "EOBD, OBD and OBD-II",
        10 => "JOBD (Japan)",
        11 => "JOBD and OBD-II",
        12 => "JOBD and EOBD",
        13 => "JOBD, EOBD and OBD-II",
        17 => "Engine Manufacturer Diagnostics (EMD)",
        18 => "Engine Manufacturer Diagnostics Enhanced (EMD+)",
        20 => "Heavy Duty OBD (HD OBD)",
        21 => "World Wide Harmonized OBD (WWH OBD)",
        23 => "Heavy Duty EOBD Stage I",
        24 => "Heavy Duty EOBD Stage I with NOx control",
        25 => "Heavy Duty EOBD Stage II",
        26 => "Heavy Duty EOBD Stage II with NOx control",
        33 => "Heavy Duty EOBD Stage VI (HD EOBD-IV)",
        _ => "Other/reserved",
    }
}

fn fuel_type_name(v: u8) -> &'static str {
    match v {
        0 => "Not available",
        1 => "Gasoline",
        2 => "Methanol",
        3 => "Ethanol",
        4 => "Diesel",
        5 => "LPG",
        6 => "CNG",
        7 => "Propane",
        8 => "Electric",
        9 => "Bifuel running gasoline",
        10 => "Bifuel running methanol",
        11 => "Bifuel running ethanol",
        12 => "Bifuel running LPG",
        13 => "Bifuel running CNG",
        14 => "Bifuel running propane",
        15 => "Bifuel running electricity",
        16 => "Bifuel electric + combustion",
        17 => "Hybrid gasoline",
        18 => "Hybrid ethanol",
        19 => "Hybrid diesel",
        20 => "Hybrid electric",
        21 => "Hybrid electric + combustion",
        22 => "Hybrid regenerative",
        23 => "Bifuel running diesel",
        _ => "Reserved",
    }
}

fn o2_present_text(v: u8) -> String {
    let mut present = Vec::new();
    const NAMES: [&str; 8] = [
        "Bank 1 Sensor 1",
        "Bank 1 Sensor 2",
        "Bank 1 Sensor 3",
        "Bank 1 Sensor 4",
        "Bank 2 Sensor 1",
        "Bank 2 Sensor 2",
        "Bank 2 Sensor 3",
        "Bank 2 Sensor 4",
    ];
    for (bit, name) in NAMES.iter().enumerate() {
        if v & (1 << bit) != 0 {
            present.push(*name);
        }
    }
    if present.is_empty() {
        "None".to_string()
    } else {
        present.join(", ")
    }
}

fn o2_present_4bank_text(v: u8) -> String {
    const NAMES: [&str; 8] = [
        "Bank 1 Sensor 1",
        "Bank 1 Sensor 2",
        "Bank 2 Sensor 1",
        "Bank 2 Sensor 2",
        "Bank 3 Sensor 1",
        "Bank 3 Sensor 2",
        "Bank 4 Sensor 1",
        "Bank 4 Sensor 2",
    ];
    let mut present = Vec::new();
    for (bit, name) in NAMES.iter().enumerate() {
        if v & (1 << bit) != 0 {
            present.push(*name);
        }
    }
    if present.is_empty() {
        "None".to_string()
    } else {
        present.join(", ")
    }
}

/// Parse the 4-byte supported-PID bitmap returned for base PIDs 0x00, 0x20,
/// 0x40... Bits are `[A7..D0] == [PID base+1 .. base+0x20]`.
pub fn parse_supported_bitmap(base: u8, data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 4 {
        return Err(Error::Protocol(format!(
            "supported PID bitmap for base 0x{base:02X} needs 4 bytes, got {}",
            data.len()
        )));
    }
    let mut out = Vec::new();
    for i in 0..32u16 {
        if data[(i / 8) as usize] & (0x80 >> (i % 8)) != 0 {
            let pid = base as u16 + 1 + i;
            if pid <= 0xFF {
                out.push(pid as u8);
            }
        }
    }
    Ok(out)
}

fn supported_text(base: u8, data: &[u8]) -> String {
    match parse_supported_bitmap(base, data) {
        Ok(pids) => {
            if pids.is_empty() {
                "None".into()
            } else {
                pids.iter()
                    .map(|p| format!("0x{p:02X}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        Err(_) => pad_hex(data),
    }
}

/// Decode PID 01 / PID 41 monitor status bytes.
pub fn decode_monitor_status(data: &[u8]) -> Result<MonitorStatus> {
    if data.len() < 4 {
        return Err(Error::Protocol(format!(
            "monitor status needs 4 bytes, got {}",
            data.len()
        )));
    }
    let a = data[0];
    let b = data[1];
    let c = data[2];
    let d = data[3];
    let compression_ignition = b & 0x08 != 0;
    let mut monitors = Vec::new();
    for (bit, name) in [(0u8, "Misfire"), (1, "Fuel system"), (2, "Components")] {
        monitors.push(MonitorReadiness {
            name,
            supported: b & (1 << bit) != 0,
            complete: b & (1 << (bit + 4)) == 0,
        });
    }
    const SPARK: [(u8, &str); 8] = [
        (0, "Catalyst"),
        (1, "Heated catalyst"),
        (2, "Evaporative system"),
        (3, "Secondary air system"),
        (4, "Gasoline particulate filter"),
        (5, "Oxygen sensor"),
        (6, "Oxygen sensor heater"),
        (7, "EGR/VVT system"),
    ];
    const DIESEL: [(u8, &str); 8] = [
        (0, "NMHC catalyst"),
        (1, "NOx/SCR aftertreatment"),
        (2, "Reserved"),
        (3, "Boost pressure"),
        (4, "Reserved"),
        (5, "Exhaust gas sensor"),
        (6, "PM filter"),
        (7, "EGR/VVT system"),
    ];
    let engine_monitors: &[(u8, &str); 8] = if compression_ignition { &DIESEL } else { &SPARK };
    for &(bit, name) in engine_monitors {
        monitors.push(MonitorReadiness {
            name,
            supported: c & (1 << bit) != 0,
            // Completeness bits use 0 = complete, 1 = incomplete.
            complete: d & (1 << bit) == 0,
        });
    }
    Ok(MonitorStatus {
        mil_on: a & 0x80 != 0,
        dtc_count: a & 0x7F,
        compression_ignition,
        monitors,
    })
}

/// Decode one Mode 01/02 PID data record (bytes after `41/42 <pid>`).
pub fn decode_pid(pid: u8, data: &[u8]) -> Result<PidReading> {
    let Some(meta) = pid_meta(pid) else {
        return Ok(PidReading {
            pid,
            name: "Unknown / manufacturer-specific PID",
            unit: "",
            value: None,
            text: format!("raw: {}", pad_hex(data)),
            raw: data.to_vec(),
        });
    };
    if data.len() < meta.bytes {
        return Err(Error::Protocol(format!(
            "PID 0x{pid:02X} response too short: expected {} byte(s), got {}",
            meta.bytes,
            data.len()
        )));
    }
    let raw = data[..meta.bytes].to_vec();
    let a = data[0];
    let u16 = |d: &[u8]| -> u16 { u16::from_be_bytes([d[0], d[1]]) };
    let scalar = |value: f64| -> PidReading {
        let text = if meta.unit.is_empty() {
            fmt_num(value)
        } else {
            format!("{} {}", fmt_num(value), meta.unit)
        };
        PidReading {
            pid,
            name: meta.name,
            unit: meta.unit,
            value: Some(value),
            text,
            raw: raw.clone(),
        }
    };
    let text_only = |text: String| -> PidReading {
        PidReading {
            pid,
            name: meta.name,
            unit: meta.unit,
            value: None,
            text,
            raw: raw.clone(),
        }
    };

    Ok(match pid {
        0x00 => text_only(supported_text(0x00, data)),
        0x01 | 0x41 => {
            let status = decode_monitor_status(data)?;
            let mut text = format!(
                "MIL {}, {} DTC(s), {}, ",
                if status.mil_on { "ON" } else { "OFF" },
                status.dtc_count,
                if status.compression_ignition { "diesel" } else { "spark ignition" }
            );
            let incomplete: Vec<&str> = status
                .monitors
                .iter()
                .filter(|m| m.supported && !m.complete)
                .map(|m| m.name)
                .collect();
            if incomplete.is_empty() {
                text.push_str("all supported monitors complete");
            } else {
                text.push_str(&format!("monitors incomplete: {}", incomplete.join(", ")));
            }
            text_only(text)
        }
        0x02 => text_only(dtc::decode_sae(a, data[1])),
        0x03 => text_only(format!(
            "Fuel system 1: {}; Fuel system 2: {}",
            fuel_system_name(a),
            fuel_system_name(data[1])
        )),
        0x04 | 0x11 | 0x2C | 0x2E | 0x2F | 0x45 | 0x47 | 0x48 | 0x49 | 0x4A | 0x4B
        | 0x4C | 0x52 | 0x5A | 0x5B => scalar(a as f64 * 100.0 / 255.0),
        0x05 | 0x0F | 0x46 | 0x5C => scalar(a as f64 - 40.0),
        0x06 | 0x07 | 0x08 | 0x09 | 0x2D => scalar((a as f64 - 128.0) * 100.0 / 128.0),
        0x0A => scalar(a as f64 * 3.0),
        0x0B | 0x33 => scalar(a as f64),
        0x0C => scalar(u16(data) as f64 / 4.0),
        0x0D => scalar(a as f64),
        0x0E => scalar(a as f64 / 2.0 - 64.0),
        0x10 => scalar(u16(data) as f64 / 100.0),
        0x12 => text_only(secondary_air_name(a).to_string()),
        0x13 => text_only(o2_present_text(a)),
        0x14..=0x1B => {
            let voltage = a as f64 / 200.0;
            let trim = if data[1] == 0xFF {
                "not used".to_string()
            } else {
                format!("{:+.1} %", (data[1] as f64 - 128.0) * 100.0 / 128.0)
            };
            let sensor = pid - 0x13;
            text_only(format!("O2 sensor {sensor}: {voltage:.3} V, trim {trim}"))
        }
        0x1C => text_only(obd_standard_name(a).to_string()),
        0x1D => text_only(o2_present_4bank_text(a)),
        0x1E => text_only(if a & 0x01 != 0 {
            "PTO active".to_string()
        } else {
            "PTO inactive".to_string()
        }),
        0x1F => scalar(u16(data) as f64),
        0x20 => text_only(supported_text(0x20, data)),
        0x21 | 0x31 => scalar(u16(data) as f64),
        0x22 => scalar(0.079 * u16(data) as f64),
        0x23 | 0x59 => scalar(10.0 * u16(data) as f64),
        0x24..=0x2B => {
            let lambda = 2.0 * u16(&data[0..2]) as f64 / 65536.0;
            let voltage = 8.0 * u16(&data[2..4]) as f64 / 65536.0;
            text_only(format!(
                "O2 sensor {}: lambda {lambda:.3}, {voltage:.3} V",
                pid - 0x23
            ))
        }
        0x30 => scalar(a as f64),
        0x32 => scalar(i16::from_be_bytes([data[0], data[1]]) as f64 / 4.0),
        0x34..=0x3B => {
            let lambda = 2.0 * u16(&data[0..2]) as f64 / 65536.0;
            let current = u16(&data[2..4]) as f64 / 256.0 - 128.0;
            text_only(format!(
                "O2 sensor {}: lambda {lambda:.3}, {current:.2} mA",
                pid - 0x33
            ))
        }
        0x3C..=0x3F => scalar(u16(data) as f64 / 10.0 - 40.0),
        0x40 => text_only(supported_text(0x40, data)),
        0x42 => scalar(u16(data) as f64 / 1000.0),
        0x43 => scalar(100.0 / 255.0 * u16(data) as f64),
        0x44 => scalar(2.0 * u16(data) as f64 / 65536.0),
        0x4D | 0x4E => scalar(u16(data) as f64),
        0x4F => {
            let map = data[3] as f64 * 10.0;
            text_only(format!(
                "max lambda {}, max O2 voltage {} V, max O2 current {} mA, max MAP {} kPa",
                fmt_num(a as f64),
                fmt_num(data[1] as f64),
                fmt_num(data[2] as f64),
                fmt_num(map)
            ))
        }
        0x50 => scalar(a as f64 * 10.0),
        0x51 => text_only(fuel_type_name(a).to_string()),
        0x53 => scalar(u16(data) as f64 / 200.0),
        0x54 => scalar(i16::from_be_bytes([data[0], data[1]]) as f64),
        0x5D => scalar(u16(data) as f64 / 128.0 - 210.0),
        0x5E => scalar(u16(data) as f64 / 20.0),
        0x5F => text_only(format!("Emission standard byte 0x{a:02X}")),
        0x61 | 0x62 => scalar(a as f64 - 125.0),
        0x63 => scalar(u16(data) as f64),
        _ => text_only(format!("raw: {}", pad_hex(data))),
    })
}

/// Parse a UDS DTC snapshot record whose snapshot DIDs are `0x01xx` (low
/// byte = matching OBD Mode 01 PID): `[count, DID hi, DID lo, value...]`.
/// Returns `None` if the data does not follow that layout.
pub fn snapshot_entries(data: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    let count = *data.first()? as usize;
    let mut pos = 1usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if pos + 2 > data.len() {
            return None;
        }
        let did = u16::from_be_bytes([data[pos], data[pos + 1]]);
        if did >> 8 != 0x01 {
            return None;
        }
        let meta = pid_meta((did & 0xFF) as u8)?;
        pos += 2;
        if pos + meta.bytes > data.len() {
            return None;
        }
        out.push((did, data[pos..pos + meta.bytes].to_vec()));
        pos += meta.bytes;
    }
    if pos != data.len() {
        return None;
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

/// Generic OBD-II / EOBD-II client over any raw-frame [`Transport`].
pub struct ObdClient<'a, T: Transport> {
    uds: UdsClient<'a, T>,
    request_id: u32,
}

impl<'a, T: Transport> ObdClient<'a, T> {
    /// Create a client using functional addressing (`0x7DF`).
    pub fn new(transport: &'a mut T, mode: SafetyMode) -> Self {
        ObdClient {
            uds: UdsClient::new(transport, mode),
            request_id: OBD_FUNCTIONAL_ID,
        }
    }

    /// Create a client using a physical request id (e.g. `0x7E0` for a
    /// point-to-point ECU that does not answer functional requests).
    pub fn with_request_id(transport: &'a mut T, mode: SafetyMode, request_id: u32) -> Self {
        ObdClient {
            uds: UdsClient::new(transport, mode),
            request_id,
        }
    }

    pub fn mode(&self) -> SafetyMode {
        self.uds.mode()
    }

    pub fn request_id(&self) -> u32 {
        self.request_id
    }

    fn obd_request(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let sid = payload[0];
        let (_, data) = self.uds.request_with_id(self.request_id, payload)?;
        let expected = sid.wrapping_add(0x40);
        if data.is_empty() || data[0] != expected {
            return Err(Error::Protocol(format!(
                "unexpected OBD response SID (expected 0x{expected:02X}, got {})",
                data.first()
                    .map(|b| format!("0x{b:02X}"))
                    .unwrap_or_else(|| "empty".into())
            )));
        }
        Ok(data)
    }

    /// Send an arbitrary OBD-II request payload through the same safety gate
    /// and return the responder id plus raw response bytes (e.g. Mode 06).
    pub fn raw_request(&mut self, payload: &[u8]) -> Result<(u32, Vec<u8>)> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty OBD request".into()));
        }
        let sid = payload[0];
        let (response_id, data) = self.uds.request_with_id(self.request_id, payload)?;
        let expected = sid.wrapping_add(0x40);
        if data.is_empty() || data[0] != expected {
            return Err(Error::Protocol(format!(
                "unexpected OBD response SID (expected 0x{expected:02X}, got {})",
                data.first()
                    .map(|b| format!("0x{b:02X}"))
                    .unwrap_or_else(|| "empty".into())
            )));
        }
        Ok((response_id, data))
    }

    /// Mode 01: read raw PID bytes (without the `41 <pid>` echo).
    pub fn read_pid_raw(&mut self, pid: u8) -> Result<Vec<u8>> {
        let data = self.obd_request(&[0x01, pid])?;
        if data.len() < 2 || data[1] != pid {
            return Err(Error::Protocol(format!(
                "unexpected Mode 01 response for PID 0x{pid:02X}"
            )));
        }
        Ok(data[2..].to_vec())
    }

    /// Mode 01: read and decode a PID.
    pub fn read_pid(&mut self, pid: u8) -> Result<PidReading> {
        let raw = self.read_pid_raw(pid)?;
        decode_pid(pid, &raw)
    }

    /// Mode 01: 4-byte supported-PID bitmap for `base` (0x00, 0x20, 0x40...).
    pub fn supported_pid_bitmap(&mut self, base: u8) -> Result<[u8; 4]> {
        let raw = self.read_pid_raw(base)?;
        if raw.len() < 4 {
            return Err(Error::Protocol(format!(
                "supported PID bitmap for 0x{base:02X} too short"
            )));
        }
        Ok([raw[0], raw[1], raw[2], raw[3]])
    }

    /// Mode 01: enumerate every supported standard PID by walking 0x00, 0x20,
    /// 0x40... bitmaps.
    pub fn all_supported_pids(&mut self) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        let mut base: u16 = 0x00;
        while base <= 0xE0 {
            let bitmap = self.supported_pid_bitmap(base as u8)?;
            let pids = parse_supported_bitmap(base as u8, &bitmap)?;
            let next_base = base + 0x20;
            let next_supported = pids.contains(&(next_base as u8)) && next_base <= 0xE0;
            all.extend(pids.into_iter().filter(|p| *p != next_base as u8));
            if !next_supported {
                break;
            }
            base = next_base;
        }
        all.sort_unstable();
        all.dedup();
        Ok(all)
    }

    /// Mode 01 PID 01: monitor status (MIL, DTC count, readiness).
    pub fn monitor_status(&mut self) -> Result<MonitorStatus> {
        let raw = self.read_pid_raw(0x01)?;
        decode_monitor_status(&raw)
    }

    /// Mode 03: stored (confirmed) emission-related DTCs.
    pub fn stored_dtcs(&mut self) -> Result<Vec<String>> {
        let data = self.obd_request(&[0x03])?;
        decode_dtc_list(&data[1..])
    }

    /// Mode 07: pending DTCs.
    /// Mode $06: supported monitor test ids (`06 00`).
    pub fn supported_tests(&mut self) -> Result<Vec<u8>> {
        let (_, data) = self.raw_request(&[0x06, 0x00])?;
        if data.len() < 2 || data[1] != 0x00 {
            return Err(Error::Protocol(
                "unexpected Mode $06 supported-tests response".into(),
            ));
        }
        Ok(data[2..].to_vec())
    }

    /// Mode $06: supported component ids for one test (`06 <tid> 00`).
    pub fn supported_components(&mut self, test_id: u8) -> Result<Vec<u8>> {
        let (_, data) = self.raw_request(&[0x06, test_id, 0x00])?;
        if data.len() < 3 || data[1] != test_id || data[2] != 0x00 {
            return Err(Error::Protocol(
                "unexpected Mode $06 supported-components response".into(),
            ));
        }
        Ok(data[3..].to_vec())
    }

    /// Mode $06: one test result (`06 <tid> <cid>`) with min/max/value.
    pub fn read_test(&mut self, test_id: u8, component_id: u8) -> Result<Mode06Result> {
        let (_, data) = self.raw_request(&[0x06, test_id, component_id])?;
        if data.len() < 7 || data[1] != test_id || data[2] != component_id {
            return Err(Error::Protocol(format!(
                "unexpected Mode $06 result for test 0x{test_id:02X} component 0x{component_id:02X}"
            )));
        }
        Ok(Mode06Result {
            test_id,
            component_id,
            min: decode_mode06_limit(data[3]),
            max: decode_mode06_limit(data[4]),
            value: decode_mode06_value(&[data[5], data[6]]),
        })
    }

    /// Mode $06: walk every supported test/component and read results.
    pub fn all_test_results(&mut self) -> Result<Vec<Mode06Result>> {
        let mut out = Vec::new();
        for test_id in self.supported_tests()? {
            for component_id in self.supported_components(test_id)? {
                out.push(self.read_test(test_id, component_id)?);
            }
        }
        Ok(out)
    }

    pub fn pending_dtcs(&mut self) -> Result<Vec<String>> {
        let data = self.obd_request(&[0x07])?;
        decode_dtc_list(&data[1..])
    }

    /// Mode 0A: permanent DTCs.
    pub fn permanent_dtcs(&mut self) -> Result<Vec<String>> {
        let data = self.obd_request(&[0x0A])?;
        decode_dtc_list(&data[1..])
    }

    /// Mode 04: clear emission-related DTCs and readiness data. Blocked in
    /// `SafetyMode::RealReadOnly` by the core service gate.
    pub fn clear_dtcs(&mut self) -> Result<()> {
        self.obd_request(&[0x04])?;
        Ok(())
    }

    /// Mode 09: raw vehicle information response bytes (after `49 <pid>`).
    pub fn read_info_raw(&mut self, pid: u8) -> Result<Vec<u8>> {
        let data = self.obd_request(&[0x09, pid])?;
        if data.len() < 2 || data[1] != pid {
            return Err(Error::Protocol(format!(
                "unexpected Mode 09 response for PID 0x{pid:02X}"
            )));
        }
        Ok(data[2..].to_vec())
    }

    /// Mode 09 PID 00: supported vehicle-information PIDs.
    pub fn supported_info_pids(&mut self) -> Result<Vec<u8>> {
        let raw = self.read_info_raw(0x00)?;
        parse_supported_bitmap(0x00, &raw)
    }

    /// Mode 09 PID 02: Vehicle Identification Number (17 ASCII characters).
    pub fn read_vin(&mut self) -> Result<String> {
        let raw = self.read_info_raw(0x02)?;
        let records = split_info_records(&raw, 17)?;
        let first = records
            .first()
            .ok_or_else(|| Error::Protocol("Mode 09 VIN response has no records".into()))?;
        let vin = String::from_utf8_lossy(first)
            .trim_matches('\0')
            .trim()
            .to_string();
        if vin.len() != 17 {
            return Err(Error::Protocol(format!(
                "Mode 09 VIN response is not 17 characters: '{vin}'"
            )));
        }
        Ok(vin)
    }

    /// Mode 09 PID 04: Calibration IDs (16 ASCII characters each).
    pub fn read_calibration_ids(&mut self) -> Result<Vec<String>> {
        let raw = self.read_info_raw(0x04)?;
        Ok(split_info_records(&raw, 16)?
            .into_iter()
            .map(|r| {
                String::from_utf8_lossy(r)
                    .trim_matches('\0')
                    .trim()
                    .to_string()
            })
            .collect())
    }

    /// Mode 09 PID 06: Calibration Verification Numbers (4 bytes each).
    pub fn read_cvns(&mut self) -> Result<Vec<[u8; 4]>> {
        let raw = self.read_info_raw(0x06)?;
        let mut out = Vec::new();
        for rec in split_info_records(&raw, 4)? {
            out.push([rec[0], rec[1], rec[2], rec[3]]);
        }
        Ok(out)
    }

    /// Mode 09 PID 0A: ECU name (20 ASCII characters).
    pub fn read_ecu_name(&mut self) -> Result<String> {
        let raw = self.read_info_raw(0x0A)?;
        let records = split_info_records(&raw, 20)?;
        let first = records
            .first()
            .ok_or_else(|| Error::Protocol("Mode 09 ECU name response has no records".into()))?;
        Ok(String::from_utf8_lossy(first)
            .trim_matches('\0')
            .trim()
            .to_string())
    }

    /// Collect Mode 09 vehicle information supported by the ECU. VIN is
    /// required; calibration IDs, CVNs and ECU name are best-effort so a
    /// missing optional PID does not fail the whole info read.
    pub fn vehicle_info(&mut self) -> Result<VehicleInfo> {
        let supported = match self.supported_info_pids() {
            Ok(pids) => pids,
            Err(Error::Nrc { .. }) | Err(Error::Timeout) => Vec::new(),
            Err(e) => return Err(e),
        };
        let wants = |pid: u8| supported.is_empty() || supported.contains(&pid);
        if !supported.is_empty() && !supported.contains(&0x02) {
            return Err(Error::Protocol(
                "ECU does not advertise Mode 09 VIN (PID 02)".into(),
            ));
        }
        let vin = self.read_vin()?;
        let calibration_ids = if wants(0x04) {
            self.read_calibration_ids().unwrap_or_default()
        } else {
            Vec::new()
        };
        let cvns = if wants(0x06) {
            self.read_cvns().unwrap_or_default()
        } else {
            Vec::new()
        };
        let ecu_name = if wants(0x0A) {
            self.read_ecu_name().unwrap_or_default()
        } else {
            String::new()
        };
        Ok(VehicleInfo {
            vin,
            calibration_ids,
            cvns,
            ecu_name,
        })
    }

    /// Mode 02 PID 02: DTC that caused the freeze frame, or `None` if empty.
    pub fn freeze_frame_dtc(&mut self) -> Result<Option<String>> {
        let data = self.obd_request(&[0x02, 0x02, 0x00])?;
        if data.len() < 4 || data[1] != 0x02 {
            return Err(Error::Protocol("unexpected Mode 02 PID 02 response".into()));
        }
        if data[2] == 0 && data[3] == 0 {
            return Ok(None);
        }
        Ok(Some(dtc::decode_sae(data[2], data[3])))
    }

    /// Mode 02: read one freeze-frame PID (`frame` is normally 0x00).
    pub fn read_freeze_frame_pid(&mut self, pid: u8, frame: u8) -> Result<PidReading> {
        let data = self.obd_request(&[0x02, pid, frame])?;
        if data.len() < 2 || data[1] != pid {
            return Err(Error::Protocol(format!(
                "unexpected Mode 02 response for PID 0x{pid:02X}"
            )));
        }
        decode_pid(pid, &data[2..])
    }

    /// Mode 02: collect the triggering DTC and common freeze-frame PIDs.
    /// Returns `None` when no freeze frame is stored.
    pub fn read_freeze_frame(&mut self) -> Result<Option<FreezeFrame>> {
        let Some(dtc) = self.freeze_frame_dtc()? else {
            return Ok(None);
        };
        let mut pids = Vec::new();
        for &pid in FREEZE_FRAME_PIDS {
            match self.read_freeze_frame_pid(pid, 0x00) {
                Ok(reading) => pids.push(reading),
                Err(Error::Nrc { .. }) | Err(Error::Timeout) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Some(FreezeFrame { dtc, pids }))
    }
}

/// Decode the payload following the positive response SID for Mode 03
/// (stored), Mode 07 (pending) and Mode 0A (permanent) DTCs.
///
/// ISO 15765-4 / SAE J1979 CAN responses prefix the list with a count byte:
/// `[count, DTC1 hi, DTC1 lo, ...]` (for example `43 00` = zero DTCs), so
/// the payload length is `1 + 2 * count` (always odd). Legacy K-line /
/// ISO 9141 responses omit the count byte and contain bare 2-byte records
/// (always even); those are still accepted.
fn decode_dtc_list(bytes: &[u8]) -> Result<Vec<String>> {
    if bytes.len().is_multiple_of(2) {
        return Ok(decode_dtc_pairs(bytes));
    }
    let count = bytes[0] as usize;
    let expected = 1 + count * 2;
    if bytes.len() != expected {
        return Err(Error::Protocol(format!(
            "OBD DTC list count byte {count} expects {expected} payload byte(s), got {}",
            bytes.len()
        )));
    }
    Ok(decode_dtc_pairs(&bytes[1..]))
}

fn decode_dtc_pairs(bytes: &[u8]) -> Vec<String> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| dtc::decode_sae(c[0], c[1]))
        .collect()
}

/// Split a Mode 09 response record list. On CAN the record is preceded by a
/// count byte (1, 2, ...); handle both the standard count-prefixed form and a
/// bare sequence of fixed-size records.
fn split_info_records(raw: &[u8], record_len: usize) -> Result<Vec<&[u8]>> {
    if record_len == 0 || raw.is_empty() {
        return Err(Error::Protocol("empty Mode 09 info response".into()));
    }
    if let Some(&count) = raw.first() {
        let count = count as usize;
        let expected = 1 + count * record_len;
        if count > 0 && raw.len() == expected {
            // Count-prefixed standard form.
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let start = 1 + i * record_len;
                out.push(&raw[start..start + record_len]);
            }
            return Ok(out);
        }
        if raw.len() > record_len && raw.len().is_multiple_of(record_len) && count == raw.len() / record_len {
            // Some ECUs omit the count byte but the first byte happens to
            // equal the number of records (only plausible for ASCII '1'..'9').
            let mut out = Vec::new();
            for chunk in raw.chunks_exact(record_len) {
                out.push(chunk);
            }
            return Ok(out);
        }
    }
    if raw.len().is_multiple_of(record_len) {
        return Ok(raw.chunks_exact(record_len).collect());
    }
    Err(Error::Protocol(format!(
        "Mode 09 response length {} does not match count + records of {record_len} bytes",
        raw.len()
    )))
}

/// One Mode 07 poll result used by [`PendingMonitor`].
#[derive(Clone, Debug, PartialEq)]
pub struct PendingPoll {
    pub codes: Vec<String>,
    /// Codes that appeared since the previous poll (empty on the baseline
    /// poll; a code that disappears and later returns counts as new).
    pub new_codes: Vec<String>,
    pub polls: usize,
}

/// Pending-DTC (Mode 07) monitor for live data streaming: the first poll
/// establishes a baseline, later polls report only newly appeared
/// pending codes while still returning the complete current list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingMonitor {
    known: Vec<String>,
    polls: usize,
}

impl PendingMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn known(&self) -> &[String] {
        &self.known
    }

    pub fn polls(&self) -> usize {
        self.polls
    }

    pub fn poll<T: Transport>(&mut self, obd: &mut ObdClient<T>) -> Result<PendingPoll> {
        let codes = obd.pending_dtcs()?;
        let new_codes: Vec<String> = if self.polls == 0 {
            Vec::new()
        } else {
            codes
                .iter()
                .filter(|c| !self.known.contains(c))
                .cloned()
                .collect()
        };
        self.known = codes.clone();
        self.polls += 1;
        Ok(PendingPoll {
            codes,
            new_codes,
            polls: self.polls,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;

    #[test]
    fn decodes_common_scalar_pids() {
        // 0x0C RPM: 0C 80 = 3200 / 4 = 800 rpm.
        let rpm = decode_pid(0x0C, &[0x0C, 0x80]).unwrap();
        assert_eq!(rpm.value, Some(800.0));
        assert_eq!(rpm.text, "800 rpm");

        // 0x05 coolant: 0x78 = 120 -> 80 °C.
        let coolant = decode_pid(0x05, &[0x78]).unwrap();
        assert_eq!(coolant.value, Some(80.0));
        assert_eq!(coolant.text, "80 °C");

        // 0x10 MAF: 0x01 0x5E = 350 -> 3.5 g/s.
        let maf = decode_pid(0x10, &[0x01, 0x5E]).unwrap();
        assert_eq!(maf.value, Some(3.5));

        // 0x42 control module voltage: 0x37 0x14 = 14100 mV -> 14.1 V.
        let volts = decode_pid(0x42, &[0x37, 0x14]).unwrap();
        assert_eq!(volts.value, Some(14.1));

        // 0x06 fuel trim: 0x80 -> 0 %, 0x82 -> +1.5625 %.
        assert_eq!(decode_pid(0x06, &[0x80]).unwrap().value, Some(0.0));
        let trim = decode_pid(0x06, &[0x82]).unwrap();
        assert!((trim.value.unwrap() - 1.5625).abs() < 1e-9);

        // 0x0B MAP: 101 kPa.
        assert_eq!(decode_pid(0x0B, &[101]).unwrap().value, Some(101.0));

        // 0x44 commanded lambda: 0x80 0x00 = 32768 -> 1.0.
        assert_eq!(decode_pid(0x44, &[0x80, 0x00]).unwrap().value, Some(1.0));

        // Too-short payload is a protocol error.
        assert!(decode_pid(0x0C, &[0x0C]).is_err());
    }

    #[test]
    fn decodes_compound_pids() {
        let o2 = decode_pid(0x14, &[0x5A, 0x80]).unwrap();
        assert!(o2.value.is_none());
        assert!(o2.text.contains("0.450 V"), "{}", o2.text);
        let wide = decode_pid(0x24, &[0x80, 0x00, 0x40, 0x00]).unwrap();
        assert!(wide.text.contains("lambda 1.000"), "{}", wide.text);
        assert!(wide.text.contains("2.000 V"), "{}", wide.text);
        let fuel = decode_pid(0x03, &[0x02, 0x00]).unwrap();
        assert!(fuel.text.contains("Closed loop"), "{}", fuel.text);
        let present = decode_pid(0x13, &[0x03]).unwrap();
        assert!(present.text.contains("Bank 1 Sensor 1"), "{}", present.text);
    }

    #[test]
    fn parses_supported_bitmap_and_monitor_status() {
        // Bitmap: byte0 0xB0 -> 0x01/0x03/0x04, byte1 0x10 -> 0x0C,
        // byte3 0x01 -> 0x20.
        let bitmap = [0xB0, 0x10, 0x00, 0x01];
        let pids = parse_supported_bitmap(0x00, &bitmap).unwrap();
        assert_eq!(pids, vec![0x01, 0x03, 0x04, 0x0C, 0x20]);

        // MIL on, 2 DTCs, spark, all common complete, available monitors
        // (catalyst/evap/O2/heater/EGR) with evap incomplete.
        let status = decode_monitor_status(&[0x82, 0x07, 0xE5, 0x04]).unwrap();
        assert!(status.mil_on);
        assert_eq!(status.dtc_count, 2);
        assert!(!status.compression_ignition);
        assert!(status.monitors.iter().find(|m| m.name == "Misfire").unwrap().complete);
        assert!(!status
            .monitors
            .iter()
            .find(|m| m.name == "Evaporative system")
            .unwrap()
            .complete);
        assert!(!status.readiness_complete());

        // All complete: incomplete byte D = 0.
        let ready = decode_monitor_status(&[0x00, 0x07, 0xE5, 0x00]).unwrap();
        assert!(!ready.mil_on);
        assert!(ready.readiness_complete());

        // Diesel engine type bit (B3) switches monitor names.
        let diesel = decode_monitor_status(&[0x00, 0x0F, 0x40, 0x00]).unwrap();
        assert!(diesel.compression_ignition);
        assert!(diesel
            .monitors
            .iter()
            .find(|m| m.name == "PM filter")
            .unwrap()
            .supported);
    }

    #[test]
    fn decodes_sae_dtcs_from_list() {
        assert_eq!(
            decode_dtc_list(&[0x03, 0x01, 0x01, 0x71]).unwrap(),
            vec!["P0301", "P0171"]
        );
        assert_eq!(decode_dtc_list(&[0x04, 0x20]).unwrap(), vec!["P0420"]);
        assert!(decode_dtc_list(&[0x03, 0x01, 0x00]).is_err());
    }

    #[test]
    fn decodes_can_dtc_count_prefixed_lists() {
        // 7E8 02 43 00 -> payload after SID is [0x00]: zero DTCs.
        assert_eq!(decode_dtc_list(&[0x00]).unwrap(), Vec::<String>::new());
        // One DTC (P0301): count byte 0x01 + 2 bytes.
        assert_eq!(
            decode_dtc_list(&[0x01, 0x03, 0x01]).unwrap(),
            vec!["P0301"]
        );
        // Two DTCs: count byte 0x02 + 2 * 2 bytes.
        assert_eq!(
            decode_dtc_list(&[0x02, 0x03, 0x01, 0x01, 0x71]).unwrap(),
            vec!["P0301", "P0171"]
        );
        // N DTCs: count byte 0x04 + 4 * 2 bytes.
        assert_eq!(
            decode_dtc_list(&[0x04, 0x03, 0x01, 0x01, 0x71, 0x04, 0x20, 0x01, 0x00]).unwrap(),
            vec!["P0301", "P0171", "P0420", "P0100"]
        );
        // Legacy countless responses (even byte length) stay compatible.
        assert_eq!(decode_dtc_list(&[]).unwrap(), Vec::<String>::new());
        assert_eq!(
            decode_dtc_list(&[0x03, 0x01, 0x01, 0x71]).unwrap(),
            vec!["P0301", "P0171"]
        );
    }

    #[test]
    fn rejects_malformed_dtc_lists() {
        // Count says 2 DTCs but only one 2-byte DTC follows.
        assert!(matches!(
            decode_dtc_list(&[0x02, 0x03, 0x01]),
            Err(Error::Protocol(_))
        ));
        // Count says 1 DTC but no DTC bytes follow.
        assert!(matches!(
            decode_dtc_list(&[0x01]),
            Err(Error::Protocol(_))
        ));
        // Count says 1 DTC but there are 4 DTC bytes (trailing garbage).
        assert!(matches!(
            decode_dtc_list(&[0x01, 0x03, 0x01, 0x01, 0x71]),
            Err(Error::Protocol(_))
        ));
        // Count says 3 DTCs with only one DTC worth of bytes (truncated).
        assert!(matches!(
            decode_dtc_list(&[0x03, 0x03, 0x01]),
            Err(Error::Protocol(_))
        ));
        // Legacy odd-length response (truncated pair) stays an error.
        assert!(matches!(
            decode_dtc_list(&[0x03, 0x01, 0x00]),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn decodes_long_count_prefixed_dtc_list() {
        let mut payload = vec![40u8];
        let mut expected = Vec::new();
        for lo in 0..40u8 {
            payload.extend_from_slice(&[0x03, lo]);
            expected.push(dtc::decode_sae(0x03, lo));
        }
        assert_eq!(decode_dtc_list(&payload).unwrap(), expected);
        assert_eq!(expected.len(), 40);
    }

    #[test]
    fn obd_client_decodes_can_count_prefixed_dtc_modes() {
        let responses = vec![
            vec![0x43, 0x00],                        // Mode 03: 0 stored DTCs
            vec![0x47, 0x01, 0x01, 0x71],            // Mode 07: 1 pending DTC
            vec![0x4A, 0x02, 0x03, 0x01, 0x01, 0x71], // Mode 0A: 2 permanent DTCs
        ];
        let mut transport = ScriptedObd {
            responses: responses.into(),
            sent: Vec::new(),
            queue: Default::default(),
        };
        let mut obd = ObdClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert_eq!(obd.stored_dtcs().unwrap(), Vec::<String>::new());
        assert_eq!(obd.pending_dtcs().unwrap(), vec!["P0171"]);
        assert_eq!(obd.permanent_dtcs().unwrap(), vec!["P0301", "P0171"]);
        assert_eq!(
            transport.sent,
            vec![vec![0x03], vec![0x07], vec![0x0A]]
        );
    }

    #[test]
    fn obd_client_reassembles_multiframe_can_dtc_list() {
        // 5 stored DTCs: SID + count + 10 bytes = 12 bytes > 7 -> FF + CF.
        let response = vec![
            0x43, 0x05, 0x03, 0x01, 0x01, 0x71, 0x04, 0x20, 0x01, 0x00, 0x02, 0x00,
        ];
        let mut transport = ScriptedObd {
            responses: vec![response].into(),
            sent: Vec::new(),
            queue: Default::default(),
        };
        let mut obd = ObdClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert_eq!(
            obd.stored_dtcs().unwrap(),
            vec!["P0301", "P0171", "P0420", "P0100", "P0200"]
        );
        assert_eq!(transport.sent, vec![vec![0x03]]);
    }

    /// Scripted OBD transport: every request gets the next OBD
    /// response payload queued in `responses`.
    struct ScriptedObd {
        responses: std::collections::VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        queue: std::collections::VecDeque<crate::transport::Frame>,
    }

    impl crate::transport::Transport for ScriptedObd {
        fn send(&mut self, frame: &crate::transport::Frame) -> Result<()> {
            if frame
                .data
                .first()
                .is_some_and(|b| (0x30..=0x32).contains(b))
            {
                return Ok(());
            }
            let len = (frame.data[0] & 0x0F) as usize;
            self.sent.push(frame.data[1..1 + len].to_vec());
            let payload = self
                .responses
                .pop_front()
                .unwrap_or_else(|| vec![0x7F, 0x07, 0x11]);
            for data in crate::isotp::encode_frames(&payload)? {
                self.queue
                    .push_back(crate::transport::Frame::standard(0x7E8, data));
            }
            Ok(())
        }
        fn recv(&mut self) -> Result<Option<crate::transport::Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn pending_monitor_reports_new_codes_since_baseline() {
        let responses = vec![
            vec![0x47, 0x01, 0x71],             // poll 1 (baseline): P0171
            vec![0x47, 0x01, 0x71],             // poll 2: unchanged
            vec![0x47, 0x01, 0x71, 0x03, 0x01], // poll 3: + P0301
            vec![0x47, 0x03, 0x01],             // poll 4: P0171 gone
            vec![0x47, 0x01, 0x71, 0x03, 0x01], // poll 5: P0171 back
        ];
        let mut transport = ScriptedObd {
            responses: responses.into(),
            sent: Vec::new(),
            queue: Default::default(),
        };
        let mut obd = ObdClient::new(&mut transport, SafetyMode::RealReadOnly);
        let mut monitor = PendingMonitor::new();
        let p1 = monitor.poll(&mut obd).unwrap();
        assert_eq!(p1.codes, vec!["P0171"]);
        assert!(p1.new_codes.is_empty(), "baseline poll must not report new codes");
        assert_eq!(p1.polls, 1);
        let p2 = monitor.poll(&mut obd).unwrap();
        assert_eq!(p2.new_codes, Vec::<String>::new());
        let p3 = monitor.poll(&mut obd).unwrap();
        assert_eq!(p3.codes, vec!["P0171", "P0301"]);
        assert_eq!(p3.new_codes, vec!["P0301"]);
        let p4 = monitor.poll(&mut obd).unwrap();
        assert_eq!(p4.codes, vec!["P0301"]);
        assert!(p4.new_codes.is_empty());
        let p5 = monitor.poll(&mut obd).unwrap();
        assert_eq!(p5.new_codes, vec!["P0171"]);
        assert_eq!(monitor.polls(), 5);
        assert_eq!(
            monitor.known(),
            &["P0171".to_string(), "P0301".to_string()]
        );
        assert!(transport.sent.iter().all(|p| p == &vec![0x07]));
    }

    #[test]
    fn pending_monitor_baseline_on_simulator() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);
        let mut monitor = PendingMonitor::new();
        let first = monitor.poll(&mut obd).unwrap();
        assert_eq!(first.codes, vec!["P0301", "P0171"]);
        assert!(first.new_codes.is_empty());
        let second = monitor.poll(&mut obd).unwrap();
        assert!(second.new_codes.is_empty());
        assert_eq!(second.codes, vec!["P0301", "P0171"]);
    }

    #[test]
    fn sim_mode01_pids_status_and_vehicle_info() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);

        let supported = obd.all_supported_pids().unwrap();
        for expected in [0x01, 0x04, 0x05, 0x0C, 0x0D, 0x10, 0x42, 0x51, 0x5E] {
            assert!(supported.contains(&expected), "missing PID 0x{expected:02X}");
        }
        assert!(!supported.contains(&0x20));
        assert!(!supported.contains(&0x40));

        let rpm = obd.read_pid(0x0C).unwrap();
        assert!(rpm.value.unwrap() > 500.0);
        let speed = obd.read_pid(0x0D).unwrap();
        assert_eq!(speed.value, Some(0.0));
        let coolant = obd.read_pid(0x05).unwrap();
        assert!(coolant.value.unwrap() > 60.0);
        let volts = obd.read_pid(0x42).unwrap();
        assert!(volts.value.unwrap() > 12.0);
        let fuel = obd.read_pid(0x51).unwrap();
        assert_eq!(fuel.text, "Gasoline");

        let status = obd.monitor_status().unwrap();
        assert!(status.mil_on);
        assert_eq!(status.dtc_count, 2);
        assert!(!status.compression_ignition);

        // Repeated reads of RPM differ slightly (simulated live sample).
        let rpm2 = obd.read_pid(0x0C).unwrap();
        assert_ne!(rpm.value, rpm2.value);

        let info = obd.vehicle_info().unwrap();
        assert_eq!(info.vin, brand.vin);
        assert_eq!(info.calibration_ids.len(), 1);
        assert_eq!(info.cvns.len(), 1);
        assert!(!info.ecu_name.is_empty());
        assert!(obd.supported_info_pids().unwrap().contains(&0x02));
    }

    #[test]
    fn sim_dtcs_freeze_frame_and_clear_respects_safety_mode() {
        let brand = by_id("ford").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::RealReadOnly);

        assert_eq!(obd.stored_dtcs().unwrap().len(), brand.dtcs.len());
        assert!(!obd.pending_dtcs().unwrap().is_empty());
        assert_eq!(obd.permanent_dtcs().unwrap().len(), brand.dtcs.len());

        let frame = obd.read_freeze_frame().unwrap().expect("freeze frame");
        assert_eq!(frame.dtc, brand.dtcs[0].0);
        assert!(frame
            .pids
            .iter()
            .any(|p| p.pid == 0x0C && p.value.unwrap() > 1000.0));

        // Real mode: Mode 04 clear must be blocked before touching the ECU.
        assert!(matches!(obd.clear_dtcs(), Err(Error::Blocked(_))));
        assert_eq!(obd.stored_dtcs().unwrap().len(), brand.dtcs.len());

        // RealClearDtc allows Mode 04 clear only, not UDS write services.
        assert!(SafetyMode::RealClearDtc.allows(0x04));
        assert!(!SafetyMode::RealClearDtc.allows(0x2E));
        let mut mock = MockTransport::new(brand);
        let mut clear_obd = ObdClient::new(&mut mock, SafetyMode::RealClearDtc);
        clear_obd.clear_dtcs().unwrap();
        assert!(clear_obd.stored_dtcs().unwrap().is_empty());

        // Simulation mode: clear works; stored/pending/freeze frame disappear,
        // permanent DTCs remain.
        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);
        obd.clear_dtcs().unwrap();
        assert!(obd.stored_dtcs().unwrap().is_empty());
        assert!(obd.pending_dtcs().unwrap().is_empty());
        assert_eq!(obd.permanent_dtcs().unwrap().len(), brand.dtcs.len());
        assert_eq!(obd.freeze_frame_dtc().unwrap(), None);
        assert_eq!(obd.read_freeze_frame().unwrap(), None);
        let status = obd.monitor_status().unwrap();
        assert!(!status.mil_on);
        assert_eq!(status.dtc_count, 0);
        assert!(!status.readiness_complete());
    }

    #[test]
    fn physical_request_id_works_too() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let req = brand.ecus[0].request_id;
        let mut obd = ObdClient::with_request_id(&mut mock, SafetyMode::RealReadOnly, req);
        assert_eq!(obd.read_pid(0x0D).unwrap().value, Some(0.0));
        assert_eq!(obd.read_vin().unwrap(), brand.vin);
    }

    #[test]
    fn mode06_fixed_point_codec_roundtrips() {
        // Limits: sign-magnitude byte scaled by 1/256.
        assert_eq!(decode_mode06_limit(0x60), 0.375);
        assert_eq!(decode_mode06_limit(0xE0), -0.375);
        assert_eq!(decode_mode06_limit(0x00), 0.0);
        assert_eq!(encode_mode06_limit(0.375), 0x60);
        assert_eq!(encode_mode06_limit(-0.375), 0xE0);
        assert_eq!(encode_mode06_limit(0.0), 0x00);
        // Values: sign-magnitude word scaled by 1/256.
        assert_eq!(decode_mode06_value(&[0x00, 0x80]), 0.5);
        assert_eq!(decode_mode06_value(&[0x80, 0x10]), -0.0625);
        assert_eq!(encode_mode06_value(0.5), [0x00, 0x80]);
        assert_eq!(encode_mode06_value(-0.0625), [0x80, 0x10]);
        assert_eq!(encode_mode06_value(0.0), [0x00, 0x00]);
        for v in [0.125, -0.25, 0.24609375, -0.375] {
            assert_eq!(decode_mode06_value(&encode_mode06_value(v)), v);
        }
    }

    #[test]
    fn sim_mode06_walk_supported_and_results() {
        let brand = by_id("renault").unwrap();
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let mut mock = MockTransport::new(brand);
            let mut obd = ObdClient::new(&mut mock, mode);
            assert_eq!(obd.supported_tests().unwrap(), vec![0x01, 0x02, 0x04]);
            assert_eq!(obd.supported_components(0x01).unwrap(), vec![0x01, 0x02]);
            assert_eq!(obd.supported_components(0x04).unwrap(), vec![0x01, 0x02, 0x03]);

            let one = obd.read_test(0x01, 0x01).unwrap();
            assert_eq!(one.test_id, 0x01);
            assert_eq!(one.component_id, 0x01);
            // Limits are sign-magnitude bytes scaled by 1/256 (max ±127/256).
            assert_eq!(one.min, -0.49609375);
            assert_eq!(one.max, 0.49609375);
            assert_eq!(one.value, 0.125);

            let all = obd.all_test_results().unwrap();
            assert_eq!(all.len(), 6);
            let neg = all.iter().find(|r| r.test_id == 0x04 && r.component_id == 0x02).unwrap();
            assert_eq!(neg.value, -0.0625);
            assert_eq!(neg.min, -0.125);
            assert_eq!(neg.max, 0.25);

            match obd.read_test(0x7F, 0x01) {
                Err(Error::Nrc { service: 0x06, code: 0x31 }) => {}
                other => panic!("expected NRC 0x31, got {other:?}"),
            }
        }
    }
}
