//! Strictly passive (`listen-only`, zero TX) diagnostic traffic learner.
//!
//! `sniff-learn` observes a live CAN bus (SocketCAN receive-only, Lawicel
//! SLCAN `L` listen-only mode, or ELM327/STN `ATMA` monitor mode) or replays
//! a `candump`/`.jsonl` capture offline. It reassembles ISO-TP `SF/FF/CF`
//! messages for both tester requests and ECU responses and extracts real
//! ECU request/response pairs, `0x22 -> 0x62` DIDs, `0x19 -> 0x59` DTCs,
//! `0x14 -> 0x54` clear masks, `0x2E -> 0x6E` writes (with byte diffs against
//! the previous `0x22` read), `0x2F -> 0x6F` IO controls, `0x31 -> 0x71`
//! routines, `0x27 -> 0x67` seed/key exchanges and `0x7F` NRCs.
//!
//! Learned candidates are stored in `data/learned_overlay.sqlite`, separate
//! from `data/openlaunch_unified.sqlite` (which is never modified), and every
//! row is permanently written with `vehicle_verified = 0`,
//! `confidence = 'passive_wire_capture'` and `source = 'sniff_learn:<tool>'`.

use crate::json::Json;
use crate::transport::{Error, Frame, Result};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Default gitignored learned overlay database path.
pub const DEFAULT_LEARNED_OVERLAY: &str = "data/learned_overlay.sqlite";
/// Fixed confidence marker for passively observed records.
pub const PASSIVE_CONFIDENCE: &str = "passive_wire_capture";

/// Direction hint for a captured frame. `Unknown` is the normal passive
/// wire-sniff case (both directions share the bus without metadata).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDir {
    Tx,
    Rx,
    Unknown,
}

/// One passively observed CAN frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassiveFrame {
    pub ts_us: Option<u64>,
    pub can_id: u32,
    pub extended: bool,
    pub data: Vec<u8>,
    pub dir: FrameDir,
}

