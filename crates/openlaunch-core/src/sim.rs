//! In-memory virtual vehicle for simulator-first development.
//! Answers UDS over ISO-TP on the brand's ECU IDs, including sessions,
//! SecurityAccess seed/key, writable coding DID and RoutineControl.
//! Multi-frame requests and real timing arrive with SocketCAN (Faz 2).

use crate::brands::{BrandProfile, EcuProfile};
use crate::dtc;
use crate::isotp::{decode_single_frame, encode_flow_control, encode_frames, Reassembler};
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;

pub const SESSION_DEFAULT: u8 = 0x01;
pub const SESSION_EXTENDED: u8 = 0x03;

/// Simulated writable DID ("coding" block). Read via 0x22, written via 0x2E.
pub const WRITABLE_CODING_DID: u16 = 0xF199;
pub const DEFAULT_CODING: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

/// ECUReset (0x11) reset types.
pub const RESET_HARD: u8 = 0x01;
pub const RESET_KEY_OFF_ON: u8 = 0x02;
pub const RESET_SOFT: u8 = 0x03;

/// Simulated InputOutputControlByIdentifier (0x2F) actuator DIDs.
pub const IO_FUEL_PUMP: u16 = 0xF001;
pub const IO_COOLING_FAN: u16 = 0xF002;
pub const IO_AC_CLUTCH: u16 = 0xF003;
pub const IO_HORN: u16 = 0xF004;
pub const IO_HEADLAMP_LOW: u16 = 0xF005;
pub const IO_TURN_SIGNAL_LEFT: u16 = 0xF006;
pub const IO_WIPER: u16 = 0xF007;
pub const IO_BRAKE_LAMP: u16 = 0xF008;
pub const IO_DOOR_LOCK: u16 = 0xF009;
pub const IO_WINDOW_FRONT: u16 = 0xF00A;

/// Actuator metadata for an IO-control DID: `(name, max_state_value)`.
/// Toggle actuators use 0/1; percent actuators accept 0..=100.
pub fn io_control_meta(did: u16) -> Option<(&'static str, u8)> {
    match did {
        IO_FUEL_PUMP => Some(("Fuel pump relay", 1)),
        IO_COOLING_FAN => Some(("Cooling fan speed", 100)),
        IO_AC_CLUTCH => Some(("A/C compressor clutch", 1)),
        IO_HORN => Some(("Horn", 1)),
        IO_HEADLAMP_LOW => Some(("Low beam headlamp", 1)),
        IO_TURN_SIGNAL_LEFT => Some(("Left turn signal", 1)),
        IO_WIPER => Some(("Wiper speed", 100)),
        IO_BRAKE_LAMP => Some(("Brake lamps", 1)),
        IO_DOOR_LOCK => Some(("Door lock actuators", 1)),
        IO_WINDOW_FRONT => Some(("Front window motors", 100)),
        _ => None,
    }
}

/// Fixed seed used by the simulator's SecurityAccess level 1.
pub const SIM_SEED: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

pub const ROUTINE_OIL_RESET: u16 = 0xFF00;
pub const ROUTINE_DPF_REGEN: u16 = 0xFF01;
pub const ROUTINE_EPB_RETRACT: u16 = 0xFF02;
pub const ROUTINE_EPB_CALIBRATION: u16 = 0xFF03;
pub const ROUTINE_BATTERY_REGISTRATION: u16 = 0xFF04;
pub const ROUTINE_THROTTLE_RELEARN: u16 = 0xFF05;
pub const ROUTINE_STEERING_ANGLE_CALIBRATION: u16 = 0xFF06;
pub const ROUTINE_ABS_BRAKE_BLEED: u16 = 0xFF07;
pub const ROUTINE_TPMS_RESET: u16 = 0xFF08;
pub const ROUTINE_INJECTOR_CODING: u16 = 0xFF09;
pub const ROUTINE_GEARBOX_ADAPTATION: u16 = 0xFF0A;
pub const ROUTINE_AC_CALIBRATION: u16 = 0xFF0B;
pub const ROUTINE_CKP_LEARN: u16 = 0xFF0C;
pub const ROUTINE_NOX_RESET: u16 = 0xFF0D;
pub const ROUTINE_ADBLUE_RESET: u16 = 0xFF0E;
pub const ROUTINE_FUEL_FILTER_RESET: u16 = 0xFF0F;
pub const ROUTINE_AIR_SUSPENSION_CALIBRATION: u16 = 0xFF10;
pub const ROUTINE_WINDOW_NORMALIZATION: u16 = 0xFF11;
pub const ROUTINE_PROXY_ALIGNMENT: u16 = 0xFF12;
pub const ROUTINE_BSI_RESET: u16 = 0xFF13;
pub const ROUTINE_DPF_REPLACEMENT_RESET: u16 = 0xFF14;

pub static ROUTINES: &[(u16, &str)] = &[
    (ROUTINE_OIL_RESET, "Oil service reset"),
    (ROUTINE_DPF_REGEN, "DPF regeneration"),
    (ROUTINE_EPB_RETRACT, "EPB service mode (retract)"),
    (ROUTINE_EPB_CALIBRATION, "EPB calibration"),
    (ROUTINE_BATTERY_REGISTRATION, "Battery registration / BMS reset"),
    (ROUTINE_THROTTLE_RELEARN, "Electronic throttle relearn"),
    (ROUTINE_STEERING_ANGLE_CALIBRATION, "Steering angle sensor calibration"),
    (ROUTINE_ABS_BRAKE_BLEED, "ABS brake bleed"),
    (ROUTINE_TPMS_RESET, "TPMS reset / learn"),
    (ROUTINE_INJECTOR_CODING, "Injector coding"),
    (ROUTINE_GEARBOX_ADAPTATION, "Gearbox adaptation reset"),
    (ROUTINE_AC_CALIBRATION, "A/C actuator calibration"),
    (ROUTINE_CKP_LEARN, "Crankshaft position sensor learn"),
    (ROUTINE_NOX_RESET, "NOx sensor / SCR reset"),
    (ROUTINE_ADBLUE_RESET, "AdBlue / DEF reset"),
    (ROUTINE_FUEL_FILTER_RESET, "Fuel filter / water-in-fuel reset"),
    (ROUTINE_AIR_SUSPENSION_CALIBRATION, "Air suspension calibration"),
    (ROUTINE_WINDOW_NORMALIZATION, "Power window normalization"),
    (ROUTINE_PROXY_ALIGNMENT, "Proxy alignment (Stellantis)"),
    (ROUTINE_BSI_RESET, "BSI reset (Renault)"),
    (ROUTINE_DPF_REPLACEMENT_RESET, "DPF replacement reset"),
];

pub fn routine_name(id: u16) -> Option<&'static str> {
    ROUTINES.iter().find(|(rid, _)| *rid == id).map(|(_, name)| *name)
}

/// Human-readable simulator routine status: 0 idle, 1 running, 2 completed.
pub fn routine_status_name(status: u8) -> &'static str {
    match status {
        0 => "idle",
        1 => "running",
        2 => "completed",
        _ => "unknown",
    }
}

/// Simulator key derivation for SecurityAccess level 1 (seed -> key).
pub fn sim_key_for_seed(seed: &[u8]) -> Vec<u8> {
    const MASK: [u8; 4] = [0xA5, 0x5A, 0xA5, 0x5A];
    seed.iter().enumerate().map(|(i, b)| b ^ MASK[i % 4]).collect()
}

fn nrc(sid: u8, code: u8) -> Vec<u8> {
    vec![0x7F, sid, code]
}

/// DTC status byte used by the simulator: confirmed (bit 3), active (bit 0),
/// test failed (bit 1), test failed this operation cycle (bit 2), MIL request
/// (bit 7), warning indicator (bit 6) etc. 0x2F is the usual "stored + active
/// + MIL" mask.
pub const SIM_DTC_STATUS: u8 = 0x2F;

pub struct SimEcu {
    pub profile: &'static EcuProfile,
    pub dtcs_cleared: bool,
    pub session: u8,
    pub unlocked: bool,
    pub seed_outstanding: bool,
    /// Current value of [`WRITABLE_CODING_DID`].
    pub coding: Vec<u8>,
    /// Routine id -> status (0 idle, 1 running, 2 completed).
    pub routines: Vec<(u16, u8)>,
    /// Last commanded IO-control state per actuator DID.
    pub io_states: Vec<(u16, Vec<u8>)>,
    /// ControlDTCSetting (0x85): 0x01 on, 0x02 off.
    pub dtc_setting: u8,
    /// Last CommunicationControl (0x28) control type.
    pub comm_control: u8,
}

impl SimEcu {
    fn new(profile: &'static EcuProfile) -> Self {
        SimEcu {
            profile,
            dtcs_cleared: false,
            session: SESSION_DEFAULT,
            unlocked: false,
            seed_outstanding: false,
            coding: DEFAULT_CODING.to_vec(),
            routines: Vec::new(),
            io_states: Vec::new(),
            dtc_setting: 0x01,
            comm_control: 0x00,
        }
    }

    fn reset(&mut self) {
        self.session = SESSION_DEFAULT;
        self.unlocked = false;
        self.seed_outstanding = false;
        self.routines.iter_mut().for_each(|(_, s)| *s = 0);
        self.io_states.clear();
        self.dtc_setting = 0x01;
        self.comm_control = 0x00;
    }

    fn io_state(&self, did: u16) -> Option<&[u8]> {
        self.io_states
            .iter()
            .find(|(d, _)| *d == did)
            .map(|(_, s)| s.as_slice())
    }

    fn set_io_state(&mut self, did: u16, state: Vec<u8>) {
        if let Some((_, s)) = self.io_states.iter_mut().find(|(d, _)| *d == did) {
            *s = state;
        } else {
            self.io_states.push((did, state));
        }
    }

    fn clear_io_state(&mut self, did: u16) {
        self.io_states.retain(|(d, _)| *d != did);
    }

    fn set_routine(&mut self, rid: u16, status: u8) {
        if let Some((_, s)) = self.routines.iter_mut().find(|(id, _)| *id == rid) {
            *s = status;
        } else {
            self.routines.push((rid, status));
        }
    }

    fn routine_status(&self, rid: u16) -> u8 {
        self.routines
            .iter()
            .find(|(id, _)| *id == rid)
            .map(|(_, s)| *s)
            .unwrap_or(0)
    }
}

fn ascii_field(text: &str, len: usize, pad: u8) -> Vec<u8> {
    let mut out = vec![pad; len];
    let bytes = text.as_bytes();
    let n = bytes.len().min(len);
    out[..n].copy_from_slice(&bytes[..n]);
    out
}

fn sim_serial(brand: &BrandProfile, ecu: &SimEcu) -> Vec<u8> {
    let mut h1: u32 = 0x811C_9DC5;
    let mut h2: u32 = 0x0100_0193;
    for b in brand.id.bytes().chain(ecu.profile.name.bytes()) {
        h1 = (h1 ^ b as u32).wrapping_mul(0x0100_0193);
        h2 = (h2 ^ (b as u32).rotate_left(3)).wrapping_mul(0x0100_0193);
    }
    format!("{h1:08X}{h2:08X}").into_bytes()
}