impl PassiveFrame {
    pub fn from_transport(frame: &Frame, dir: FrameDir, ts_us: Option<u64>) -> Self {
        PassiveFrame {
            ts_us,
            can_id: frame.id,
            extended: frame.extended,
            data: frame.data.clone(),
            dir,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EcuPair {
    pub request_id: u32,
    pub response_id: u32,
    pub extended: bool,
    pub frames: usize,
    pub requests: usize,
    pub responses: usize,
    pub observed_request: bool,
    pub observed_response: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DidObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub did: u16,
    pub data: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub subfunction: u8,
    pub code: String,
    pub base_code: String,
    pub full_code: String,
    pub failure_type: Option<u8>,
    pub status: u8,
    pub freeze_frame: bool,
    pub raw: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearMaskObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub mask: Vec<u8>,
    pub response: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteDiff {
    pub offset: usize,
    pub before: Option<u8>,
    pub after: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub did: u16,
    pub prior_data: Option<Vec<u8>>,
    pub new_data: Vec<u8>,
    pub diff: Vec<ByteDiff>,
    pub response: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoControlObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub did: u16,
    pub control_parameter: u8,
    pub control_option: Vec<u8>,
    pub control_status: Vec<u8>,
    pub request_payload: Vec<u8>,
    pub response_payload: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutineObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub rid: u16,
    pub control_type: u8,
    pub option_record: Vec<u8>,
    pub status: u8,
    pub response_data: Vec<u8>,
    pub response_payload: Vec<u8>,
    pub matched_request: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedKeyObservation {
    pub request_id: u32,
    pub response_id: Option<u32>,
    pub extended: bool,
    pub level: u8,
    pub seed: Option<Vec<u8>>,
    pub key: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NrcObservation {
    pub request_id: Option<u32>,
    pub response_id: u32,
    pub extended: bool,
    pub service: u8,
    pub nrc: u8,
    pub did: Option<u16>,
    pub matched_request: bool,
}

/// Extracted candidate set from a passive capture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassiveAnalysis {
    pub frames: usize,
    pub isotp_messages: usize,
    pub malformed_frames: usize,
    pub ignored_frames: usize,
    pub pairs: Vec<EcuPair>,
    pub dids: Vec<DidObservation>,
    pub dtcs: Vec<DtcObservation>,
    pub clear_masks: Vec<ClearMaskObservation>,
    pub writes: Vec<WriteObservation>,
    pub io_controls: Vec<IoControlObservation>,
    pub routines: Vec<RoutineObservation>,
    pub seed_keys: Vec<SeedKeyObservation>,
    pub nrcs: Vec<NrcObservation>,
}

impl PassiveAnalysis {
    /// Combine two independent capture analyses (used by `capture-summary`
    /// over a directory of session files).
    pub fn merge(&mut self, other: PassiveAnalysis) {
        self.frames += other.frames;
        self.isotp_messages += other.isotp_messages;
        self.malformed_frames += other.malformed_frames;
        self.ignored_frames += other.ignored_frames;
        for pair in other.pairs {
            if let Some(existing) = self
                .pairs
                .iter_mut()
                .find(|p| {
                    p.request_id == pair.request_id
                        && p.response_id == pair.response_id
                        && p.extended == pair.extended
                })
            {
                existing.frames += pair.frames;
                existing.requests += pair.requests;
                existing.responses += pair.responses;
                existing.observed_request |= pair.observed_request;
                existing.observed_response |= pair.observed_response;
            } else {
                self.pairs.push(pair);
            }
        }
        self.dids.extend(other.dids);
        self.dtcs.extend(other.dtcs);
        self.clear_masks.extend(other.clear_masks);
        self.writes.extend(other.writes);
        self.io_controls.extend(other.io_controls);
        self.routines.extend(other.routines);
        self.seed_keys.extend(other.seed_keys);
        self.nrcs.extend(other.nrcs);
    }

    /// JSON representation shared by `sniff-learn` and `capture-summary`.
    pub fn to_json(&self) -> Json {
        let ecus: Vec<Json> = self
            .pairs
            .iter()
            .map(|p| {
                let req_hex = format_can_id(p.request_id, p.extended);
                let resp_hex = format_can_id(p.response_id, p.extended);
                Json::Object(vec![
                    ("tx".into(), Json::String(req_hex.clone())),
                    ("rx".into(), Json::String(resp_hex.clone())),
                    ("tx_id".into(), Json::String(req_hex.clone())),
                    ("rx_id".into(), Json::String(resp_hex.clone())),
                    ("tx_id_hex".into(), Json::String(req_hex.clone())),
                    ("rx_id_hex".into(), Json::String(resp_hex.clone())),
                    ("tx_id_num".into(), Json::Number(f64::from(p.request_id))),
                    ("rx_id_num".into(), Json::Number(f64::from(p.response_id))),
                    ("request_id".into(), Json::String(req_hex)),
                    ("response_id".into(), Json::String(resp_hex)),
                    ("extended".into(), Json::Bool(p.extended)),
                    ("frames".into(), Json::Number(p.frames as f64)),
                    ("requests".into(), Json::Number(p.requests as f64)),
                    ("responses".into(), Json::Number(p.responses as f64)),
                    ("observed_request".into(), Json::Bool(p.observed_request)),
                    ("observed_response".into(), Json::Bool(p.observed_response)),
                ])
            })
            .collect();
        let dids: Vec<Json> = self
            .dids
            .iter()
            .map(|d| {
                let id = format!("{:04X}", d.did);
                Json::Object(vec![
                    ("id".into(), Json::String(id.clone())),
                    ("did".into(), Json::String(id)),
                    ("data_hex".into(), Json::String(hex_compact(&d.data))),
                    ("request_id".into(), opt_id_json(d.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(d.response_id, d.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(d.matched_request)),
                ])
            })
            .collect();
        let dtcs: Vec<Json> = self
            .dtcs
            .iter()
            .map(|d| {
                Json::Object(vec![
                    ("code".into(), Json::String(d.code.clone())),
                    ("base_code".into(), Json::String(d.base_code.clone())),
                    ("full_code".into(), Json::String(d.full_code.clone())),
                    (
                        "failure_type".into(),
                        d.failure_type
                            .map(|v| Json::String(format!("0x{v:02X}")))
                            .unwrap_or(Json::Null),
                    ),
                    ("status".into(), Json::String(format!("0x{:02X}", d.status))),
                    ("status_byte".into(), Json::Number(f64::from(d.status))),
                    (
                        "subfunction".into(),
                        Json::String(format!("0x{:02X}", d.subfunction)),
                    ),
                    ("freeze_frame".into(), Json::Bool(d.freeze_frame)),
                    ("raw_hex".into(), Json::String(hex_compact(&d.raw))),
                    ("request_id".into(), opt_id_json(d.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(d.response_id, d.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(d.matched_request)),
                ])
            })
            .collect();
        let clear_masks: Vec<Json> = self
            .clear_masks
            .iter()
            .map(|c| {
                Json::Object(vec![
                    ("mask_hex".into(), Json::String(hex_compact(&c.mask))),
                    (
                        "response_hex".into(),
                        Json::String(hex_compact(&c.response)),
                    ),
                    ("request_id".into(), opt_id_json(c.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(c.response_id, c.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(c.matched_request)),
                ])
            })
            .collect();
        let writes: Vec<Json> = self
            .writes
            .iter()
            .map(|w| {
                let diff_entries: Vec<Json> = w
                    .diff
                    .iter()
                    .map(|d| {
                        Json::Object(vec![
                            ("offset".into(), Json::Number(d.offset as f64)),
                            (
                                "before".into(),
                                d.before
                                    .map(|b| Json::String(format!("{b:02X}")))
                                    .unwrap_or(Json::Null),
                            ),
                            (
                                "after".into(),
                                d.after
                                    .map(|b| Json::String(format!("{b:02X}")))
                                    .unwrap_or(Json::Null),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("did".into(), Json::String(format!("{:04X}", w.did))),
                    (
                        "prior_data_hex".into(),
                        w.prior_data
                            .as_ref()
                            .map(|v| Json::String(hex_compact(v)))
                            .unwrap_or(Json::Null),
                    ),
                    (
                        "new_data_hex".into(),
                        Json::String(hex_compact(&w.new_data)),
                    ),
                    ("diff".into(), Json::Array(diff_entries)),
                    (
                        "diff_count".into(),
                        Json::Number(w.diff.len() as f64),
                    ),
                    (
                        "response_hex".into(),
                        Json::String(hex_compact(&w.response)),
                    ),
                    ("request_id".into(), opt_id_json(w.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(w.response_id, w.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(w.matched_request)),
                ])
            })
            .collect();
        let io_controls: Vec<Json> = self
            .io_controls
            .iter()
            .map(|io| {
                Json::Object(vec![
                    ("did".into(), Json::String(format!("{:04X}", io.did))),
                    (
                        "control_parameter".into(),
                        Json::String(format!("0x{:02X}", io.control_parameter)),
                    ),
                    (
                        "control_name".into(),
                        Json::String(io_control_name(io.control_parameter).to_string()),
                    ),
                    (
                        "control_option_hex".into(),
                        Json::String(hex_compact(&io.control_option)),
                    ),
                    (
                        "control_status_hex".into(),
                        Json::String(hex_compact(&io.control_status)),
                    ),
                    (
                        "request_hex".into(),
                        Json::String(hex_compact(&io.request_payload)),
                    ),
                    (
                        "response_hex".into(),
                        Json::String(hex_compact(&io.response_payload)),
                    ),
                    ("request_id".into(), opt_id_json(io.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(io.response_id, io.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(io.matched_request)),
                ])
            })
            .collect();
        let routines: Vec<Json> = self
            .routines
            .iter()
            .map(|r| {
                Json::Object(vec![
                    ("routine_id".into(), Json::String(format!("{:04X}", r.rid))),
                    ("id".into(), Json::String(format!("{:04X}", r.rid))),
                    (
                        "control_type".into(),
                        Json::String(format!("0x{:02X}", r.control_type)),
                    ),
                    (
                        "control_name".into(),
                        Json::String(routine_control_name(r.control_type).to_string()),
                    ),
                    (
                        "option_record_hex".into(),
                        Json::String(hex_compact(&r.option_record)),
                    ),
                    ("status".into(), Json::String(format!("0x{:02X}", r.status))),
                    ("status_byte".into(), Json::Number(f64::from(r.status))),
                    (
                        "status_name".into(),
                        Json::String(routine_status_name(r.status).to_string()),
                    ),
                    (
                        "response_data_hex".into(),
                        Json::String(hex_compact(&r.response_data)),
                    ),
                    (
                        "response_hex".into(),
                        Json::String(hex_compact(&r.response_payload)),
                    ),
                    ("request_id".into(), opt_id_json(r.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(r.response_id, r.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(r.matched_request)),
                ])
            })
            .collect();
        let seed_keys: Vec<Json> = self
            .seed_keys
            .iter()
            .map(|s| {
                Json::Object(vec![
                    ("level".into(), Json::String(format!("0x{:02X}", s.level))),
                    (
                        "seed_hex".into(),
                        s.seed
                            .as_ref()
                            .map(|v| Json::String(hex_compact(v)))
                            .unwrap_or(Json::Null),
                    ),
                    (
                        "key_hex".into(),
                        s.key
                            .as_ref()
                            .map(|v| Json::String(hex_compact(v)))
                            .unwrap_or(Json::Null),
                    ),
                    (
                        "request_id".into(),
                        Json::String(format_can_id(s.request_id, s.extended)),
                    ),
                    (
                        "response_id".into(),
                        s.response_id
                            .map(|id| Json::String(format_can_id(id, s.extended)))
                            .unwrap_or(Json::Null),
                    ),
                    (
                        "offline_analysis_only".into(),
                        Json::Bool(true),
                    ),
                ])
            })
            .collect();
        let nrcs: Vec<Json> = self
            .nrcs
            .iter()
            .map(|n| {
                Json::Object(vec![
                    ("service".into(), Json::String(format!("0x{:02X}", n.service))),
                    ("service_byte".into(), Json::Number(f64::from(n.service))),
                    ("nrc".into(), Json::String(format!("0x{:02X}", n.nrc))),
                    ("code".into(), Json::String(format!("0x{:02X}", n.nrc))),
                    ("nrc_byte".into(), Json::Number(f64::from(n.nrc))),
                    (
                        "nrc_name".into(),
                        Json::String(nrc_name(n.nrc).to_string()),
                    ),
                    (
                        "did".into(),
                        n.did
                            .map(|d| Json::String(format!("{d:04X}")))
                            .unwrap_or(Json::Null),
                    ),
                    ("request_id".into(), opt_id_json(n.request_id)),
                    (
                        "response_id".into(),
                        Json::String(format_can_id(n.response_id, n.extended)),
                    ),
                    ("matched_request".into(), Json::Bool(n.matched_request)),
                ])
            })
            .collect();
        Json::Object(vec![
            ("frames".into(), Json::Number(self.frames as f64)),
            (
                "isotp_messages".into(),
                Json::Number(self.isotp_messages as f64),
            ),
            (
                "malformed_frames".into(),
                Json::Number(self.malformed_frames as f64),
            ),
            (
                "ignored_frames".into(),
                Json::Number(self.ignored_frames as f64),
            ),
            (
                "counts".into(),
                Json::Object(vec![
                    ("ecus".into(), Json::Number(ecus.len() as f64)),
                    ("dids".into(), Json::Number(dids.len() as f64)),
                    ("dtcs".into(), Json::Number(dtcs.len() as f64)),
                    (
                        "clear_masks".into(),
                        Json::Number(clear_masks.len() as f64),
                    ),
                    ("writes".into(), Json::Number(writes.len() as f64)),
                    (
                        "io_controls".into(),
                        Json::Number(io_controls.len() as f64),
                    ),
                    ("routines".into(), Json::Number(routines.len() as f64)),
                    ("seed_keys".into(), Json::Number(seed_keys.len() as f64)),
                    ("nrcs".into(), Json::Number(nrcs.len() as f64)),
                ]),
            ),
            ("ecus".into(), Json::Array(ecus.clone())),
            ("ecu_pairs".into(), Json::Array(ecus)),
            ("dids".into(), Json::Array(dids.clone())),
            ("positive_dids".into(), Json::Array(dids)),
            ("dtcs".into(), Json::Array(dtcs.clone())),
            ("positive_dtcs".into(), Json::Array(dtcs)),
            ("clear_masks".into(), Json::Array(clear_masks)),
            ("writes".into(), Json::Array(writes)),
            ("io_controls".into(), Json::Array(io_controls)),
            ("routines".into(), Json::Array(routines)),
            ("seed_keys".into(), Json::Array(seed_keys)),
            ("nrcs".into(), Json::Array(nrcs.clone())),
            ("nrc".into(), Json::Array(nrcs)),
        ])
    }
}

fn opt_id_json(id: Option<u32>) -> Json {
    id.map(|value| Json::String(format_can_id_auto(value)))
        .unwrap_or(Json::Null)
}

/// Format a CAN id using 3 hex digits for 11-bit ids and 8 for extended ids.
pub fn format_can_id_auto(id: u32) -> String {
    if id <= 0x7FF {
        format!("0x{id:03X}")
    } else {
        format!("0x{id:08X}")
    }
}

/// Format a CAN id with an explicit extended-frame flag.
pub fn format_can_id(id: u32, extended: bool) -> String {
    if extended || id > 0x7FF {
        format!("0x{id:08X}")
    } else {
        format!("0x{id:03X}")
    }
}

fn hex_compact(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

fn io_control_name(control: u8) -> &'static str {
    match control {
        0x00 => "returnControlToECU",
        0x01 => "resetToDefault",
        0x02 => "freezeCurrentState",
        0x03 => "shortTermAdjustment",
        _ => "unknown",
    }
}

fn routine_control_name(control: u8) -> &'static str {
    match control {
        0x01 => "startRoutine",
        0x02 => "stopRoutine",
        0x03 => "requestRoutineResults",
        _ => "unknown",
    }
}

fn routine_status_name(status: u8) -> &'static str {
    match status {
        0x00 | 0x01 => "success",
        0x02 => "inProgress",
        0x03 => "stopped",
        0x10 => "generalReject",
        0x11 => "serviceNotSupported",
        _ => "unknown",
    }
}

/// Standard UDS NRC name lookup.
pub fn nrc_name(code: u8) -> &'static str {
    match code {
        0x10 => "generalReject",
        0x11 => "serviceNotSupported",
        0x12 => "subFunctionNotSupported",
        0x13 => "incorrectMessageLengthOrInvalidFormat",
        0x14 => "responseTooLong",
        0x21 => "busyRepeatRequest",
        0x22 => "conditionsNotCorrect",
        0x24 => "requestSequenceError",
        0x25 => "noResponseFromSubnetComponent",
        0x26 => "failurePreventsExecutionOfRequestedAction",
        0x31 => "requestOutOfRange",
        0x33 => "securityAccessDenied",
        0x34 => "authenticationRequired",
        0x35 => "invalidKey",
        0x36 => "exceedNumberOfAttempts",
        0x37 => "requiredTimeDelayNotExpired",
        0x70 => "uploadDownloadNotAccepted",
        0x71 => "transferDataSuspended",
        0x72 => "generalProgrammingFailure",
        0x73 => "wrongBlockSequenceCounter",
        0x78 => "requestCorrectlyReceivedResponsePending",
        0x7E => "subFunctionNotSupportedInActiveSession",
        0x7F => "serviceNotSupportedInActiveSession",
        _ => "unknownNrc",
    }
}

#[derive(Clone, Debug)]
enum PendingContext {
    None,
    Did(u16),
    Dtc,
    Clear { mask: Vec<u8> },
    Write { did: u16, data: Vec<u8> },
    Io {
        did: u16,
        control: u8,
        option: Vec<u8>,
        payload: Vec<u8>,
    },
    Routine {
        rid: u16,
        control: u8,
        option: Vec<u8>,
        payload: Vec<u8>,
    },
    Seed { level: u8 },
}

#[derive(Clone, Debug)]
struct PendingRequest {
    request_id: u32,
    extended: bool,
    service: u8,
    context: PendingContext,
}

#[derive(Clone, Debug)]
struct ReassemblyState {
    expected: usize,
    data: Vec<u8>,
    next_seq: u8,
}

#[derive(Clone, Debug)]
struct ParsedDtcRecord {
    base_code: String,
    full_code: String,
    failure_type: Option<u8>,
    status: u8,
}

/// Passive ISO-TP + UDS state machine. Feed every observed frame with
/// [`push_frame`](Self::push_frame) and call [`finish`](Self::finish).
pub struct PassiveAnalyzer {
    result: PassiveAnalysis,
    pending: VecDeque<PendingRequest>,
    states: HashMap<(u32, bool), ReassemblyState>,
    id_frame_counts: HashMap<(u32, bool), usize>,
    pair_index: HashMap<(u32, u32, bool), usize>,
    did_last_by_ecu: HashMap<(u32, u16), Vec<u8>>,
    did_last_global: HashMap<u16, Vec<u8>>,
    seed_index: HashMap<(u32, u8), usize>,
}

impl Default for PassiveAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl PassiveAnalyzer {
    pub fn new() -> Self {
        PassiveAnalyzer {
            result: PassiveAnalysis::default(),
            pending: VecDeque::new(),
            states: HashMap::new(),
            id_frame_counts: HashMap::new(),
            pair_index: HashMap::new(),
            did_last_by_ecu: HashMap::new(),
            did_last_global: HashMap::new(),
            seed_index: HashMap::new(),
        }
    }

    /// Feed one captured CAN frame.
    pub fn push_frame(&mut self, frame: &PassiveFrame) {
        self.result.frames += 1;
        *self
            .id_frame_counts
            .entry((frame.can_id, frame.extended))
            .or_insert(0) += 1;
        if frame.data.is_empty() {
            self.result.malformed_frames += 1;
            return;
        }
        let pci = frame.data[0] >> 4;
        match pci {
            0x0 => {
                let len = (frame.data[0] & 0x0F) as usize;
                if len == 0 || 1 + len > frame.data.len() {
                    self.result.malformed_frames += 1;
                    return;
                }
                let payload = frame.data[1..1 + len].to_vec();
                self.result.isotp_messages += 1;
                self.handle_payload(
                    frame.can_id,
                    frame.extended,
                    frame.dir,
                    &payload,
                );
            }
            0x1 => {
                if frame.data.len() < 2 {
                    self.result.malformed_frames += 1;
                    return;
                }
                let total = (((frame.data[0] & 0x0F) as usize) << 8)
                    | frame.data[1] as usize;
                if total == 0 {
                    self.result.malformed_frames += 1;
                    return;
                }
                let mut data = frame.data[2..].to_vec();
                if data.len() >= total {
                    data.truncate(total);
                    self.result.isotp_messages += 1;
                    self.handle_payload(
                        frame.can_id,
                        frame.extended,
                        frame.dir,
                        &data,
                    );
                } else {
                    self.states.insert(
                        (frame.can_id, frame.extended),
                        ReassemblyState {
                            expected: total,
                            data,
                            next_seq: 1,
                        },
                    );
                }
            }
            0x2 => {
                let seq = frame.data[0] & 0x0F;
                let key = (frame.can_id, frame.extended);
                let mut completed: Option<Vec<u8>> = None;
                let mut failed = false;
                if let Some(state) = self.states.get_mut(&key) {
                    if seq != state.next_seq {
                        failed = true;
                        self.states.remove(&key);
                    } else {
                        state.data.extend_from_slice(&frame.data[1..]);
                        state.next_seq = (seq + 1) & 0x0F;
                        if state.data.len() >= state.expected {
                            let mut payload = std::mem::take(&mut state.data);
                            payload.truncate(state.expected);
                            self.states.remove(&key);
                            completed = Some(payload);
                        }
                    }
                } else {
                    failed = true;
                }
                if failed {
                    self.result.malformed_frames += 1;
                } else if let Some(payload) = completed {
                    self.result.isotp_messages += 1;
                    self.handle_payload(
                        frame.can_id,
                        frame.extended,
                        frame.dir,
                        &payload,
                    );
                }
            }
            0x3 => {
                self.result.ignored_frames += 1;
            }
            _ => {
                self.result.ignored_frames += 1;
            }
        }
    }

    /// Finish analysis and return extracted candidates.
    pub fn finish(mut self) -> PassiveAnalysis {
        self.pending.clear();
        self.states.clear();
        self.result
            .pairs
            .sort_by_key(|p| (p.request_id, p.response_id));
        self.result.dids.sort_by_key(|d| (d.request_id, d.response_id, d.did));
        self.result
            .dtcs
            .sort_by_key(|d| (d.request_id, d.response_id, d.code.clone()));
        self.result.routines.sort_by_key(|r| (r.request_id, r.response_id, r.rid));
        self.result
            .io_controls
            .sort_by_key(|io| (io.request_id, io.response_id, io.did));
        self.result.writes.sort_by_key(|w| (w.request_id, w.response_id, w.did));
        self.result
            .nrcs
            .sort_by_key(|n| (n.request_id, n.response_id, n.service, n.nrc));
        self.result
    }

    fn add_pair(
        &mut self,
        request_id: u32,
        request_ext: bool,
        response_id: u32,
        response_ext: bool,
        observed_request: bool,
        observed_response: bool,
    ) {
        let extended = request_ext || response_ext;
        let key = (request_id, response_id, extended);
        let req_frames = *self
            .id_frame_counts
            .get(&(request_id, request_ext))
            .unwrap_or(&0);
        let resp_frames = *self
            .id_frame_counts
            .get(&(response_id, response_ext))
            .unwrap_or(&0);
        if let Some(index) = self.pair_index.get(&key).copied() {
            let pair = &mut self.result.pairs[index];
            pair.frames = req_frames + resp_frames;
            if observed_request {
                pair.requests += 1;
                pair.observed_request = true;
            }
            if observed_response {
                pair.responses += 1;
                pair.observed_response = true;
            }
        } else {
            let index = self.result.pairs.len();
            self.pair_index.insert(key, index);
            self.result.pairs.push(EcuPair {
                request_id,
                response_id,
                extended,
                frames: req_frames + resp_frames,
                requests: usize::from(observed_request),
                responses: usize::from(observed_response),
                observed_request,
                observed_response,
            });
        }
    }

    fn push_pending(
        &mut self,
        request_id: u32,
        extended: bool,
        service: u8,
        context: PendingContext,
    ) {
        if self.pending.len() >= 256 {
            self.pending.pop_front();
        }
        self.pending.push_back(PendingRequest {
            request_id,
            extended,
            service,
            context,
        });
    }

    fn handle_request(
        &mut self,
        can_id: u32,
        extended: bool,
        payload: &[u8],
    ) {
        let sid = payload[0];
        let context = match sid {
            0x22 if payload.len() >= 3 => {
                PendingContext::Did(u16::from_be_bytes([payload[1], payload[2]]))
            }
            0x19 => PendingContext::Dtc,
            0x14 => PendingContext::Clear {
                mask: payload.get(1..).unwrap_or(&[]).to_vec(),
            },
            0x2E if payload.len() >= 3 => PendingContext::Write {
                did: u16::from_be_bytes([payload[1], payload[2]]),
                data: payload[3..].to_vec(),
            },
            0x2F if payload.len() >= 4 => PendingContext::Io {
                did: u16::from_be_bytes([payload[1], payload[2]]),
                control: payload[3],
                option: payload[4..].to_vec(),
                payload: payload.to_vec(),
            },
            0x31 if payload.len() >= 4 => PendingContext::Routine {
                rid: u16::from_be_bytes([payload[2], payload[3]]),
                control: payload[1],
                option: payload[4..].to_vec(),
                payload: payload.to_vec(),
            },
            0x27 if payload.len() >= 2 => {
                let raw_level = payload[1];
                if raw_level & 1 == 0 && payload.len() >= 2 {
                    let seed_level = raw_level.wrapping_sub(1);
                    let key = payload[2..].to_vec();
                    let observation_idx = self
                        .seed_index
                        .get(&(can_id, seed_level))
                        .copied();
                    if let Some(idx) = observation_idx {
                        if let Some(obs) = self.result.seed_keys.get_mut(idx) {
                            obs.key = Some(key);
                            if obs.response_id.is_none() {
                                obs.response_id = infer_response_id(can_id, extended);
                            }
                        }
                    } else {
                        let idx = self.result.seed_keys.len();
                        self.result.seed_keys.push(SeedKeyObservation {
                            request_id: can_id,
                            response_id: infer_response_id(can_id, extended),
                            extended,
                            level: seed_level,
                            seed: None,
                            key: Some(key),
                        });
                        self.seed_index.insert((can_id, seed_level), idx);
                    }
                }
                PendingContext::Seed { level: raw_level }
            }
            _ => PendingContext::None,
        };
        self.push_pending(can_id, extended, sid, context);
    }

    fn take_pending(
        &mut self,
        expected_service: u8,
        response_id: u32,
        extended: bool,
        did_hint: Option<u16>,
        rid_hint: Option<u16>,
        level_hint: Option<u8>,
    ) -> Option<PendingRequest> {
        let mut best: Option<(i32, usize)> = None;
        for (index, pending) in self.pending.iter().enumerate().rev() {
            if pending.service != expected_service {
                continue;
            }
            let mut score = 1;
            if pending.request_id == response_id {
                score += 10;
            }
            if response_id_matches_request_id(pending.request_id, response_id)
                && pending.extended == extended
            {
                score += 100;
            } else if response_id_matches_request_id(pending.request_id, response_id) {
                score += 80;
            }
            let context_match = match &pending.context {
                PendingContext::Did(did) => did_hint == Some(*did),
                PendingContext::Write { did, .. } => did_hint == Some(*did),
                PendingContext::Io { did, .. } => did_hint == Some(*did),
                PendingContext::Routine { rid, .. } => rid_hint == Some(*rid),
                PendingContext::Seed { level } => level_hint
                    .map(|l| (*level & 0x7F) == l || ((*level & 0x7F) & !1) == (l & !1))
                    .unwrap_or(false),
                _ => false,
            };
            if context_match {
                score += 50;
            }
            let replace = match best {
                None => true,
                Some((best_score, _)) => score > best_score,
            };
            if replace {
                best = Some((score, index));
            }
        }
        best.and_then(|(_, index)| self.pending.remove(index))
    }

    fn handle_payload(
        &mut self,
        can_id: u32,
        extended: bool,
        dir: FrameDir,
        payload: &[u8],
    ) {
        if payload.is_empty() {
            return;
        }
        let sid = payload[0];
        let is_response_sid = sid == 0x7F || (0x40..=0x7E).contains(&sid);
        let is_request = match dir {
            FrameDir::Tx => true,
            FrameDir::Rx => false,
            FrameDir::Unknown => !is_response_sid,
        };
        if is_request {
            self.handle_request(can_id, extended, payload);
        } else {
            self.handle_response(can_id, extended, payload);
        }
    }

    fn handle_response(
        &mut self,
        response_id: u32,
        extended: bool,
        payload: &[u8],
    ) {
        let sid = payload[0];
        if sid == 0x7F && payload.len() < 3 {
            self.result.malformed_frames += 1;
            return;
        }
        if !(sid == 0x7F || (0x40..=0x7E).contains(&sid)) {
            return;
        }
        let expected_service = if sid == 0x7F {
            payload[1]
        } else {
            sid - 0x40
        };
        let did_hint = if matches!(sid, 0x62 | 0x6E | 0x6F) && payload.len() >= 3 {
            Some(u16::from_be_bytes([payload[1], payload[2]]))
        } else {
            None
        };
        let rid_hint = if sid == 0x71 && payload.len() >= 4 {
            Some(u16::from_be_bytes([payload[2], payload[3]]))
        } else {
            None
        };
        let level_hint = if sid == 0x67 && payload.len() >= 2 {
            Some(payload[1] & 0x7F)
        } else {
            None
        };
        let matched = self.take_pending(
            expected_service,
            response_id,
            extended,
            did_hint,
            rid_hint,
            level_hint,
        );
        let request_id = matched
            .as_ref()
            .map(|p| p.request_id)
            .or_else(|| infer_request_id(response_id, extended));
        if let Some(req_id) = request_id {
            let req_ext = matched.as_ref().map(|p| p.extended).unwrap_or(extended);
            if matched.is_some() {
                self.add_pair(req_id, req_ext, response_id, extended, true, true);
            } else {
                self.add_pair(req_id, req_ext, response_id, extended, false, true);
            }
        }
        let matched_flag = matched.is_some();
        match sid {
            0x62 => {
                if payload.len() < 3 {
                    self.result.malformed_frames += 1;
                    return;
                }
                let did = u16::from_be_bytes([payload[1], payload[2]]);
                let data = payload[3..].to_vec();
                self.did_last_by_ecu
                    .insert((response_id, did), data.clone());
                self.did_last_global.insert(did, data.clone());
                self.result.dids.push(DidObservation {
                    request_id,
                    response_id,
                    extended,
                    did,
                    data,
                    matched_request: matched_flag,
                });
            }
            0x59 => {
                if payload.len() < 2 {
                    self.result.malformed_frames += 1;
                    return;
                }
                let subfunction = payload[1];
                let freeze = matches!(subfunction, 0x04 | 0x06 | 0x08);
                if let Ok(records) = parse_uds_59(payload) {
                    for rec in records {
                        self.result.dtcs.push(DtcObservation {
                            request_id,
                            response_id,
                            extended,
                            subfunction,
                            code: rec.base_code.clone(),
                            base_code: rec.base_code,
                            full_code: rec.full_code,
                            failure_type: rec.failure_type,
                            status: rec.status,
                            freeze_frame: freeze,
                            raw: payload.to_vec(),
                            matched_request: matched_flag,
                        });
                    }
                }
            }
            0x54 => {
                let mask = match matched.as_ref().map(|p| &p.context) {
                    Some(PendingContext::Clear { mask }) => mask.clone(),
                    _ => Vec::new(),
                };
                self.result.clear_masks.push(ClearMaskObservation {
                    request_id,
                    response_id,
                    extended,
                    mask,
                    response: payload.to_vec(),
                    matched_request: matched_flag,
                });
            }
            0x6E => {
                let write = match matched.as_ref().map(|p| &p.context) {
                    Some(PendingContext::Write { did, data }) => {
                        Some((*did, data.clone()))
                    }
                    _ => None,
                };
                if let Some((did, new_data)) = write {
                    let prior = self
                        .did_last_by_ecu
                        .get(&(response_id, did))
                        .cloned()
                        .or_else(|| self.did_last_global.get(&did).cloned());
                    let diff = match &prior {
                        Some(old) => compute_diff(old, &new_data),
                        None => Vec::new(),
                    };
                    self.did_last_by_ecu
                        .insert((response_id, did), new_data.clone());
                    self.did_last_global.insert(did, new_data.clone());
                    self.result.writes.push(WriteObservation {
                        request_id,
                        response_id,
                        extended,
                        did,
                        prior_data: prior,
                        new_data,
                        diff,
                        response: payload.to_vec(),
                        matched_request: matched_flag,
                    });
                }
            }
            0x6F => {
                let io_context = match matched.as_ref().map(|p| &p.context) {
                    Some(PendingContext::Io {
                        did,
                        control,
                        option,
                        payload: req_payload,
                    }) => Some((*did, *control, option.clone(), req_payload.clone())),
                    _ => None,
                };
                let (did, control, option, req_payload) = if let Some(ctx) = io_context {
                    ctx
                } else if payload.len() >= 4 {
                    (
                        u16::from_be_bytes([payload[1], payload[2]]),
                        payload[3],
                        Vec::new(),
                        Vec::new(),
                    )
                } else {
                    return;
                };
                let status = payload.get(4..).unwrap_or(&[]).to_vec();
                self.result.io_controls.push(IoControlObservation {
                    request_id,
                    response_id,
                    extended,
                    did,
                    control_parameter: control,
                    control_option: option,
                    control_status: status,
                    request_payload: req_payload,
                    response_payload: payload.to_vec(),
                    matched_request: matched_flag,
                });
            }
            0x71 => {
                let routine_context = match matched.as_ref().map(|p| &p.context) {
                    Some(PendingContext::Routine {
                        rid,
                        control,
                        option,
                        payload: req_payload,
                    }) => Some((*rid, *control, option.clone(), req_payload.clone())),
                    _ => None,
                };
                let (rid, control, option, req_payload) =
                    if let Some(ctx) = routine_context {
                        ctx
                    } else if payload.len() >= 4 {
                        (
                            u16::from_be_bytes([payload[2], payload[3]]),
                            payload[1],
                            Vec::new(),
                            Vec::new(),
                        )
                    } else {
                        return;
                    };
                let status = payload.get(4).copied().unwrap_or(0);
                let data = payload.get(5..).unwrap_or(&[]).to_vec();
                self.result.routines.push(RoutineObservation {
                    request_id,
                    response_id,
                    extended,
                    rid,
                    control_type: control,
                    option_record: option,
                    status,
                    response_data: data,
                    response_payload: payload.to_vec(),
                    matched_request: matched_flag,
                });
                let _ = req_payload;
            }
            0x67 => {
                if payload.len() < 2 {
                    return;
                }
                let level = payload[1];
                let seed = payload[2..].to_vec();
                if level & 1 == 1 || !seed.is_empty() {
                    let normalized_level = level & 0x7F;
                    let req_id = request_id.unwrap_or(response_id);
                    let idx = self.result.seed_keys.len();
                    self.result.seed_keys.push(SeedKeyObservation {
                        request_id: req_id,
                        response_id: Some(response_id),
                        extended,
                        level: normalized_level,
                        seed: if seed.is_empty() { None } else { Some(seed) },
                        key: None,
                    });
                    self.seed_index
                        .insert((req_id, normalized_level), idx);
                }
            }
            0x7F => {
                let service = payload[1];
                let code = payload[2];
                let did = matched.as_ref().and_then(|p| match &p.context {
                    PendingContext::Did(did)
                    | PendingContext::Write { did, .. }
                    | PendingContext::Io { did, .. } => Some(*did),
                    _ => None,
                });
                self.result.nrcs.push(NrcObservation {
                    request_id,
                    response_id,
                    extended,
                    service,
                    nrc: code,
                    did,
                    matched_request: matched_flag,
                });
            }
            _ => {}
        }
    }
}

fn infer_response_id(request_id: u32, extended: bool) -> Option<u32> {
    if !extended {
        if request_id == 0x7DF {
            return Some(0x7E8);
        }
        if request_id <= 0x7F7 {
            return Some(request_id.wrapping_add(8));
        }
    } else if request_id & 0xFFFF_0000 == 0x18DA_0000 {
        let ta = (request_id >> 8) & 0xFF;
        let sa = request_id & 0xFF;
        return Some(0x18DA_0000 | (sa << 8) | ta);
    }
    None
}

fn infer_request_id(response_id: u32, extended: bool) -> Option<u32> {
    if !extended {
        if (0x7E8..=0x7EF).contains(&response_id) {
            return Some(response_id - 8);
        }
    } else if response_id & 0xFFFF_0000 == 0x18DA_0000 {
        let ta = (response_id >> 8) & 0xFF;
        let sa = response_id & 0xFF;
        return Some(0x18DA_0000 | (sa << 8) | ta);
    }
    None
}

fn response_id_matches_request_id(request_id: u32, response_id: u32) -> bool {
    if request_id == response_id {
        return true;
    }
    if request_id == 0x7DF {
        return (0x7E8..=0x7EF).contains(&response_id);
    }
    if request_id <= 0x7F7 && request_id.wrapping_add(8) == response_id {
        return true;
    }
    if request_id & 0xFFFF_0000 == 0x18DA_0000
        && response_id & 0xFFFF_0000 == 0x18DA_0000
    {
        let req_ta = (request_id >> 8) & 0xFF;
        let req_sa = request_id & 0xFF;
        let resp_ta = (response_id >> 8) & 0xFF;
        let resp_sa = response_id & 0xFF;
        return req_ta == resp_sa && req_sa == resp_ta;
    }
    false
}

fn decode_sae_dtc(a: u8, b: u8) -> String {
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

fn parse_dtc_record(rec: &[u8]) -> ParsedDtcRecord {
    let base_code = decode_sae_dtc(rec[0], rec[1]);
    let failure_type = Some(rec[2]);
    let full_code = format!("{base_code}{:02X}", rec[2]);
    ParsedDtcRecord {
        base_code,
        full_code,
        failure_type,
        status: rec[3],
    }
}

fn parse_uds_59(payload: &[u8]) -> std::result::Result<Vec<ParsedDtcRecord>, ()> {
    if payload.len() < 2 {
        return Err(());
    }
    let sub = payload[1];
    if matches!(sub, 0x01 | 0x03) {
        return Ok(Vec::new());
    }
    if matches!(sub, 0x04 | 0x06 | 0x08) {
        if payload.len() < 6 {
            return Err(());
        }
        return Ok(vec![parse_dtc_record(&payload[2..6])]);
    }
    let body = &payload[2..];
    let records: &[u8] = if matches!(sub, 0x02 | 0x0A | 0x0B) {
        if body.len() >= 4 && body.len().is_multiple_of(4) {
            body
        } else if body.is_empty() {
            return Err(());
        } else if (body.len() - 1).is_multiple_of(4) {
            &body[1..]
        } else {
            return Err(());
        }
    } else if body.len().is_multiple_of(4) {
        body
    } else if !body.is_empty() && (body.len() - 1).is_multiple_of(4) {
        &body[1..]
    } else {
        return Ok(Vec::new());
    };
    if !records.len().is_multiple_of(4) {
        return Err(());
    }
    Ok(records
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| parse_dtc_record(chunk))
        .collect())
}

fn compute_diff(prior: &[u8], new: &[u8]) -> Vec<ByteDiff> {
    let len = prior.len().max(new.len());
    let mut out = Vec::new();
    for offset in 0..len {
        let before = prior.get(offset).copied();
        let after = new.get(offset).copied();
        if before != after {
            out.push(ByteDiff {
                offset,
                before,
                after,
            });
        }
    }
    out
}

/// Analyze a slice of frames in one call.
pub fn analyze_frames(frames: &[PassiveFrame]) -> PassiveAnalysis {
    let mut analyzer = PassiveAnalyzer::new();
    for frame in frames {
        analyzer.push_frame(frame);
    }
    analyzer.finish()
}

// ---------------------------------------------------------------------------
// Offline replay parsers (`candump` and session `.jsonl`)
// ---------------------------------------------------------------------------

fn parse_hex_bytes(raw: &str) -> Option<Vec<u8>> {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_whitespace() || ch == ':' || ch == '-' || ch == '_' {
            continue;
        }
        if !ch.is_ascii_hexdigit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return None;
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
    }
    Some(out)
}

fn parse_hex_id(raw: &str) -> Option<u32> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

/// Parse one candump log (`can-utils -L`) or screen-format line.
pub fn parse_candump_line(line: &str) -> Option<PassiveFrame> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('(') {
        let close = rest.find(')')?;
        let ts_raw = &rest[..close];
        let ts_us = ts_raw
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| (v * 1_000_000.0).round() as u64);
        let after = rest[close + 1..].trim();
        let mut tokens = after.split_whitespace();
        let _iface = tokens.next()?;
        let frame_token = tokens.next()?;
        let (id_part, data_part_raw) = frame_token.split_once('#')?;
        let can_id = parse_hex_id(id_part)?;
        let extended = id_part.trim().len() > 3 || can_id > 0x7FF;
        let data_part = if let Some(rest_data) = data_part_raw.strip_prefix('#') {
            // candump CAN-FD: <id>##<flags><data-hex>
            if rest_data.len() % 2 == 1 && !rest_data.is_empty() {
                &rest_data[1..]
            } else {
                rest_data
            }
        } else {
            data_part_raw
        };
        let data = parse_hex_bytes(data_part)?;
        return Some(PassiveFrame {
            ts_us,
            can_id,
            extended,
            data,
            dir: FrameDir::Unknown,
        });
    }
    // candump screen format: `can0  7E0   [3]  03 22 F1 90`
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() >= 4 && tokens[2].starts_with('[') {
        let can_id = parse_hex_id(tokens[1])?;
        let extended = tokens[1].trim().len() > 3 || can_id > 0x7FF;
        let data = parse_hex_bytes(&tokens[3..].join(" "))?;
        return Some(PassiveFrame {
            ts_us: None,
            can_id,
            extended,
            data,
            dir: FrameDir::Unknown,
        });
    }
    None
}

fn parse_jsonl_frame_line(line: &str) -> Option<PassiveFrame> {
    let value = crate::json::parse(line).ok()?;
    if value.get("event").and_then(Json::as_str).is_some() {
        return None;
    }
    let id_raw = value
        .get("can_id")
        .and_then(Json::as_str)
        .or_else(|| value.get("id").and_then(Json::as_str))?;
    let can_id = parse_hex_id(id_raw)?;
    let extended = value
        .get("is_ext")
        .and_then(|v| match v {
            Json::Bool(b) => Some(*b),
            _ => None,
        })
        .or_else(|| {
            value.get("extended").and_then(|v| match v {
                Json::Bool(b) => Some(*b),
                _ => None,
            })
        })
        .unwrap_or(can_id > 0x7FF);
    let data_raw = value
        .get("data_hex")
        .and_then(Json::as_str)
        .or_else(|| value.get("data").and_then(Json::as_str))?;
    let data = parse_hex_bytes(data_raw)?;
    let dir = match value.get("dir").and_then(Json::as_str) {
        Some("tx") => FrameDir::Tx,
        Some("rx") => FrameDir::Rx,
        _ => FrameDir::Unknown,
    };
    let ts_us = value
        .get("ts_us")
        .and_then(Json::as_f64)
        .filter(|v| *v >= 0.0)
        .map(|v| v as u64)
        .or_else(|| {
            value
                .get("ts_ms")
                .and_then(Json::as_f64)
                .filter(|v| *v >= 0.0)
                .map(|v| (v * 1000.0) as u64)
        });
    Some(PassiveFrame {
        ts_us,
        can_id,
        extended,
        data,
        dir,
    })
}

/// Read a `candump` or `.jsonl` replay file (or a directory of them).
pub fn read_replay_file(path: &Path) -> Result<Vec<PassiveFrame>> {
    if path.is_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(path)
            .map_err(|e| Error::Io(format!("read replay dir {}: {e}", path.display())))?
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && matches!(
                        p.extension().and_then(|e| e.to_str()),
                        Some("jsonl" | "candump" | "log")
                    )
            })
            .collect();
        files.sort();
        let mut out = Vec::new();
        for file in files {
            out.extend(read_replay_file(&file)?);
        }
        return Ok(out);
    }
    let text = fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read replay file {}: {e}", path.display())))?;
    let first_nonempty = text.lines().find(|line| !line.trim().is_empty());
    let looks_jsonl = first_nonempty
        .map(|line| line.trim_start().starts_with('{'))
        .unwrap_or(false)
        || path.extension().and_then(|e| e.to_str()) == Some("jsonl");
    let mut frames = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let frame = if looks_jsonl {
            parse_jsonl_frame_line(trimmed)
        } else {
            parse_candump_line(trimmed)
        };
        if let Some(frame) = frame {
            frames.push(frame);
        }
    }
    Ok(frames)
}

// ---------------------------------------------------------------------------
// Strictly passive live transports (zero TX)
// ---------------------------------------------------------------------------

/// Wrapper around a Lawicel SLCAN transport opened in hardware listen-only
/// mode (`L`). Only receive is exposed.
pub struct PassiveSlcan {
    inner: crate::slcan::SlcanTransport,
}

impl PassiveSlcan {
    pub fn open_listen_only(
        path: &str,
        serial_baud: u32,
        can_bitrate: u32,
        timeout: Duration,
    ) -> Result<Self> {
        let inner =
            crate::slcan::SlcanTransport::open_listen_only(path, serial_baud, can_bitrate, timeout)?;
        Ok(PassiveSlcan { inner })
    }

    pub fn is_listen_only(&self) -> bool {
        self.inner.is_listen_only()
    }

    pub fn recv_frame(&mut self) -> Result<Option<Frame>> {
        use crate::transport::Transport;
        self.inner.recv()
    }
}

/// ELM327/STN monitor-mode reader (`ATMA`), never sends UDS/OBD request
/// frames. Only adapter configuration commands and `ATMA` are written.
pub struct ElmMonitor<S: Read + Write> {
    stream: S,
    buf: Vec<u8>,
}

impl<S: Read + Write> ElmMonitor<S> {
    /// Initialize the adapter (`ATZ`, `ATE0`, `ATL0`, `ATS1`, `ATH1`,
    /// `ATCAF0`, `ATSP<protocol>`) and enter monitor mode with `ATMA`.
    pub fn new(mut stream: S, protocol: u8) -> Result<Self> {
        let buf = Vec::new();
        for cmd in [
            "ATZ".to_string(),
            "ATE0".to_string(),
            "ATL0".to_string(),
            "ATS1".to_string(),
            "ATH1".to_string(),
            "ATCAF0".to_string(),
            format!("ATSP{protocol:X}"),
        ] {
            write_command(&mut stream, &cmd)?;
            let response = read_until_prompt(&mut stream)?;
            if response.trim() == "?" {
                return Err(Error::Protocol(format!(
                    "ELM327 monitor rejected {cmd}: {response}"
                )));
            }
        }
        stream
            .write_all(b"ATMA\r")
            .map_err(|e| Error::Io(format!("ELM327 ATMA write: {e}")))?;
        stream
            .flush()
            .map_err(|e| Error::Io(format!("ELM327 ATMA flush: {e}")))?;
        Ok(ElmMonitor { stream, buf })
    }

    /// Read the next monitored CAN frame. Returns `Ok(None)` on read timeout
    /// or end of stream.
    pub fn recv_frame(&mut self) -> Result<Option<Frame>> {
        loop {
            if let Some(pos) = self
                .buf
                .iter()
                .position(|&b| b == b'\r' || b == b'\n')
            {
                let line: Vec<u8> = self.buf.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line);
                if let Some(frame) = parse_elm_monitor_line(&text) {
                    return Ok(Some(frame));
                }
                continue;
            }
            let mut chunk = [0u8; 128];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Ok(None),
                Ok(n) => {
                    self.buf.extend_from_slice(&chunk[..n]);
                }
                Err(e) if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
                {
                    return Ok(None)
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::Io(format!("ELM monitor read: {e}"))),
            }
        }
    }
}

impl ElmMonitor<crate::elm327::Elm327Stream> {
    /// Open TCP/serial ELM stream, initialize monitor mode and set passive
    /// read timeout.
    pub fn open(
        addr: &str,
        baud: u32,
        protocol: u8,
        timeout: Duration,
    ) -> Result<Self> {
        let mut stream = crate::elm327::Elm327Stream::connect(addr, baud)?;
        stream.set_read_timeout(Duration::from_secs(3))?;
        let mut monitor = Self::new(stream, protocol)?;
        monitor.stream.set_read_timeout(timeout)?;
        Ok(monitor)
    }

    pub fn set_read_timeout(&mut self, timeout: Duration) -> Result<()> {
        self.stream.set_read_timeout(timeout)
    }
}

fn write_command<S: Write>(stream: &mut S, cmd: &str) -> Result<()> {
    stream
        .write_all(cmd.as_bytes())
        .map_err(|e| Error::Io(format!("ELM command write: {e}")))?;
    stream
        .write_all(b"\r")
        .map_err(|e| Error::Io(format!("ELM command write: {e}")))?;
    stream
        .flush()
        .map_err(|e| Error::Io(format!("ELM command flush: {e}")))?;
    Ok(())
}

fn read_until_prompt<S: Read>(stream: &mut S) -> Result<String> {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = stream
            .read(&mut byte)
            .map_err(|e| Error::Io(format!("ELM prompt read: {e}")))?;
        if n == 0 {
            return Err(Error::Io("ELM connection closed during init".into()));
        }
        if byte[0] == b'>' {
            break;
        }
        if out.len() > 16_384 {
            return Err(Error::Protocol("ELM init response too long".into()));
        }
        out.push(byte[0]);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Parse one ELM327 `ATMA` monitor line such as
/// `7E8 06 62 F1 90 56 46 31` or `18DAF110 06 62 F1 90 ...`.
pub fn parse_elm_monitor_line(line: &str) -> Option<Frame> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed == ">" {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if [
        "SEARCHING",
        "NO DATA",
        "STOPPED",
        "BUS INIT",
        "OK",
        "?",
        "ELM327",
        "STN",
        "CONNECT",
        "UNABLE",
        "LV RESET",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
    {
        return None;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() < 2 {
        return None;
    }
    let id_token = tokens[0];
    if !id_token.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let can_id = u32::from_str_radix(id_token, 16).ok()?;
    let extended = id_token.len() > 3 || can_id > 0x7FF;
    let mut data_tokens: Vec<&str> = tokens[1..].to_vec();
    if data_tokens.len() > 1
        && data_tokens[0].len() == 1
        && data_tokens[0].chars().all(|c| c.is_ascii_hexdigit())
    {
        data_tokens.remove(0);
    }
    let mut data = Vec::new();
    for token in data_tokens {
        if token.len() == 2 && token.chars().all(|c| c.is_ascii_hexdigit()) {
            data.push(u8::from_str_radix(token, 16).ok()?);
        } else if token.len() > 2
            && token.len().is_multiple_of(2)
            && token.chars().all(|c| c.is_ascii_hexdigit())
        {
            for pair in token.as_bytes().as_chunks::<2>().0 {
                let text = std::str::from_utf8(pair).ok()?;
                data.push(u8::from_str_radix(text, 16).ok()?);
            }
        } else {
            return None;
        }
    }
    if data.is_empty() {
        return None;
    }
    Some(Frame {
        id: can_id,
        extended,
        data,
    })
}

// ---------------------------------------------------------------------------
// Learned overlay persistence (`data/learned_overlay.sqlite`)
// ---------------------------------------------------------------------------

fn utc_now_iso() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

const LEARNED_OVERLAY_SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS learned_sessions ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    created_at TEXT NOT NULL, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0), \
    frames INTEGER NOT NULL DEFAULT 0, \
    isotp_messages INTEGER NOT NULL DEFAULT 0 \
); \
CREATE TABLE IF NOT EXISTS learned_ecu_topology ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER NOT NULL, \
    response_id INTEGER NOT NULL, \
    request_id_hex TEXT NOT NULL, \
    response_id_hex TEXT NOT NULL, \
    extended INTEGER NOT NULL DEFAULT 0, \
    frames INTEGER NOT NULL DEFAULT 0, \
    requests INTEGER NOT NULL DEFAULT 0, \
    responses INTEGER NOT NULL DEFAULT 0, \
    observed_request INTEGER NOT NULL DEFAULT 0, \
    observed_response INTEGER NOT NULL DEFAULT 1, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_dids ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    did TEXT NOT NULL, \
    data_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_dtcs ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    subfunction INTEGER NOT NULL DEFAULT 0, \
    code TEXT NOT NULL, \
    base_code TEXT NOT NULL, \
    full_code TEXT NOT NULL, \
    failure_type INTEGER, \
    status INTEGER NOT NULL, \
    freeze_frame INTEGER NOT NULL DEFAULT 0, \
    raw_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_clear_masks ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    mask_hex TEXT NOT NULL, \
    response_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_writes ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    did TEXT NOT NULL, \
    prior_data_hex TEXT, \
    new_data_hex TEXT NOT NULL, \
    diff_json TEXT NOT NULL, \
    diff_count INTEGER NOT NULL DEFAULT 0, \
    response_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_io_controls ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    did TEXT NOT NULL, \
    control_parameter INTEGER NOT NULL, \
    control_name TEXT NOT NULL, \
    option_hex TEXT NOT NULL, \
    status_hex TEXT NOT NULL, \
    request_hex TEXT NOT NULL, \
    response_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_routines ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    routine_id TEXT NOT NULL, \
    control_type INTEGER NOT NULL, \
    control_name TEXT NOT NULL, \
    option_record_hex TEXT NOT NULL, \
    status INTEGER NOT NULL, \
    status_name TEXT NOT NULL, \
    response_data_hex TEXT NOT NULL, \
    response_hex TEXT NOT NULL, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_seed_keys ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER NOT NULL, \
    response_id INTEGER, \
    level TEXT NOT NULL, \
    seed_hex TEXT, \
    key_hex TEXT, \
    offline_analysis_only INTEGER NOT NULL DEFAULT 1, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
); \
CREATE TABLE IF NOT EXISTS learned_nrcs ( \
    id INTEGER PRIMARY KEY AUTOINCREMENT, \
    session_id INTEGER NOT NULL, \
    request_id INTEGER, \
    response_id INTEGER NOT NULL, \
    service TEXT NOT NULL, \
    nrc TEXT NOT NULL, \
    nrc_name TEXT NOT NULL, \
    did TEXT, \
    matched_request INTEGER NOT NULL DEFAULT 0, \
    tool TEXT NOT NULL, \
    label TEXT NOT NULL, \
    source TEXT NOT NULL, \
    confidence TEXT NOT NULL CHECK(confidence = 'passive_wire_capture'), \
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK(vehicle_verified = 0) \
);";

/// Persist extracted passive candidates into `data/learned_overlay.sqlite`.
/// Never opens or modifies `openlaunch_unified.sqlite`; every written row is
/// `vehicle_verified = 0`, `confidence = 'passive_wire_capture'` and
/// `source = 'sniff_learn:<tool>'`. Returns the inserted session id.
pub fn save_learned_overlay(
    db_path: &Path,
    tool: &str,
    label: &str,
    analysis: &PassiveAnalysis,
) -> Result<i64> {
    let tool_clean = tool.trim();
    let tool = if tool_clean.is_empty() { "unknown" } else { tool_clean };
    let source = format!("sniff_learn:{tool}");
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                Error::Io(format!(
                    "create learned overlay dir {}: {e}",
                    parent.display()
                ))
            })?;
        }
    }
    let mut conn = rusqlite::Connection::open(db_path).map_err(|e| {
        Error::Io(format!(
            "open learned overlay {}: {e}",
            db_path.display()
        ))
    })?;
    let _ = conn.busy_timeout(Duration::from_secs(5));
    conn.execute_batch(LEARNED_OVERLAY_SCHEMA)
        .map_err(|e| Error::Io(format!("init learned overlay schema: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(db_path, fs::Permissions::from_mode(0o600));
    }
    let created_at = utc_now_iso();
    let tx = conn
        .transaction()
        .map_err(|e| Error::Io(format!("begin learned overlay tx: {e}")))?;
    tx.execute(
        "INSERT INTO learned_sessions \
         (created_at, tool, label, source, confidence, vehicle_verified, frames, isotp_messages) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
        rusqlite::params![
            created_at,
            tool,
            label,
            source,
            PASSIVE_CONFIDENCE,
            analysis.frames as i64,
            analysis.isotp_messages as i64,
        ],
    )
    .map_err(|e| Error::Io(format!("insert learned session: {e}")))?;
    let session_id = tx.last_insert_rowid();
    for pair in &analysis.pairs {
        tx.execute(
            "INSERT INTO learned_ecu_topology \
             (session_id, request_id, response_id, request_id_hex, response_id_hex, \
              extended, frames, requests, responses, observed_request, observed_response, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0)",
            rusqlite::params![
                session_id,
                i64::from(pair.request_id),
                i64::from(pair.response_id),
                format_can_id(pair.request_id, pair.extended),
                format_can_id(pair.response_id, pair.extended),
                i64::from(pair.extended),
                pair.frames as i64,
                pair.requests as i64,
                pair.responses as i64,
                i64::from(pair.observed_request),
                i64::from(pair.observed_response),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned ecu topology: {e}")))?;
    }
    for did in &analysis.dids {
        tx.execute(
            "INSERT INTO learned_dids \
             (session_id, request_id, response_id, did, data_hex, matched_request, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)",
            rusqlite::params![
                session_id,
                did.request_id.map(i64::from),
                i64::from(did.response_id),
                format!("{:04X}", did.did),
                hex_compact(&did.data),
                i64::from(did.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned did: {e}")))?;
    }
    for dtc in &analysis.dtcs {
        tx.execute(
            "INSERT INTO learned_dtcs \
             (session_id, request_id, response_id, subfunction, code, base_code, full_code, \
              failure_type, status, freeze_frame, raw_hex, matched_request, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0)",
            rusqlite::params![
                session_id,
                dtc.request_id.map(i64::from),
                i64::from(dtc.response_id),
                i64::from(dtc.subfunction),
                dtc.code,
                dtc.base_code,
                dtc.full_code,
                dtc.failure_type.map(i64::from),
                i64::from(dtc.status),
                i64::from(dtc.freeze_frame),
                hex_compact(&dtc.raw),
                i64::from(dtc.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned dtc: {e}")))?;
    }
    for clear in &analysis.clear_masks {
        tx.execute(
            "INSERT INTO learned_clear_masks \
             (session_id, request_id, response_id, mask_hex, response_hex, matched_request, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)",
            rusqlite::params![
                session_id,
                clear.request_id.map(i64::from),
                i64::from(clear.response_id),
                hex_compact(&clear.mask),
                hex_compact(&clear.response),
                i64::from(clear.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned clear mask: {e}")))?;
    }
    for write in &analysis.writes {
        let diff_json = make_diff_json(&write.diff);
        tx.execute(
            "INSERT INTO learned_writes \
             (session_id, request_id, response_id, did, prior_data_hex, new_data_hex, \
              diff_json, diff_count, response_hex, matched_request, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 0)",
            rusqlite::params![
                session_id,
                write.request_id.map(i64::from),
                i64::from(write.response_id),
                format!("{:04X}", write.did),
                write.prior_data.as_ref().map(|v| hex_compact(v)),
                hex_compact(&write.new_data),
                diff_json,
                write.diff.len() as i64,
                hex_compact(&write.response),
                i64::from(write.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned write: {e}")))?;
    }
    for io in &analysis.io_controls {
        tx.execute(
            "INSERT INTO learned_io_controls \
             (session_id, request_id, response_id, did, control_parameter, control_name, \
              option_hex, status_hex, request_hex, response_hex, matched_request, \
              tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0)",
            rusqlite::params![
                session_id,
                io.request_id.map(i64::from),
                i64::from(io.response_id),
                format!("{:04X}", io.did),
                i64::from(io.control_parameter),
                io_control_name(io.control_parameter),
                hex_compact(&io.control_option),
                hex_compact(&io.control_status),
                hex_compact(&io.request_payload),
                hex_compact(&io.response_payload),
                i64::from(io.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned io control: {e}")))?;
    }
    for routine in &analysis.routines {
        tx.execute(
            "INSERT INTO learned_routines \
             (session_id, request_id, response_id, routine_id, control_type, control_name, \
              option_record_hex, status, status_name, response_data_hex, response_hex, \
              matched_request, tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0)",
            rusqlite::params![
                session_id,
                routine.request_id.map(i64::from),
                i64::from(routine.response_id),
                format!("{:04X}", routine.rid),
                i64::from(routine.control_type),
                routine_control_name(routine.control_type),
                hex_compact(&routine.option_record),
                i64::from(routine.status),
                routine_status_name(routine.status),
                hex_compact(&routine.response_data),
                hex_compact(&routine.response_payload),
                i64::from(routine.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned routine: {e}")))?;
    }
    for seed in &analysis.seed_keys {
        tx.execute(
            "INSERT INTO learned_seed_keys \
             (session_id, request_id, response_id, level, seed_hex, key_hex, \
              offline_analysis_only, tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?9, ?10, 0)",
            rusqlite::params![
                session_id,
                i64::from(seed.request_id),
                seed.response_id.map(i64::from),
                format!("0x{:02X}", seed.level),
                seed.seed.as_ref().map(|v| hex_compact(v)),
                seed.key.as_ref().map(|v| hex_compact(v)),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned seed/key: {e}")))?;
    }
    for nrc in &analysis.nrcs {
        tx.execute(
            "INSERT INTO learned_nrcs \
             (session_id, request_id, response_id, service, nrc, nrc_name, did, \
              matched_request, tool, label, source, confidence, vehicle_verified) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0)",
            rusqlite::params![
                session_id,
                nrc.request_id.map(i64::from),
                i64::from(nrc.response_id),
                format!("0x{:02X}", nrc.service),
                format!("0x{:02X}", nrc.nrc),
                nrc_name(nrc.nrc),
                nrc.did.map(|d| format!("{d:04X}")),
                i64::from(nrc.matched_request),
                tool,
                label,
                source,
                PASSIVE_CONFIDENCE,
            ],
        )
        .map_err(|e| Error::Io(format!("insert learned nrc: {e}")))?;
    }
    tx.commit()
        .map_err(|e| Error::Io(format!("commit learned overlay: {e}")))?;
    Ok(session_id)
}

/// Read-only audit of a learned overlay: returns `(table, rows, invalid_rows)`
/// for every learned table, where `invalid_rows` counts rows that are not
/// permanently marked `vehicle_verified = 0`,
/// `confidence = 'passive_wire_capture'` with a `sniff_learn:*` source.
pub fn audit_learned_overlay(db_path: &Path) -> Result<Vec<(String, i64, i64)>> {
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| {
        Error::Io(format!(
            "open learned overlay {} for audit: {e}",
            db_path.display()
        ))
    })?;
    let tables = [
        "learned_sessions",
        "learned_ecu_topology",
        "learned_dids",
        "learned_dtcs",
        "learned_clear_masks",
        "learned_writes",
        "learned_io_controls",
        "learned_routines",
        "learned_seed_keys",
        "learned_nrcs",
    ];
    let mut out = Vec::with_capacity(tables.len());
    for table in tables {
        let rows: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .map_err(|e| Error::Io(format!("audit {table}: {e}")))?;
        let invalid: i64 = conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM {table}                      WHERE vehicle_verified != 0                         OR confidence != 'passive_wire_capture'                         OR source NOT LIKE 'sniff_learn:%'"
                ),
                [],
                |row| row.get(0),
            )
            .map_err(|e| Error::Io(format!("audit {table}: {e}")))?;
        out.push((table.to_string(), rows, invalid));
    }
    Ok(out)
}

fn make_diff_json(diff: &[ByteDiff]) -> String {
    let entries: Vec<Json> = diff
        .iter()
        .map(|d| {
            Json::Object(vec![
                ("offset".into(), Json::Number(d.offset as f64)),
                (
                    "before".into(),
                    d.before
                        .map(|b| Json::String(format!("{b:02X}")))
                        .unwrap_or(Json::Null),
                ),
                (
                    "after".into(),
                    d.after
                        .map(|b| Json::String(format!("{b:02X}")))
                        .unwrap_or(Json::Null),
                ),
            ])
        })
        .collect();
    crate::json::stringify(&Json::Array(entries))
}

/// Human-readable Turkish summary table for the terminal.
pub fn turkish_summary(
    tool: &str,
    label: &str,
    analysis: &PassiveAnalysis,
    overlay_path: &Path,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "=== Pasif Sniff Özeti ({tool}) — SALT DİNLEME / SIFIR TX ===\n"
    ));
    if !label.trim().is_empty() {
        out.push_str(&format!("Etiket: {label}\n"));
    }
    out.push_str(&format!(
        "Çerçeve: {} | ISO-TP mesaj: {} | ECU çifti: {} | DID(0x62): {} | DTC(0x59): {} | Temizleme(0x54): {} | Yazma(0x6E): {} | IO(0x6F): {} | Rutin(0x71): {} | Seed/Key(0x27/0x67): {} | NRC(0x7F): {}\n",
        analysis.frames,
        analysis.isotp_messages,
        analysis.pairs.len(),
        analysis.dids.len(),
        analysis.dtcs.len(),
        analysis.clear_masks.len(),
        analysis.writes.len(),
        analysis.io_controls.len(),
        analysis.routines.len(),
        analysis.seed_keys.len(),
        analysis.nrcs.len(),
    ));
    if !analysis.pairs.is_empty() {
        out.push_str("ECU TX/RX çiftleri:\n");
        for pair in &analysis.pairs {
            out.push_str(&format!(
                "  - TX {} <-> RX {} (istek {}, yanıt {})\n",
                format_can_id(pair.request_id, pair.extended),
                format_can_id(pair.response_id, pair.extended),
                pair.requests,
                pair.responses,
            ));
        }
    }
    if !analysis.dids.is_empty() {
        out.push_str("DID (0x62):\n");
        for did in analysis.dids.iter().take(20) {
            out.push_str(&format!(
                "  - {:04X} = {} (yanıt {})\n",
                did.did,
                hex_compact(&did.data),
                format_can_id(did.response_id, did.extended),
            ));
        }
    }
    if !analysis.dtcs.is_empty() {
        out.push_str("DTC (0x59):\n");
        for dtc in analysis.dtcs.iter().take(20) {
            out.push_str(&format!(
                "  - {} (durum 0x{:02X})\n",
                dtc.full_code, dtc.status
            ));
        }
    }
    if !analysis.writes.is_empty() {
        out.push_str("Yazma (0x2E -> 0x6E) farkları:\n");
        for write in analysis.writes.iter().take(20) {
            out.push_str(&format!(
                "  - DID {:04X}: {} -> {} ({} bayt fark)\n",
                write.did,
                write
                    .prior_data
                    .as_ref()
                    .map(|v| hex_compact(v))
                    .unwrap_or_else(|| "önceki 0x22 yok".to_string()),
                hex_compact(&write.new_data),
                write.diff.len(),
            ));
        }
    }
    if !analysis.io_controls.is_empty() {
        out.push_str("IO kontrol (0x2F -> 0x6F):\n");
        for io in analysis.io_controls.iter().take(20) {
            out.push_str(&format!(
                "  - DID {:04X} kontrol 0x{:02X} ({}) seçenek {}\n",
                io.did,
                io.control_parameter,
                io_control_name(io.control_parameter),
                hex_compact(&io.control_option),
            ));
        }
    }
    if !analysis.routines.is_empty() {
        out.push_str("Rutinler (0x31 -> 0x71):\n");
        for r in analysis.routines.iter().take(20) {
            out.push_str(&format!(
                "  - RID {:04X} {} durum {} (0x{:02X}) seçenek {}\n",
                r.rid,
                routine_control_name(r.control_type),
                routine_status_name(r.status),
                r.status,
                hex_compact(&r.option_record),
            ));
        }
    }
    if !analysis.nrcs.is_empty() {
        out.push_str("Negatif yanıtlar (0x7F):\n");
        for nrc in analysis.nrcs.iter().take(20) {
            out.push_str(&format!(
                "  - servis 0x{:02X} -> NRC 0x{:02X} ({})\n",
                nrc.service,
                nrc.nrc,
                nrc_name(nrc.nrc)
            ));
        }
    }
    out.push_str(&format!(
        "Öğrenilen adaylar: {} (vehicle_verified=0, confidence=passive_wire_capture)\n",
        overlay_path.display()
    ));
    out
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn tmp_dir(tag: &str) -> PathBuf {
        let seq = TEST_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-sniff-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn isotp_frames(
        can_id: u32,
        extended: bool,
        dir: FrameDir,
        payload: &[u8],
        ts_base: &mut u64,
    ) -> Vec<PassiveFrame> {
        let mut out = Vec::new();
        if payload.len() <= 7 {
            let mut data = vec![payload.len() as u8];
            data.extend_from_slice(payload);
            *ts_base += 10;
            out.push(PassiveFrame {
                ts_us: Some(*ts_base),
                can_id,
                extended,
                data,
                dir,
            });
            return out;
        }
        let mut first = vec![
            0x10 | (((payload.len() >> 8) & 0x0F) as u8),
            (payload.len() & 0xFF) as u8,
        ];
        let take = 6.min(payload.len());
        first.extend_from_slice(&payload[..take]);
        *ts_base += 10;
        out.push(PassiveFrame {
            ts_us: Some(*ts_base),
            can_id,
            extended,
            data: first,
            dir,
        });
        let mut offset = take;
        let mut seq = 1u8;
        while offset < payload.len() {
            let end = (offset + 7).min(payload.len());
            let mut data = vec![0x20 | (seq & 0x0F)];
            data.extend_from_slice(&payload[offset..end]);
            *ts_base += 10;
            out.push(PassiveFrame {
                ts_us: Some(*ts_base),
                can_id,
                extended,
                data,
                dir,
            });
            offset = end;
            seq = seq.wrapping_add(1);
        }
        out
    }

    fn add_exchange(
        frames: &mut Vec<PassiveFrame>,
        request_id: u32,
        response_id: u32,
        extended: bool,
        request: &[u8],
        response: &[u8],
    ) {
        let mut ts = frames.last().and_then(|f| f.ts_us).unwrap_or(0);
        frames.extend(isotp_frames(
            request_id,
            extended,
            FrameDir::Unknown,
            request,
            &mut ts,
        ));
        frames.extend(isotp_frames(
            response_id,
            extended,
            FrameDir::Unknown,
            response,
            &mut ts,
        ));
    }

    fn sample_conversation() -> Vec<PassiveFrame> {
        let mut frames = Vec::new();
        // 0x22 -> 0x62 with a multi-frame VIN response (F190).
        let mut vin_response = vec![0x62, 0xF1, 0x90];
        vin_response.extend_from_slice(b"ZFA35600006123456");
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x22, 0xF1, 0x90],
            &vin_response,
        );
        // 0x22 -> 0x62 then 0x2E -> 0x6E with a byte diff.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x22, 0x20, 0x01],
            &[0x62, 0x20, 0x01, 0x11, 0x22, 0x33, 0x44],
        );
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x2E, 0x20, 0x01, 0x11, 0xFF, 0x33, 0x44],
            &[0x6E, 0x20, 0x01],
        );
        // Multi-frame read + multi-frame write for DID 2003.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x22, 0x20, 0x03],
            &[0x62, 0x20, 0x03, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        );
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x2E, 0x20, 0x03, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xAA],
            &[0x6E, 0x20, 0x03],
        );
        // 0x19 -> 0x59 DTC list + freeze frame.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x19, 0x02, 0xFF],
            &[0x59, 0x02, 0xFF, 0x01, 0x02, 0x0A, 0x2F],
        );
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x19, 0x04, 0x01, 0x02, 0x0A],
            &[0x59, 0x04, 0x01, 0x02, 0x0A, 0x2F],
        );
        // 0x14 -> 0x54 clear mask.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x14, 0xFF, 0xFF, 0xFF],
            &[0x54],
        );
        // 0x2F -> 0x6F IO control.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x2F, 0x20, 0x02, 0x03, 0x64],
            &[0x6F, 0x20, 0x02, 0x03, 0x64],
        );
        // 0x31 -> 0x71 routine control.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x31, 0x01, 0x02, 0x03, 0xAA],
            &[0x71, 0x01, 0x02, 0x03, 0x00, 0x12, 0x34],
        );
        // 0x27 seed -> 0x67 seed, then sendKey request + 0x67 ack.
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x27, 0x01],
            &[0x67, 0x01, 0xDE, 0xAD, 0xBE, 0xEF],
        );
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x27, 0x02, 0x11, 0x22, 0x33, 0x44],
            &[0x67, 0x02],
        );
        // 0x7F NRC (request out of range for DID 9999).
        add_exchange(
            &mut frames,
            0x7E0,
            0x7E8,
            false,
            &[0x22, 0x99, 0x99],
            &[0x7F, 0x22, 0x31],
        );
        // 29-bit ISO-TP pair (0x18DA<TA><SA> swap).
        add_exchange(
            &mut frames,
            0x18DA10F1,
            0x18DAF110,
            true,
            &[0x22, 0xF1, 0x80],
            &[0x62, 0xF1, 0x80, 0x01],
        );
        frames
    }

    #[test]
    fn passive_analyzer_extracts_all_service_categories_and_pairs() {
        let frames = sample_conversation();
        let analysis = analyze_frames(&frames);
        assert_eq!(analysis.malformed_frames, 0);
        assert!(analysis.frames > 20);
        assert!(analysis.isotp_messages >= 14);

        let classic = analysis
            .pairs
            .iter()
            .find(|p| p.request_id == 0x7E0 && p.response_id == 0x7E8)
            .expect("classic pair");
        assert!(!classic.extended);
        assert!(classic.observed_request && classic.observed_response);
        let extended = analysis
            .pairs
            .iter()
            .find(|p| p.request_id == 0x18DA10F1 && p.response_id == 0x18DAF110)
            .expect("29-bit pair");
        assert!(extended.extended);

        let f190 = analysis
            .dids
            .iter()
            .find(|d| d.did == 0xF190)
            .expect("F190 DID");
        assert_eq!(f190.data, b"ZFA35600006123456");
        assert!(f190.matched_request);
        let did2001 = analysis.dids.iter().find(|d| d.did == 0x2001).unwrap();
        assert_eq!(did2001.data, vec![0x11, 0x22, 0x33, 0x44]);

        let write2001 = analysis
            .writes
            .iter()
            .find(|w| w.did == 0x2001)
            .expect("2001 write");
        assert_eq!(write2001.prior_data.as_deref(), Some(&[0x11, 0x22, 0x33, 0x44][..]));
        assert_eq!(write2001.new_data, vec![0x11, 0xFF, 0x33, 0x44]);
        assert_eq!(write2001.diff.len(), 1);
        assert_eq!(write2001.diff[0].offset, 1);
        assert_eq!(write2001.diff[0].before, Some(0x22));
        assert_eq!(write2001.diff[0].after, Some(0xFF));
        let write2003 = analysis
            .writes
            .iter()
            .find(|w| w.did == 0x2003)
            .expect("2003 multi-frame write");
        assert_eq!(write2003.prior_data.as_ref().unwrap().len(), 10);
        assert_eq!(write2003.diff.len(), 1);
        assert_eq!(write2003.diff[0].offset, 9);
        assert_eq!(write2003.diff[0].after, Some(0xAA));

        assert_eq!(analysis.dtcs.len(), 2);
        let stored = analysis
            .dtcs
            .iter()
            .find(|d| !d.freeze_frame)
            .expect("stored DTC");
        assert_eq!(stored.code, "P0102");
        assert_eq!(stored.full_code, "P01020A");
        assert_eq!(stored.status, 0x2F);
        assert!(analysis.dtcs.iter().any(|d| d.freeze_frame));

        assert_eq!(analysis.clear_masks.len(), 1);
        assert_eq!(analysis.clear_masks[0].mask, vec![0xFF, 0xFF, 0xFF]);
        assert_eq!(analysis.clear_masks[0].response, vec![0x54]);

        assert_eq!(analysis.io_controls.len(), 1);
        let io = &analysis.io_controls[0];
        assert_eq!(io.did, 0x2002);
        assert_eq!(io.control_parameter, 0x03);
        assert_eq!(io.control_option, vec![0x64]);
        assert_eq!(io.control_status, vec![0x64]);

        assert_eq!(analysis.routines.len(), 1);
        let routine = &analysis.routines[0];
        assert_eq!(routine.rid, 0x0203);
        assert_eq!(routine.control_type, 0x01);
        assert_eq!(routine.status, 0x00);
        assert_eq!(routine.response_data, vec![0x12, 0x34]);
        assert_eq!(routine.option_record, vec![0xAA]);

        assert_eq!(analysis.seed_keys.len(), 1);
        let seed = &analysis.seed_keys[0];
        assert_eq!(seed.level, 0x01);
        assert_eq!(seed.seed.as_deref(), Some(&[0xDE, 0xAD, 0xBE, 0xEF][..]));
        assert_eq!(seed.key.as_deref(), Some(&[0x11, 0x22, 0x33, 0x44][..]));

        assert_eq!(analysis.nrcs.len(), 1);
        let nrc = &analysis.nrcs[0];
        assert_eq!(nrc.service, 0x22);
        assert_eq!(nrc.nrc, 0x31);
        assert_eq!(nrc.did, Some(0x9999));
        assert!(nrc.matched_request);

        let json = analysis.to_json();
        assert!(json.get("ecus").and_then(Json::as_array).is_some());
        assert!(json.get("dids").and_then(Json::as_array).is_some());
        assert!(json.get("routines").and_then(Json::as_array).is_some());
        assert!(json.get("io_controls").and_then(Json::as_array).is_some());
        assert!(json.get("writes").and_then(Json::as_array).is_some());
        assert!(json.get("nrcs").and_then(Json::as_array).is_some());
    }

    #[test]
    fn learned_overlay_persists_with_permanent_passive_markers() {
        let dir = tmp_dir("overlay");
        let db = dir.join("learned_overlay.sqlite");
        let analysis = analyze_frames(&sample_conversation());
        let session_id = save_learned_overlay(
            &db,
            "delphi_ds150e",
            "fiat_egea_dpf_regen",
            &analysis,
        )
        .expect("save overlay");
        assert_eq!(session_id, 1);
        assert!(db.is_file());
        assert!(!dir.join("openlaunch_unified.sqlite").exists());
        let conn = rusqlite::Connection::open(&db).unwrap();
        let tables = [
            ("learned_sessions", 1i64),
            ("learned_ecu_topology", 2),
            ("learned_dids", 4),
            ("learned_dtcs", 2),
            ("learned_clear_masks", 1),
            ("learned_writes", 2),
            ("learned_io_controls", 1),
            ("learned_routines", 1),
            ("learned_seed_keys", 1),
            ("learned_nrcs", 1),
        ];
        for (table, expected) in tables {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, expected, "table {table}");
            let bad: i64 = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM {table} \
                         WHERE vehicle_verified != 0 \
                            OR confidence != 'passive_wire_capture' \
                            OR source != 'sniff_learn:delphi_ds150e'"
                    ),
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(bad, 0, "table {table} must keep passive markers");
        }
        let diff: String = conn
            .query_row(
                "SELECT diff_json FROM learned_writes WHERE did = '2001'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(diff.contains("\"offset\":1"), "{diff}");
        assert!(diff.contains("\"before\":\"22\""), "{diff}");
        assert!(diff.contains("\"after\":\"FF\""), "{diff}");
        let label: String = conn
            .query_row("SELECT label FROM learned_sessions WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(label, "fiat_egea_dpf_regen");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn candump_and_jsonl_replay_parsers_work() {
        let log = parse_candump_line("(1.000001) can0 7E0#0322F190").unwrap();
        assert_eq!(log.can_id, 0x7E0);
        assert!(!log.extended);
        assert_eq!(log.data, vec![0x03, 0x22, 0xF1, 0x90]);
        assert_eq!(log.ts_us, Some(1_000_001));
        let ext = parse_candump_line("(2.5) can0 18DA10F1#0322F190").unwrap();
        assert!(ext.extended);
        assert_eq!(ext.can_id, 0x18DA10F1);
        let screen = parse_candump_line("can0  7E8   [4]  04 62 F1 80 01").unwrap();
        assert_eq!(screen.can_id, 0x7E8);
        assert_eq!(screen.data, vec![0x04, 0x62, 0xF1, 0x80, 0x01]);
        assert!(parse_candump_line("garbage").is_none());

        let dir = tmp_dir("replay");
        let jsonl = dir.join("2026-12-28_VIN.jsonl");
        fs::write(
            &jsonl,
            "{\"ts_ms\":1000,\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"data\":\"03 22 F1 80\"}\n\
             {\"ts_ms\":1001,\"dir\":\"rx\",\"id\":\"0x7E8\",\"extended\":false,\"data\":\"04 62 F1 80 01\"}\n\
             {\"event\":\"error\",\"dir\":\"rx\",\"error\":\"timeout\"}\n",
        )
        .unwrap();
        let frames = read_replay_file(&jsonl).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].dir, FrameDir::Tx);
        assert_eq!(frames[1].dir, FrameDir::Rx);
        let analysis = analyze_frames(&frames);
        assert_eq!(analysis.dids.len(), 1);
        assert_eq!(analysis.dids[0].did, 0xF180);
        assert!(analysis.pairs.iter().any(|p| p.request_id == 0x7E0 && p.response_id == 0x7E8));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn elm_monitor_line_parser_handles_11_and_29_bit_frames() {
        let f = parse_elm_monitor_line("7E8 06 62 F1 90 31 32 33").unwrap();
        assert_eq!(f.id, 0x7E8);
        assert!(!f.extended);
        assert_eq!(f.data, vec![0x06, 0x62, 0xF1, 0x90, 0x31, 0x32, 0x33]);
        let ext = parse_elm_monitor_line("18DAF110 04 62 F1 80 01").unwrap();
        assert!(ext.extended);
        assert_eq!(ext.id, 0x18DAF110);
        assert_eq!(ext.data, vec![0x04, 0x62, 0xF1, 0x80, 0x01]);
        assert!(parse_elm_monitor_line("SEARCHING...").is_none());
        assert!(parse_elm_monitor_line("NO DATA").is_none());
        assert!(parse_elm_monitor_line("OK").is_none());
        assert!(parse_elm_monitor_line("7E8").is_none());
    }

    #[test]
    fn elm_monitor_loopback_uses_atma_and_never_sends_uds_frames() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut commands: Vec<String> = Vec::new();
            let mut current: Vec<u8> = Vec::new();
            let mut byte = [0u8; 1];
            loop {
                match socket.read(&mut byte) {
                    Ok(0) => break,
                    Ok(_) => {
                        if byte[0] == b'\r' {
                            let command =
                                String::from_utf8_lossy(&current).trim().to_string();
                            current.clear();
                            if command.is_empty() {
                                continue;
                            }
                            commands.push(command.clone());
                            if command == "ATMA" {
                                let _ = socket.write_all(b"SEARCHING...\r");
                                let _ = socket.write_all(b"7E8 06 62 F1 90 31 32 33\r");
                                let _ = socket.write_all(b"18DAF110 04 62 F1 80 01\r");
                                let _ = socket.flush();
                            } else {
                                let _ = socket.write_all(b"OK\r\r>");
                                let _ = socket.flush();
                            }
                        } else {
                            current.push(byte[0]);
                        }
                    }
                    Err(_) => break,
                }
            }
            commands
        });
        let mut monitor = ElmMonitor::open(
            &addr.to_string(),
            115_200,
            6,
            Duration::from_millis(200),
        )
        .unwrap();
        let first = monitor.recv_frame().unwrap().expect("first frame");
        assert_eq!(first.id, 0x7E8);
        let second = monitor.recv_frame().unwrap().expect("second frame");
        assert_eq!(second.id, 0x18DAF110);
        assert!(second.extended);
        drop(monitor);
        let commands = handle.join().unwrap();
        assert!(commands.iter().all(|c| c.starts_with("AT")), "{commands:?}");
        assert!(commands.iter().any(|c| c == "ATMA"), "{commands:?}");
        assert!(commands.iter().any(|c| c == "ATSP6"), "{commands:?}");
        assert!(commands.iter().any(|c| c == "ATH1"), "{commands:?}");
        for command in &commands {
            let upper = command.to_ascii_uppercase();
            assert!(
                !upper.starts_with("22")
                    && !upper.starts_with("2E")
                    && !upper.starts_with("31")
                    && !upper.starts_with("14"),
                "monitor must never transmit a diagnostic frame: {command}"
            );
        }
    }

    #[test]
    fn malformed_and_unrelated_frames_do_not_panic() {
        let frames = vec![
            PassiveFrame {
                ts_us: None,
                can_id: 0x123,
                extended: false,
                data: vec![0x00, 0x01],
                dir: FrameDir::Unknown,
            },
            PassiveFrame {
                ts_us: None,
                can_id: 0x7E0,
                extended: false,
                data: vec![0x05, 0x22],
                dir: FrameDir::Unknown,
            },
            PassiveFrame {
                ts_us: None,
                can_id: 0x7E8,
                extended: false,
                data: vec![0x21, 0x62, 0xF1],
                dir: FrameDir::Unknown,
            },
            PassiveFrame {
                ts_us: None,
                can_id: 0x7E8,
                extended: false,
                data: vec![0x03, 0x7F, 0x22],
                dir: FrameDir::Unknown,
            },
            PassiveFrame {
                ts_us: None,
                can_id: 0x7E0,
                extended: false,
                data: vec![0xFF, 0xFF],
                dir: FrameDir::Unknown,
            },
        ];
        let analysis = analyze_frames(&frames);
        assert!(analysis.malformed_frames > 0);
        assert!(analysis.frames == 5);
    }
}