/// Simulated value for one ReadDataByIdentifier (0x22) DID.
/// Raw DID record bytes for the live-data signal DIDs in
/// [`crate::signals::SIGNAL_CATALOG`]. Values drift slightly with `tick`
/// (one increment per UDS request) so repeated reads look alive.
pub fn sim_signal_raw(did: u16, tick: u32) -> Option<Vec<u8>> {
    let rpm: u16 = 780 + (tick % 12) as u16 * 15;
    let coolant: u8 = (89 + (tick % 3) as u8).saturating_add(40);
    let voltage: u16 = 14100 - (tick % 4) as u16 * 10;
    match did {
        0x2001 => Some((rpm * 4).to_be_bytes().to_vec()),
        0x2002 => Some(vec![coolant]),
        0x2003 => Some(vec![24 + 40]),
        0x2004 => Some(vec![38]), // ~14.9% throttle
        0x2005 => Some(vec![0]),  // vehicle speed, standstill
        0x2006 => Some(vec![56]), // ~22% load
        0x2007 => Some(vec![158]), // ~62% fuel level
        0x2008 => Some(voltage.to_be_bytes().to_vec()),
        0x2009 => Some(vec![22 + 40]),
        0x200A => Some(350u16.to_be_bytes().to_vec()), // 3.50 bar
        0x200B => Some(1250u16.to_be_bytes().to_vec()), // 12.50 mg/stroke
        0x200C => Some(vec![0]), // brake pedal released
        _ => None,
    }
}

fn sim_did_value(ecu: &SimEcu, brand: &BrandProfile, did: u16, tick: u32) -> Option<Vec<u8>> {
    let id_upper = brand.id.to_ascii_uppercase();
    let ecu_short: String = ecu
        .profile
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect::<String>()
        .to_ascii_uppercase();
    match did {
        0xF186 => Some(vec![ecu.session]),
        0xF187 => Some(ascii_field(&format!("OL-{id_upper}-PN"), 16, b'0')),
        0xF188 => Some(ascii_field(
            &format!("SW-{id_upper}-{ecu_short}"),
            16,
            b'0',
        )),
        0xF189 => Some(ascii_field("01.0", 4, b' ')),
        0xF18A => Some(ascii_field("OPENLAUNCH-SIM", 16, b' ')),
        0xF18C => Some(sim_serial(brand, ecu)),
        0xF190 => Some(brand.vin.as_bytes().to_vec()),
        0xF193 => Some(ascii_field("H1.0", 4, b' ')),
        0xF195 => Some(ascii_field("S1.0", 4, b' ')),
        0xF197 => Some(ascii_field(ecu.profile.name, 20, b' ')),
        WRITABLE_CODING_DID => Some(ecu.coding.clone()),
        _ => sim_signal_raw(did, tick),
    }
}

fn sim_dtc_by_code<'a>(
    brand: &'a BrandProfile,
    code: &str,
) -> Option<(usize, &'a (&'static str, &'static str))> {
    brand
        .dtcs
        .iter()
        .enumerate()
        .find(|(_, (c, _))| c.eq_ignore_ascii_case(code))
}

/// Simulated DTC snapshot record data (record number 0x01), using snapshot
/// DIDs `0x01xx` whose low byte is the matching OBD Mode 01 PID:
/// `[count, DID hi, DID lo, value...]`.
fn sim_dtc_snapshot(dtc_index: usize) -> Vec<u8> {
    let i = dtc_index as u8;
    let load = 45u8.saturating_add(i.saturating_mul(5));
    let coolant = 72u8.saturating_add(i.saturating_mul(3)) + 40;
    let rpm: u16 = 1450 + dtc_index as u16 * 120;
    let speed = 42u8.saturating_add(i.saturating_mul(4));
    let mut out = vec![0x04];
    out.extend_from_slice(&[0x01, 0x04, load]);
    out.extend_from_slice(&[0x01, 0x05, coolant]);
    out.extend_from_slice(&[0x01, 0x0C]);
    out.extend_from_slice(&rpm.wrapping_mul(4).to_be_bytes());
    out.extend_from_slice(&[0x01, 0x0D, speed]);
    out
}

/// Simulated extended data record (record number 0x01):
/// `[occurrence_counter, aging_counter, odometer_km u32 BE, battery_mv u16 BE]`.
fn sim_dtc_ext_data(dtc_index: usize) -> Vec<u8> {
    let occurrence = 3u8.saturating_add(dtc_index as u8);
    let aging = 15u8.saturating_sub(dtc_index as u8);
    let odometer: u32 = 123_456 + dtc_index as u32 * 1_250;
    let battery_mv: u16 = 14_100 - dtc_index as u16 * 150;
    let mut out = vec![occurrence, aging];
    out.extend_from_slice(&odometer.to_be_bytes());
    out.extend_from_slice(&battery_mv.to_be_bytes());
    out
}

fn handle_uds(
    ecu: &mut SimEcu,
    brand: &BrandProfile,
    payload: &[u8],
    tick: u32,
) -> Result<Vec<u8>> {
    let sid = payload[0];
    let resp = match sid {
        0x10 => {
            if payload.len() < 2 {
                nrc(0x10, 0x13)
            } else {
                let sub = payload[1];
                if sub == SESSION_DEFAULT || sub == SESSION_EXTENDED {
                    ecu.session = sub;
                    ecu.unlocked = false;
                    ecu.seed_outstanding = false;
                    vec![0x50, sub]
                } else {
                    nrc(0x10, 0x12)
                }
            }
        }
        0x3E => {
            if payload.len() < 2 {
                nrc(0x3E, 0x13)
            } else {
                vec![0x7E, payload[1]]
            }
        }
        0x11 => {
            if payload.len() < 2 {
                nrc(0x11, 0x13)
            } else {
                match payload[1] {
                    RESET_HARD | RESET_KEY_OFF_ON | RESET_SOFT => {
                        let sub = payload[1];
                        ecu.reset();
                        vec![0x51, sub]
                    }
                    _ => nrc(0x11, 0x12),
                }
            }
        }
        0x22 => {
            if payload.len() < 3 || !(payload.len() - 1).is_multiple_of(2) {
                nrc(0x22, 0x13)
            } else {
                // One or more DIDs: answer every record in request order.
                // Any unknown DID rejects the whole request (0x31).
                let mut r = vec![0x62];
                let mut failed = false;
                for pair in payload[1..].as_chunks::<2>().0 {
                    let did = u16::from_be_bytes([pair[0], pair[1]]);
                    match sim_did_value(ecu, brand, did, tick) {
                        Some(value) => {
                            r.extend_from_slice(pair);
                            r.extend_from_slice(&value);
                        }
                        None => {
                            failed = true;
                            break;
                        }
                    }
                }
                if failed {
                    nrc(0x22, 0x31)
                } else {
                    r
                }
            }
        }
        0x21 => {
            // ReadDataByLocalIdentifier (legacy/KWP local record read):
            // one synthetic record for local id 0x61, shaped like a
            // battery-health value (16-bit 7995 -> 79.95 % at /100).
            if payload.len() != 2 {
                nrc(0x21, 0x13)
            } else {
                match payload[1] {
                    0x61 => vec![0x61, 0x61, 0x1F, 0x3B],
                    _ => nrc(0x21, 0x31),
                }
            }
        }
        0x28 => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x28, 0x7F)
            } else if payload.len() < 3 {
                nrc(0x28, 0x13)
            } else {
                let control = payload[1];
                let comm_type = payload[2];
                if control <= 0x03 && (1..=3).contains(&comm_type) {
                    ecu.comm_control = control;
                    vec![0x68, control]
                } else {
                    nrc(0x28, 0x12)
                }
            }
        }
        0x2F => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x2F, 0x7F)
            } else if !ecu.unlocked {
                nrc(0x2F, 0x33)
            } else if payload.len() < 4 {
                nrc(0x2F, 0x13)
            } else {
                let did = u16::from_be_bytes([payload[1], payload[2]]);
                let control = payload[3];
                let state = &payload[4..];
                match io_control_meta(did) {
                    None => nrc(0x2F, 0x31),
                    Some((_, max)) => match control {
                        0x00 => {
                            ecu.clear_io_state(did);
                            vec![0x6F, payload[1], payload[2], 0x00]
                        }
                        0x01 => {
                            ecu.set_io_state(did, vec![0]);
                            vec![0x6F, payload[1], payload[2], 0x01, 0x00]
                        }
                        0x02 => {
                            let current = ecu.io_state(did).map(|s| s.to_vec()).unwrap_or(vec![0]);
                            let mut r = vec![0x6F, payload[1], payload[2], 0x02];
                            r.extend_from_slice(&current);
                            r
                        }
                        0x03 => {
                            if state.len() != 1 {
                                nrc(0x2F, 0x13)
                            } else if state[0] > max {
                                nrc(0x2F, 0x31)
                            } else {
                                ecu.set_io_state(did, state.to_vec());
                                let mut r = vec![0x6F, payload[1], payload[2], 0x03];
                                r.extend_from_slice(state);
                                r
                            }
                        }
                        _ => nrc(0x2F, 0x12),
                    },
                }
            }
        }
        0x2E => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x2E, 0x7F)
            } else if !ecu.unlocked {
                nrc(0x2E, 0x33)
            } else if payload.len() < 4 {
                nrc(0x2E, 0x13)
            } else {
                let did = u16::from_be_bytes([payload[1], payload[2]]);
                if did == WRITABLE_CODING_DID {
                    ecu.coding = payload[3..].to_vec();
                    vec![0x6E, payload[1], payload[2]]
                } else {
                    nrc(0x2E, 0x31)
                }
            }
        }
        0x27 => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x27, 0x7F)
            } else {
                match payload.get(1).copied() {
                    Some(0x01) => {
                        ecu.seed_outstanding = true;
                        ecu.unlocked = false;
                        let mut r = vec![0x67, 0x01];
                        r.extend_from_slice(&SIM_SEED);
                        r
                    }
                    Some(0x02) => {
                        if !ecu.seed_outstanding {
                            nrc(0x27, 0x24) // requiredSequenceError
                        } else {
                            let expected = sim_key_for_seed(&SIM_SEED);
                            if payload.get(2..) == Some(expected.as_slice()) {
                                ecu.seed_outstanding = false;
                                ecu.unlocked = true;
                                vec![0x67, 0x02]
                            } else {
                                nrc(0x27, 0x35) // invalidKey
                            }
                        }
                    }
                    _ => nrc(0x27, 0x12),
                }
            }
        }
        0x31 => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x31, 0x7F)
            } else if !ecu.unlocked {
                nrc(0x31, 0x33)
            } else if payload.len() < 4 {
                nrc(0x31, 0x13)
            } else {
                let sub = payload[1];
                let rid = u16::from_be_bytes([payload[2], payload[3]]);
                if routine_name(rid).is_none() {
                    if sub == 0x01 && payload.len() > 4 {
                        // Generic simulator slot for ODX-resolved SFD2
                        // challenge/token startRoutine payloads with option
                        // bytes (never used for real-ECU conformance claims).
                        vec![0x71, 0x01, payload[2], payload[3], 0x01]
                    } else {
                        nrc(0x31, 0x31)
                    }
                } else {
                    match sub {
                        0x01 => {
                            ecu.set_routine(rid, 1);
                            vec![0x71, 0x01, payload[2], payload[3], 0x01]
                        }
                        0x02 => {
                            ecu.set_routine(rid, 2);
                            vec![0x71, 0x02, payload[2], payload[3], 0x02]
                        }
                        0x03 => {
                            let status = ecu.routine_status(rid);
                            vec![0x71, 0x03, payload[2], payload[3], status]
                        }
                        _ => nrc(0x31, 0x12),
                    }
                }
            }
        }
        0x19 => {
            let sub = payload.get(1).copied().unwrap_or(0);
            match sub {
                // reportNumberOfDTCByStatusMask
                0x01 => {
                    if payload.len() < 3 {
                        nrc(0x19, 0x13)
                    } else {
                        let mask = payload[2];
                        let count = if ecu.dtcs_cleared {
                            0
                        } else if SIM_DTC_STATUS & mask != 0 {
                            brand.dtcs.len()
                        } else {
                            0
                        };
                        let mut r = vec![0x59, 0x01, 0xFF, 0x01];
                        r.extend_from_slice(&(count as u16).to_be_bytes());
                        r
                    }
                }
                // reportDTCByStatusMask
                0x02 => {
                    let mask = payload.get(2).copied().unwrap_or(0xFF);
                    let mut r = vec![0x59, 0x02, 0xFF];
                    if !ecu.dtcs_cleared && SIM_DTC_STATUS & mask != 0 {
                        for (code, _) in brand.dtcs {
                            r.extend_from_slice(&dtc::encode_uds(code, 0x2F)?);
                            r.push(SIM_DTC_STATUS);
                        }
                    }
                    r
                }
                // reportDTCSnapshotRecordByDTCNumber
                0x04 => {
                    if payload.len() < 6 {
                        nrc(0x19, 0x13)
                    } else {
                        let code = dtc::decode_uds(&payload[2..5])?;
                        let record = payload[5];
                        match sim_dtc_by_code(brand, &code) {
                            Some((idx, _))
                                if !ecu.dtcs_cleared && (record == 0x01 || record == 0xFF) =>
                            {
                                let mut r = vec![0x59, 0x04, payload[2], payload[3], payload[4], SIM_DTC_STATUS, record];
                                r.extend_from_slice(&sim_dtc_snapshot(idx));
                                r
                            }
                            _ => nrc(0x19, 0x31),
                        }
                    }
                }
                // reportDTCExtDataRecordByDTCNumber
                0x06 => {
                    if payload.len() < 6 {
                        nrc(0x19, 0x13)
                    } else {
                        let code = dtc::decode_uds(&payload[2..5])?;
                        let record = payload[5];
                        match sim_dtc_by_code(brand, &code) {
                            Some((idx, _))
                                if !ecu.dtcs_cleared && (record == 0x01 || record == 0xFF) =>
                            {
                                let mut r = vec![0x59, 0x06, payload[2], payload[3], payload[4], SIM_DTC_STATUS, record];
                                r.extend_from_slice(&sim_dtc_ext_data(idx));
                                r
                            }
                            _ => nrc(0x19, 0x31),
                        }
                    }
                }
                // reportSupportedDTC
                0x0A => {
                    let mut r = vec![0x59, 0x0A, 0xFF];
                    for (code, _) in brand.dtcs {
                        r.extend_from_slice(&dtc::encode_uds(code, 0x2F)?);
                        r.push(if ecu.dtcs_cleared { 0x00 } else { SIM_DTC_STATUS });
                    }
                    r
                }
                _ => nrc(0x19, 0x12),
            }
        }
        0x85 => {
            if ecu.session != SESSION_EXTENDED {
                nrc(0x85, 0x7F)
            } else if payload.len() < 2 {
                nrc(0x85, 0x13)
            } else {
                match payload[1] {
                    0x01 | 0x02 => {
                        ecu.dtc_setting = payload[1];
                        vec![0xC5, payload[1]]
                    }
                    _ => nrc(0x85, 0x12),
                }
            }
        }
        0x14 => {
            ecu.dtcs_cleared = true;
            vec![0x54]
        }
        0x29 => {
            // Minimal ISO 14229-1:2020 Authentication (APCE) simulator used
            // by the simulator-only SFD2 prepare/write test flow. Never used
            // as evidence of real-ECU authentication conformance.
            match payload.get(1).copied() {
                Some(0x00) => vec![0x69, 0x00, 0x00],
                Some(sub @ (0x01 | 0x02)) => {
                    match crate::uds::VerifyCertificateRequest::decode(payload) {
                        Ok(_) => crate::uds::VerifyCertificateResponse {
                            subfunction: sub,
                            return_value: 0x00,
                            ecu_challenge: vec![0x11, 0x22, 0x33, 0x44],
                            ephemeral_pub_key: vec![0x05, 0x06, 0x07, 0x08],
                        }
                        .encode()
                        .unwrap_or_else(|_| nrc(0x29, 0x13)),
                        Err(_) => nrc(0x29, 0x13),
                    }
                }
                Some(0x03) => match crate::uds::ProofOfOwnershipRequest::decode(payload) {
                    Ok(_) => vec![0x69, 0x03, 0x00],
                    Err(_) => nrc(0x29, 0x13),
                },
                Some(0x04) => match crate::uds::TransmitCertificateRequest::decode(payload) {
                    Ok(_) => vec![0x69, 0x04, 0x00],
                    Err(_) => nrc(0x29, 0x13),
                },
                Some(0x08) => vec![0x69, 0x08, 0x01],
                Some(_) => nrc(0x29, 0x12),
                None => nrc(0x29, 0x13),
            }
        }
        _ => nrc(sid, 0x11), // serviceNotSupported
    };
    Ok(resp)
}

/// PIDs the simulated engine ECU answers for generic OBD-II Mode 01.
/// The next-block markers (0x20, 0x40) make the supported-PID bitmaps chain
/// from 0x00 -> 0x20 -> 0x40 -> stop.
pub const SIM_OBD_PIDS: &[u8] = &[
    0x00, 0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11,
    0x13, 0x14, 0x15, 0x1C, 0x1F, 0x20, 0x21, 0x2C, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x3C,
    0x3F, 0x40, 0x41, 0x42, 0x46, 0x49, 0x4C, 0x4D, 0x4E, 0x51, 0x5C, 0x5E,
];

fn obd_supported_bitmap(base: u8) -> [u8; 4] {
    let mut bm = [0u8; 4];
    let next = base as u16 + 0x20;
    for &pid in SIM_OBD_PIDS {
        let pid16 = pid as u16;
        if pid16 > base as u16 && pid16 <= next {
            let idx = (pid16 - base as u16 - 1) as usize;
            bm[idx / 8] |= 0x80 >> (idx % 8);
        }
    }
    bm
}

fn be16(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

fn pct_byte(percent: u16) -> u8 {
    ((percent * 255 + 50) / 100).min(255) as u8
}

fn sim_calibration_id(brand: &BrandProfile) -> [u8; 16] {
    let mut out = [b'0'; 16];
    out[0] = b'O';
    out[1] = b'L';
    for (i, b) in brand.id.bytes().take(14).enumerate() {
        out[2 + i] = b.to_ascii_uppercase();
    }
    out
}

fn sim_cvn(brand: &BrandProfile) -> [u8; 4] {
    let mut out = [0u8; 4];
    for (i, b) in brand.id.bytes().enumerate() {
        out[i % 4] = out[i % 4].wrapping_add(b).wrapping_add(0x1D);
    }
    out
}

/// Simulated Mode 01 / Mode 02 PID data bytes (without the `41/42 <pid>` echo).
fn sim_obd_pid(
    pid: u8,
    tick: u32,
    brand: &BrandProfile,
    cleared: bool,
    freeze: bool,
) -> Option<Vec<u8>> {
    let dtc_count = if cleared { 0 } else { brand.dtcs.len().min(0x7f) as u8 };
    let mil = dtc_count > 0;
    let t = if freeze { 0 } else { tick };
    match pid {
        0x00 => Some(obd_supported_bitmap(0x00).to_vec()),
        0x01 => {
            // A: MIL + confirmed emission DTC count. B: spark ignition, common
            // monitors supported & complete (bits 4-6 = 0). C: supported
            // engine monitors (EGR, O2 heater, O2 sensor, evap, catalyst).
            // D: 1 = incomplete; after a clear all supported monitors are
            // incomplete until a drive cycle completes.
            let mut a = dtc_count;
            if mil {
                a |= 0x80;
            }
            let b = 0x07;
            let c = 0xE5;
            let d = if cleared { c } else { 0x00 };
            Some(vec![a, b, c, d])
        }
        0x03 => Some(vec![0x02, 0x00]),
        0x04 => {
            let load = if freeze { 45 } else { 22 };
            Some(vec![pct_byte(load)])
        }
        0x05 => {
            let temp: i32 = if freeze { 72 } else { 88 + (t % 3) as i32 };
            Some(vec![(temp + 40) as u8])
        }
        0x06 => Some(vec![0x80]),
        0x07 => Some(vec![0x82]),
        0x0A => Some(vec![110]), // 330 kPa gauge
        0x0B => Some(vec![101]),
        0x0C => {
            let rpm = if freeze { 1450 } else { 780 + (t % 12) * 15 };
            Some(be16((rpm * 4) as u16).to_vec())
        }
        0x0D => Some(vec![if freeze { 42 } else { 0 }]),
        0x0E => Some(vec![138]), // 5 deg BTDC
        0x0F => {
            let temp: i32 = if freeze { 18 } else { 24 };
            Some(vec![(temp + 40) as u8])
        }
        0x10 => {
            let maf_x100: u16 = if freeze { 1240 } else { 350 + (t % 10) as u16 * 4 };
            Some(be16(maf_x100).to_vec())
        }
        0x11 => Some(vec![pct_byte(if freeze { 28 } else { 15 })]),
        0x13 => Some(vec![0x03]), // Bank 1 Sensor 1 + Sensor 2
        0x14 => {
            let voltage_x200 = if freeze { 78 } else { 88 + (t % 5) as u8 * 2 };
            Some(vec![voltage_x200, 0x80])
        }
        0x15 => Some(vec![140, 0xFF]),
        0x1C => Some(vec![0x06]), // EOBD
        0x1F => Some(be16((1200 + t) as u16).to_vec()),
        0x20 => Some(obd_supported_bitmap(0x20).to_vec()),
        0x21 => Some(be16(if mil { 120 } else { 0 }).to_vec()),
        0x2C => Some(vec![pct_byte(if freeze { 20 } else { 0 })]),
        0x2E => Some(vec![0]),
        0x2F => Some(vec![pct_byte(62)]),
        0x30 => Some(vec![if cleared { 0 } else { 14 }]),
        0x31 => Some(be16(if cleared { 0 } else { 1520 }).to_vec()),
        0x32 => {
            let pa: i16 = if freeze { -120 } else { -80 };
            Some(pa.to_be_bytes().to_vec())
        }
        0x33 => Some(vec![101]),
        0x3C => {
            let temp: i32 = if freeze { 380 } else { 450 };
            Some(be16(((temp + 40) * 10) as u16).to_vec())
        }
        0x3F => {
            let temp: i32 = if freeze { 300 } else { 320 };
            Some(be16(((temp + 40) * 10) as u16).to_vec())
        }
        0x40 => Some(obd_supported_bitmap(0x40).to_vec()),
        0x41 => {
            let c = 0xE5;
            let d = if cleared { c } else { 0x00 };
            Some(vec![0x00, 0x07, c, d])
        }
        0x42 => {
            // 12-sample battery-test profile, 3 samples per stage:
            // resting 12.6 V, cranking dip 9.8 V, idle charge 14.2 V,
            // loaded charge 13.6 V. A 4-stage battery test with 3
            // samples per stage reads one clean profile.
            let mv: u16 = if freeze {
                13900
            } else {
                match t % 12 {
                    0..=2 => 12600,
                    3..=5 => 9800,
                    6..=8 => 14200,
                    _ => 13600,
                }
            };
            Some(be16(mv).to_vec())
        }
        0x46 => {
            let temp: i32 = if freeze { 18 } else { 22 };
            Some(vec![(temp + 40) as u8])
        }
        0x49 => Some(vec![pct_byte(if freeze { 30 } else { 15 })]),
        0x4C => Some(vec![pct_byte(if freeze { 28 } else { 15 })]),
        0x4D => Some(be16(if mil { 45 } else { 0 }).to_vec()),
        0x4E => Some(be16(if cleared { 0 } else { 3200 }).to_vec()),
        0x51 => Some(vec![0x01]), // gasoline
        0x5C => {
            let temp: i32 = if freeze { 80 } else { 95 };
            Some(vec![(temp + 40) as u8])
        }
        0x5E => {
            let lph_x20: u16 = if freeze { 32 } else { 24 + (t % 3) as u16 };
            Some(be16(lph_x20).to_vec())
        }
        _ => None,
    }
}

fn obd_dtc_pairs(brand: &BrandProfile) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(brand.dtcs.len() * 2);
    for (code, _) in brand.dtcs {
        out.extend_from_slice(&dtc::encode_sae(code)?);
    }
    Ok(out)
}

/// SAE J1979 handler (Modes 01, 02, 03, 04, 07, 09, 0A) for the simulator's
/// engine ECU.
/// Simulated Mode $06 monitor tests:
/// `(test_id, [(component_id, (min, max, value))])`.
pub type SimMode06Entry = (u8, (f64, f64, f64));

pub const SIM_MODE06_TESTS: &[(u8, &[SimMode06Entry])] = &[
    (
        0x01,
        &[
            (0x01, (-0.49609375, 0.49609375, 0.125)),
            (0x02, (-0.25, 0.375, 0.25)),
        ],
    ),
    (0x02, &[(0x01, (0.0, 0.25, 0.125))]),
    (
        0x04,
        &[
            (0x01, (-0.375, 0.375, 0.0)),
            (0x02, (-0.125, 0.25, -0.0625)),
            (0x03, (-0.25, 0.25, 0.24609375)),
        ],
    ),
];

fn handle_obd(ecu: &mut SimEcu, brand: &BrandProfile, payload: &[u8], tick: u32) -> Result<Vec<u8>> {
    let sid = payload[0];
    let cleared = ecu.dtcs_cleared;
    let resp = match sid {
        0x01 => {
            if payload.len() < 2 {
                nrc(0x01, 0x13)
            } else {
                let pid = payload[1];
                match sim_obd_pid(pid, tick, brand, cleared, false) {
                    Some(data) => {
                        let mut r = vec![0x41, pid];
                        r.extend_from_slice(&data);
                        r
                    }
                    None => nrc(0x01, 0x12),
                }
            }
        }
        0x02 => {
            if payload.len() < 3 {
                nrc(0x02, 0x13)
            } else {
                let pid = payload[1];
                if !cleared && pid == 0x02 {
                    let mut r = vec![0x42, 0x02];
                    r.extend_from_slice(&dtc::encode_sae(brand.dtcs[0].0)?);
                    r
                } else if !cleared && pid != 0x00 && pid != 0x20 && pid != 0x40 {
                    match sim_obd_pid(pid, 0, brand, cleared, true) {
                        Some(data) => {
                            let mut r = vec![0x42, pid];
                            r.extend_from_slice(&data);
                            r
                        }
                        None => nrc(0x02, 0x12),
                    }
                } else if pid == 0x02 {
                    // No freeze frame stored after a clear: PID 02 returns 0000.
                    vec![0x42, 0x02, 0x00, 0x00]
                } else {
                    nrc(0x02, 0x31)
                }
            }
        }
        0x03 => {
            let mut r = vec![0x43];
            if !cleared {
                r.extend_from_slice(&obd_dtc_pairs(brand)?);
            }
            r
        }
        0x04 => {
            ecu.dtcs_cleared = true;
            vec![0x44]
        }
        0x06 => {
            if payload.len() < 2 {
                nrc(0x06, 0x13)
            } else if payload[1] == 0x00 {
                let mut r = vec![0x46, 0x00];
                r.extend(SIM_MODE06_TESTS.iter().map(|(tid, _)| *tid));
                r
            } else if payload.len() < 3 {
                nrc(0x06, 0x13)
            } else {
                let tid = payload[1];
                let cid = payload[2];
                match SIM_MODE06_TESTS.iter().find(|(t, _)| *t == tid) {
                    None => nrc(0x06, 0x31),
                    Some((_, comps)) => {
                        if cid == 0x00 {
                            let mut r = vec![0x46, tid, 0x00];
                            r.extend(comps.iter().map(|(c, _)| *c));
                            r
                        } else {
                            match comps.iter().find(|(c, _)| *c == cid) {
                                Some((_, (min, max, value))) => {
                                    let mut r = vec![0x46, tid, cid];
                                    r.push(crate::obd::encode_mode06_limit(*min));
                                    r.push(crate::obd::encode_mode06_limit(*max));
                                    r.extend_from_slice(
                                        &crate::obd::encode_mode06_value(*value),
                                    );
                                    r
                                }
                                None => nrc(0x06, 0x31),
                            }
                        }
                    }
                }
            }
        }
        0x07 => {
            let mut r = vec![0x47];
            if !cleared {
                r.extend_from_slice(&obd_dtc_pairs(brand)?);
            }
            r
        }
        0x09 => {
            if payload.len() < 2 {
                nrc(0x09, 0x13)
            } else {
                match payload[1] {
                    0x00 => vec![0x49, 0x00, 0x54, 0x40, 0x00, 0x00],
                    0x02 => {
                        let mut r = vec![0x49, 0x02, 0x01];
                        r.extend_from_slice(brand.vin.as_bytes());
                        r
                    }
                    0x04 => {
                        let mut r = vec![0x49, 0x04, 0x01];
                        r.extend_from_slice(&sim_calibration_id(brand));
                        r
                    }
                    0x06 => {
                        let mut r = vec![0x49, 0x06, 0x01];
                        r.extend_from_slice(&sim_cvn(brand));
                        r
                    }
                    0x0A => {
                        let mut name = [b' '; 20];
                        let prefix = b"ECM-EngineControl";
                        name[..prefix.len()].copy_from_slice(prefix);
                        let mut r = vec![0x49, 0x0A, 0x01];
                        r.extend_from_slice(&name);
                        r
                    }
                    _ => nrc(0x09, 0x12),
                }
            }
        }
        0x0A => {
            let mut r = vec![0x4A];
            r.extend_from_slice(&obd_dtc_pairs(brand)?);
            r
        }
        _ => nrc(sid, 0x11),
    };
    Ok(resp)
}

pub struct MockTransport {
    brand: &'static BrandProfile,
    ecus: Vec<SimEcu>,
    inbox: VecDeque<Frame>,
    /// In-progress multi-frame request: (ECU index, reassembler).
    rx_request: Option<(usize, Reassembler)>,
    rx_response_override: Option<u32>,
    /// Current request arrived in CAN FD ISO-TP framing; answer in kind.
    rx_fd: bool,
    /// Counter that makes repeated Mode 01 reads return slightly changing
    /// live values (RPM, coolant, MAF, ...).
    obd_tick: u32,
    /// Counter that makes UDS live-signal DID reads drift per request.
    uds_tick: u32,
}

impl MockTransport {
    pub fn new(brand: &'static BrandProfile) -> Self {
        MockTransport {
            brand,
            ecus: brand.ecus.iter().map(SimEcu::new).collect(),
            inbox: VecDeque::new(),
            rx_request: None,
            rx_response_override: None,
            rx_fd: false,
            obd_tick: 0,
            uds_tick: 0,
        }
    }

    pub fn brand(&self) -> &'static BrandProfile {
        self.brand
    }

    fn respond(
        &mut self,
        idx: usize,
        payload: &[u8],
        response_override: Option<u32>,
    ) -> Result<Vec<Frame>> {
        let response_id = response_override.unwrap_or(self.ecus[idx].profile.response_id);
        let response = if payload.first().is_some_and(|sid| *sid <= 0x0A) {
            let tick = self.obd_tick;
            self.obd_tick = self.obd_tick.wrapping_add(1);
            let ecu = &mut self.ecus[idx];
            handle_obd(ecu, self.brand, payload, tick)?
        } else {
            let tick = self.uds_tick;
            self.uds_tick = self.uds_tick.wrapping_add(1);
            let ecu = &mut self.ecus[idx];
            handle_uds(ecu, self.brand, payload, tick)?
        };
        let encoded = if self.rx_fd {
            crate::isotp::encode_frames_fd(&response)?
        } else {
            encode_frames(&response)?
        };
        self.rx_fd = false;
        Ok(encoded
            .into_iter()
            .map(|data| Frame::standard(response_id, data))
            .collect())
    }

    fn handle(&mut self, frame: &Frame) -> Result<Vec<Frame>> {
        // Tester-side ISO-TP Flow Control on multi-frame responses is protocol
        // control traffic, not a UDS request: ignore it without error.
        if frame
            .data
            .first()
            .copied()
            .is_some_and(|b| matches!(b, 0x30..=0x32))
        {
            return Ok(Vec::new());
        }
        // Physical requests target a brand ECU by request id; the functional
        // OBD-II id 0x7DF is answered by the primary (engine) ECU.
        let idx = if let Some(idx) = self
            .ecus
            .iter()
            .position(|e| e.profile.request_id == frame.id)
        {
            idx
        } else if frame.id == 0x7DF && !frame.extended {
            0
        } else {
            return Ok(Vec::new());
        };
        let Some(first) = frame.data.first().copied() else {
            return Ok(Vec::new());
        };
        // CAN FD indicators: oversize frame, SF escape, or FF length escape.
        if frame.data.len() > 8
            || first == 0x00
            || (first >> 4 == 1 && frame.data.get(1) == Some(&0))
        {
            self.rx_fd = true;
        }
        match first >> 4 {
            // Single frame request.
            0 => {
                let payload = decode_single_frame(&frame.data)?;
                if payload.is_empty() {
                    return Ok(Vec::new());
                }
                let override_id = (frame.id == 0x7DF && !frame.extended).then_some(0x7E8);
                self.respond(idx, &payload, override_id)
            }
            // First frame of a multi-frame request: reply with Flow Control (CTS).
            1 => {
                let mut reassembler = Reassembler::new();
                let override_id = (frame.id == 0x7DF && !frame.extended).then_some(0x7E8);
                match reassembler.push(&frame.data)? {
                    Some(payload) => {
                        self.rx_request = None;
                        self.respond(idx, &payload, override_id)
                    }
                    None => {
                        self.rx_request = Some((idx, reassembler));
                        self.rx_response_override = override_id;
                        let response_id = override_id
                            .unwrap_or(self.ecus[idx].profile.response_id);
                        Ok(vec![Frame::standard(
                            response_id,
                            encode_flow_control(0, 0, 0),
                        )])
                    }
                }
            }
            // Consecutive frame: keep reassembling until complete.
            2 => {
                let Some((pending_idx, mut reassembler)) = self.rx_request.take() else {
                    return Err(Error::Protocol("consecutive frame without first frame".into()));
                };
                if pending_idx != idx {
                    self.rx_request = Some((pending_idx, reassembler));
                    return Err(Error::Protocol(
                        "consecutive frame on unexpected request id".into(),
                    ));
                }
                match reassembler.push(&frame.data)? {
                    Some(payload) => {
                        let override_id = self.rx_response_override.take();
                        self.respond(idx, &payload, override_id)
                    }
                    None => {
                        self.rx_request = Some((pending_idx, reassembler));
                        Ok(Vec::new())
                    }
                }
            }
            _ => Err(Error::Protocol("unexpected ISO-TP PCI on request".into())),
        }
    }
}

impl Transport for MockTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        for resp in self.handle(frame)? {
            self.inbox.push_back(resp);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inbox.pop_front())
    }
}

impl crate::auto_detect::AutoTransport for MockTransport {
    fn prepare_auto_phase(&mut self, _phase: crate::auto_detect::AutoPhase) -> Result<()> {
        // The in-memory simulator is protocol-agnostic; CAN phases issue
        // their probes against the same mock ECU.
        Ok(())
    }
}
