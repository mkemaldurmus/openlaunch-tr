//! Synchronous UDS client over ISO-TP (single- and multi-frame requests,
//! 11-bit and 29-bit CAN ids). The SafetyMode gate runs before anything is
//! put on the bus, so real-vehicle read-only is enforced even if a caller
//! asks for a write.

use crate::brands::BrandProfile;
use crate::dtc;
use crate::health::FreezeFrameEntry;
use crate::isotp::{
    decode_flow_control, encode_flow_control, encode_frames, FlowControl, Reassembler,
};
use crate::transport::{Error, Frame, Result, SafetyMode, Transport};
use crate::write_preflight::{
    service_requires_preflight, validate_pid_responses, WritePreflight, BATTERY_VOLTAGE_PID,
    ENGINE_RPM_PID, PREFLIGHT_REQUEST_IDS,
};
use std::collections::BTreeMap;

/// Maximum number of consecutive NRC 0x78 (ResponsePending) replies a
/// single request awaits before giving up.
pub const MAX_RESPONSE_PENDING: usize = 64;

const REAL_SECURITY_DERIVER_REQUIRED: &str = "SecurityAccess (0x27) in real mode requires an explicit verified seed-key deriver; simulator key fallback is disabled";
const EMPTY_SECURITY_KEY: &str =
    "SecurityAccess key derivation returned no key; refusing to send key frame";

/// Whether `response_id` is an expected responder CAN id for a request sent
/// on `request_id`.
///
/// * Functional OBD-II `0x7DF` accepts `0x7E8..=0x7EF`.
/// * 11-bit physical ids `<= 0x7F7` expect the standard normal-fixed
///   response `request_id + 8`.
/// * 29-bit normal-fixed physical `0x18DA<target><tester>` expects the
///   swapped response `0x18DA<tester><target>`.
/// * 29-bit functional `0x18DB33F1` accepts `0x18DAF100..=0x18DAF1FF`.
/// * Any other/unknown id falls back to accepting any responder id (keeps
///   custom transports and arbitrary test ids working).
fn response_id_matches(request_id: u32, response_id: u32) -> bool {
    if request_id == 0x7DF {
        return (0x7E8..=0x7EF).contains(&response_id);
    }
    if request_id == 0x18DB33F1 {
        return (0x18DAF100..=0x18DAF1FF).contains(&response_id);
    }
    if request_id <= 0x7F7 {
        return response_id == request_id + 8;
    }
    if request_id & 0xFFFF_0000 == 0x18DA_0000 {
        let target = (request_id >> 8) & 0xFF;
        let tester = request_id & 0xFF;
        let expected = 0x18DA_0000 | (tester << 8) | target;
        return response_id == expected;
    }
    true
}

type KeyDeriver = Box<dyn Fn(&[u8]) -> Vec<u8>>;

pub struct UdsClient<'a, T: Transport> {
    transport: &'a mut T,
    mode: SafetyMode,
    fd_mode: bool,
    key_deriver: Option<KeyDeriver>,
    /// Desired non-default session per request id (auto-restored after an
    /// ECU reset / session drop).
    desired_session: Vec<(u32, u8)>,
    /// Last unlocked SecurityAccess level per request id (auto-redone when
    /// a request fails with `securityAccessDenied`).
    unlocked: Vec<(u32, u8)>,
    /// Cached successful RealWrite battery/RPM preflight (once per client).
    write_preflight: Option<WritePreflight>,
    /// Set once a profile-specific RealWrite preflight (KOEO/KOER) passed,
    /// so subsequent 0x27/0x2E steps in the same gated flow do not re-run the
    /// legacy KOEO-only preflight and reject a valid KOER routine.
    profile_preflight_passed: bool,
    /// Explicit request_id -> response_id overrides for OEM/custom CAN id
    /// pairs that do not follow the standard +8 / normal-fixed mapping.
    response_ids: Vec<(u32, u32)>,
}

pub struct FoundEcu {
    pub name: &'static str,
    pub request_id: u32,
    pub response_id: u32,
    pub vin: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SweptEcu {
    pub request_id: u32,
    pub response_id: u32,
}

/// Physical request ID ranges swept by [`sweep`]:
/// OBD/UDS engine+powertrain range, legacy 11-bit range, and the 0x300
/// range used by the BMW/Mercedes brand packs.
pub const STANDARD_SWEEP_RANGES: &[(u32, u32)] = &[
    (0x7E0, 0x7EF),
    (0x700, 0x77F),
    (0x300, 0x3FF),
];

impl<'a, T: Transport> UdsClient<'a, T> {
    pub fn new(transport: &'a mut T, mode: SafetyMode) -> Self {
        UdsClient {
            transport,
            mode,
            fd_mode: false,
            key_deriver: None,
            desired_session: Vec::new(),
            unlocked: Vec::new(),
            write_preflight: None,
            profile_preflight_passed: false,
            response_ids: Vec::new(),
        }
    }

    /// Install the seed→key deriver used by
    /// [`security_access_auto`](Self::security_access_auto)
    /// (e.g. a `crate::seedkey` algorithm with ECU parameters).
    pub fn set_key_deriver(&mut self, deriver: KeyDeriver) {
        self.key_deriver = Some(deriver);
    }

    /// Override the expected response CAN id for `request_id` when the OEM
    /// pair does not follow the standard 11-bit `+8` / 29-bit normal-fixed
    /// swap rule (e.g. Leaf `0x79B -> 0x7BB`, VW MEB extended IDs).
    pub fn set_response_id(&mut self, request_id: u32, response_id: u32) {
        self.response_ids.retain(|(req, _)| *req != request_id);
        self.response_ids.push((request_id, response_id));
    }

    fn response_matches(&self, request_id: u32, response_id: u32) -> bool {
        if let Some((_, expected)) = self
            .response_ids
            .iter()
            .rev()
            .find(|(req, _)| *req == request_id)
        {
            return *expected == response_id;
        }
        response_id_matches(request_id, response_id)
    }

    pub fn mode(&self) -> SafetyMode {
        self.mode
    }

    /// Enable CAN FD ISO-TP framing (64-byte frames) for requests.
    pub fn set_fd_mode(&mut self, fd: bool) {
        self.fd_mode = fd;
    }

    pub fn fd_mode(&self) -> bool {
        self.fd_mode
    }

    /// Send one UDS request (single-frame ISO-TP) and return the response payload.
    pub fn request(&mut self, request_id: u32, payload: &[u8]) -> Result<Vec<u8>> {
        self.request_with_id(request_id, payload).map(|(_, data)| data)
    }

    /// Like [`request`](Self::request) but also reports the responder's
    /// frame ID (the `response_id` in the brand profiles).
    ///
    /// Payloads up to 7 bytes go out as one ISO-TP single frame. Larger
    /// payloads use FF + CFs with Flow Control (FF/CF block size honoured;
    /// STmin ignored).
    ///
    /// Robustness: NRC 0x78 (ResponsePending) replies are awaited (bounded
    /// by [`MAX_RESPONSE_PENDING`]) until the final response arrives. If a
    /// request fails with 0x7F (serviceNotSupportedInActiveSession) or 0x33
    /// (securityAccessDenied) and this client remembers a desired session /
    /// SecurityAccess level for that ECU, the session is re-entered, the
    /// key is re-derived and the request is retried once.
    pub fn request_with_id(&mut self, request_id: u32, payload: &[u8]) -> Result<(u32, Vec<u8>)> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty UDS request".into()));
        }
        if request_id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "CAN id 0x{request_id:X} out of range"
            )));
        }
        self.check_request_gate(payload)?;
        let sid = payload[0];
        if self.mode == SafetyMode::RealWrite
            && matches!(sid, 0x2F | 0x31)
            && !self.profile_preflight_passed
        {
            return Err(Error::Blocked(format!(
                "service 0x{sid:02X} is blocked in RealWrite until a PreflightProfile check passes (call enforce_profile_preflight first; IoControlGuard is required for 0x2F)"
            )));
        }
        if service_requires_preflight(self.mode, sid) && !self.profile_preflight_passed {
            self.enforce_write_preflight()?;
        }
        match self.request_once(request_id, payload) {
            Err(Error::Nrc { service, code })
                if !matches!(sid, 0x10 | 0x11 | 0x27) && matches!(code, 0x7F | 0x33) =>
            {
                if self.restore_state(request_id)? {
                    self.request_once(request_id, payload)
                } else {
                    Err(Error::Nrc { service, code })
                }
            }
            other => other,
        }
    }

    /// Apply the SafetyMode service gate before anything reaches the bus.
    /// Callers must pass a non-empty payload.
    fn check_request_gate(&self, payload: &[u8]) -> Result<()> {
        let sid = payload[0];
        if !self.mode.allows_request(payload) {
            if sid == 0x10 {
                let sub = payload.get(1).copied().unwrap_or(0);
                return Err(Error::Blocked(format!(
                    "UDS session 0x10 0x{sub:02X} is blocked in {:?} mode (only 0x10 0x01 default and 0x10 0x03 extended reading sessions are allowed; programming session 0x02/bootloader is always blocked on a real vehicle)",
                    self.mode
                )));
            }
            return Err(Error::Blocked(format!(
                "service 0x{sid:02X} is blocked in {:?} mode ({}; RealReadOnly permits UDS 0x01/02/03/06/07/09/0A/10(01,03)/19/21/22/29(08)/3E, --allow-clear-dtc adds 0x14/OBD 04, and RealWrite only permits reads/clear, explicit SecurityAccess 0x27 and backup-guarded 0x2E (other write/control services blocked until snapshot/rollback exists))",
                self.mode,
                self.mode.as_str()
            )));
        }
        Ok(())
    }

    /// Send one already-gated request as ISO-TP frame(s) without waiting for
    /// a response. Used for suppressed TesterPresent keepalives.
    fn send_request_frames(&mut self, request_id: u32, payload: &[u8]) -> Result<()> {
        if request_id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "CAN id 0x{request_id:X} out of range"
            )));
        }
        let frames = if self.fd_mode {
            crate::isotp::encode_frames_fd(payload)?
        } else {
            encode_frames(payload)?
        };
        for frame in frames {
            self.transport.send(&Frame::for_id(request_id, frame))?;
        }
        Ok(())
    }

    /// Return the cached RealWrite preflight report, if it has run.
    pub fn write_preflight_report(&self) -> Option<&WritePreflight> {
        self.write_preflight.as_ref()
    }

    /// Mark that a stricter/appropriate [`PreflightProfile`] already passed
    /// for this client; internal gated helpers call this after
    /// `enforce_profile_preflight` succeeds.
    pub(crate) fn mark_profile_preflight_passed(&mut self) {
        self.profile_preflight_passed = true;
    }

    /// Enforce the RealWrite battery/RPM (KOEO) preflight once for this
    /// client. Reads OBD-II Mode 01 PID 0x42 (control module voltage, must be
    /// at least 11.8 V) and PID 0x0C (engine speed, must be 0 RPM) over the
    /// same transport. Any read failure or out-of-range value returns
    /// [`Error::Blocked`] before a write frame can be sent.
    pub fn enforce_write_preflight(&mut self) -> Result<WritePreflight> {
        if self.mode != SafetyMode::RealWrite {
            return Err(Error::Blocked(format!(
                "write preflight only applies to RealWrite mode (current mode {:?})",
                self.mode
            )));
        }
        if let Some(report) = &self.write_preflight {
            return Ok(report.clone());
        }
        let mut errors = Vec::new();
        for &request_id in PREFLIGHT_REQUEST_IDS {
            let voltage_response = match self.request_once(request_id, &[0x01, BATTERY_VOLTAGE_PID]) {
                Ok((_, data)) => match crate::write_preflight::decode_pid_response(BATTERY_VOLTAGE_PID, &data) {
                    Ok(_) => data,
                    Err(e) => {
                        errors.push(format!("0x{request_id:X} PID 0x42: {e}"));
                        continue;
                    }
                },
                Err(e) => {
                    errors.push(format!("0x{request_id:X} PID 0x42: {e}"));
                    continue;
                }
            };
            let rpm_response = match self.request_once(request_id, &[0x01, ENGINE_RPM_PID]) {
                Ok((_, data)) => data,
                Err(e) => {
                    errors.push(format!("0x{request_id:X} PID 0x0C: {e}"));
                    continue;
                }
            };
            let report = validate_pid_responses(&voltage_response, &rpm_response, request_id)?;
            self.write_preflight = Some(report.clone());
            return Ok(report);
        }
        Err(Error::Blocked(format!(
            "RealWrite preflight refused: could not read OBD-II PID 0x42/0x0C ({})",
            errors.join("; ")
        )))
    }

    /// Re-enter the remembered session and redo SecurityAccess for
    /// `request_id`; `Ok(false)` when nothing was remembered.
    fn restore_state(&mut self, request_id: u32) -> Result<bool> {
        let session = self
            .desired_session
            .iter()
            .find(|(id, _)| *id == request_id)
            .map(|(_, s)| *s);
        let unlock = self
            .unlocked
            .iter()
            .find(|(id, _)| *id == request_id)
            .map(|(_, l)| *l);
        if session.is_none() && unlock.is_none() {
            return Ok(false);
        }
        let mut restored = false;
        if let Some(session) = session {
            if session != 0x01 && self.mode.allows_request(&[0x10, session]) {
                let (_, data) = self.request_once(request_id, &[0x10, session])?;
                if data.len() < 2 || data[0] != 0x50 || data[1] != session {
                    return Err(Error::Protocol(
                        "unexpected session restore response".into(),
                    ));
                }
                restored = true;
            }
        }
        if let Some(level) = unlock {
            if self.mode.allows(0x27) {
                let deriver = self.key_deriver.take();
                let result = match deriver.as_deref() {
                    Some(derive) => self.security_exchange_raw(request_id, level, derive),
                    None if self.mode.is_real() => {
                        Err(Error::Blocked(REAL_SECURITY_DERIVER_REQUIRED.into()))
                    }
                    None => self.security_exchange_raw(
                        request_id,
                        level,
                        crate::sim::sim_key_for_seed,
                    ),
                };
                self.key_deriver = deriver;
                result?;
                restored = true;
            }
        }
        Ok(restored)
    }

    /// SecurityAccess exchange over the ungated internal sender (used by
    /// [`restore_state`]; callers have already checked `mode.allows(0x27)`).
    fn security_exchange_raw(
        &mut self,
        request_id: u32,
        level: u8,
        derive_key: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<()> {
        let (_, data) = self.request_once(request_id, &[0x27, level])?;
        if data.len() < 2 || data[0] != 0x67 || data[1] != level {
            return Err(Error::Protocol("unexpected seed response".into()));
        }
        let seed = &data[2..];
        if seed.is_empty() {
            return Err(Error::Protocol(
                "truncated SecurityAccess seed response".into(),
            ));
        }
        if seed.iter().all(|byte| *byte == 0) {
            // An all-zero seed means the ECU is already unlocked; no key is sent.
            return Ok(());
        }
        let key = derive_key(seed);
        if key.is_empty() {
            return Err(Error::Blocked(EMPTY_SECURITY_KEY.into()));
        }
        let mut payload = vec![0x27, level + 1];
        payload.extend_from_slice(&key);
        let (_, data) = self.request_once(request_id, &payload)?;
        if data.len() < 2 || data[0] != 0x67 || data[1] != level + 1 {
            return Err(Error::Protocol("unexpected security access response".into()));
        }
        Ok(())
    }

    /// One gated request/response exchange: NRC 0x78 (ResponsePending)
    /// replies are awaited until the final response.
    fn request_once(&mut self, request_id: u32, payload: &[u8]) -> Result<(u32, Vec<u8>)> {
        // Drop late/stale RX frames left over from an earlier exchange before
        // the new request goes on the bus.
        let _ = self.transport.drain_rx();
        let sid = payload[0];
        let frames = if self.fd_mode {
            crate::isotp::encode_frames_fd(payload)?
        } else {
            encode_frames(payload)?
        };
        if frames.len() == 1 {
            self.transport.send(&Frame::for_id(request_id, frames[0].clone()))?;
        } else {
            // First frame, then wait for Flow Control before sending CFs.
            self.transport.send(&Frame::for_id(request_id, frames[0].clone()))?;
            let mut fc = self.wait_flow_control(request_id)?;
            let mut sent_in_block: u16 = 0;
            for cf in &frames[1..] {
                if fc.block_size > 0 && sent_in_block == fc.block_size as u16 {
                    fc = self.wait_flow_control(request_id)?;
                    sent_in_block = 0;
                }
                self.transport.send(&Frame::for_id(request_id, cf.clone()))?;
                sent_in_block += 1;
            }
        }
        // Reassemble SF/FF/CF until one full message arrives. Ignore frames
        // from unrelated CAN ids; each expected responder id keeps its own
        // reassembler so interleaved traffic cannot corrupt the message.
        // On a First Frame answer with one tester Flow Control CTS on the
        // request id so the ECU can stream Consecutive Frames.
        let mut pending: BTreeMap<u32, Reassembler> = BTreeMap::new();
        let mut pending_count = 0usize;
        for _ in 0..4096 {
            let resp = self.transport.recv()?.ok_or(Error::Timeout)?;
            if !self.response_matches(request_id, resp.id) {
                continue;
            }
            let is_first_frame = resp.data.first().is_some_and(|b| b >> 4 == 1);
            let push_result = {
                let reassembler = pending.entry(resp.id).or_default();
                reassembler.push(&resp.data)
            };
            let maybe_complete = match push_result {
                Ok(data) => data,
                Err(e) => {
                    pending.remove(&resp.id);
                    return Err(e);
                }
            };
            if let Some(data) = maybe_complete {
                pending.remove(&resp.id);
                // A late positive TesterPresent response to our own suppressed
                // keepalive (ECUs that ignore the suppress bit) must not be
                // mistaken for the final response to the pending request.
                if pending_count > 0 && sid != 0x3E && data.first() == Some(&0x7E) {
                    continue;
                }
                if data.first() == Some(&0x7F) {
                    let nrc = data.get(2).copied().unwrap_or(0);
                    if nrc == 0x78 {
                        pending_count += 1;
                        if pending_count > MAX_RESPONSE_PENDING {
                            return Err(Error::Protocol(format!(
                                "too many NRC 0x78 response-pending replies ({pending_count})"
                            )));
                        }
                        if sid == 0x31 {
                            // Keep the diagnostic session alive while a
                            // long-running routine reports ResponsePending.
                            // 0x3E is read-class (allowed in every mode).
                            let keepalive = [0x3E, 0x80];
                            self.check_request_gate(&keepalive)?;
                            self.send_request_frames(request_id, &keepalive)?;
                        }
                        continue;
                    }
                    return Err(Error::Nrc { service: sid, code: nrc });
                }
                return Ok((resp.id, data));
            }
            if is_first_frame {
                self.transport.send(&Frame::for_id(
                    request_id,
                    encode_flow_control(0, 0, 0),
                ))?;
            }
        }
        Err(Error::Timeout)
    }

    /// Wait for a Flow Control frame with CTS status; WAIT loops, OVERFLOW
    /// is an error. Frames from unrelated CAN ids are ignored.
    fn wait_flow_control(&mut self, request_id: u32) -> Result<FlowControl> {
        let mut waits = 0usize;
        for _ in 0..4096 {
            let frame = self.transport.recv()?.ok_or(Error::Timeout)?;
            if !self.response_matches(request_id, frame.id) {
                continue;
            }
            let fc = decode_flow_control(&frame.data)?;
            match fc.status {
                0 => return Ok(fc),
                1 => {
                    waits += 1;
                    if waits >= 16 {
                        return Err(Error::Timeout);
                    }
                    continue;
                }
                2 => return Err(Error::Protocol("ISO-TP flow control overflow".into())),
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown ISO-TP flow control status {other}"
                    )))
                }
            }
        }
        Err(Error::Timeout)
    }

    /// DiagnosticSessionControl (0x10). Common sessions: 0x01 default, 0x03 extended.
    pub fn diagnostic_session_control(&mut self, request_id: u32, session: u8) -> Result<()> {
        let data = self.request(request_id, &[0x10, session])?;
        if data.len() < 2 || data[0] != 0x50 || data[1] != session {
            return Err(Error::Protocol("unexpected session control response".into()));
        }
        // Remember the desired session (non-default) for auto-restore and
        // drop any unlocked level: changing session relocks SecurityAccess.
        self.desired_session.retain(|(id, _)| *id != request_id);
        if session != 0x01 {
            self.desired_session.push((request_id, session));
        }
        self.unlocked.retain(|(id, _)| *id != request_id);
        Ok(())
    }

    /// TesterPresent (0x3E 0x00). Read-class, so allowed in both modes.
    pub fn tester_present(&mut self, request_id: u32) -> Result<()> {
        let data = self.request(request_id, &[0x3E, 0x00])?;
        if data.len() < 2 || data[0] != 0x7E || data[1] != 0x00 {
            return Err(Error::Protocol("unexpected tester present response".into()));
        }
        Ok(())
    }

    /// TesterPresent with suppressPosRspMsgIndicationBit set (`0x3E 0x80`).
    ///
    /// Read-class: permitted by every [`SafetyMode`] (the gate still runs).
    /// The frame is sent without waiting for a response because the ECU
    /// suppresses the positive reply. Used as a keepalive during long-running
    /// `0x31` routines and while waiting on `NRC 0x78`.
    pub fn tester_present_suppressed(&mut self, request_id: u32) -> Result<()> {
        let payload = [0x3E, 0x80];
        self.check_request_gate(&payload)?;
        self.send_request_frames(request_id, &payload)
    }

    /// ReadDataByIdentifier (0x22). Returns the raw data record.
    pub fn read_did(&mut self, request_id: u32, did: u16) -> Result<Vec<u8>> {
        let [hi, lo] = did.to_be_bytes();
        let data = self.request(request_id, &[0x22, hi, lo])?;
        if data.len() < 4 || data[0] != 0x62 || data[1] != hi || data[2] != lo {
            return Err(Error::Protocol(format!(
                "unexpected or incomplete read DID response for 0x{did:04X}"
            )));
        }
        Ok(data[3..].to_vec())
    }

    /// ReadDataByIdentifier (0x22) with several DIDs in one request.
    /// Returns `(did, data)` records in request order; an ECU may answer
    /// with fewer records than requested (missing DIDs stay absent).
    pub fn read_dids(&mut self, request_id: u32, dids: &[u16]) -> Result<Vec<(u16, Vec<u8>)>> {
        if dids.is_empty() {
            return Err(Error::Protocol("read_dids needs at least one DID".into()));
        }
        let mut payload = vec![0x22];
        for did in dids {
            payload.extend_from_slice(&did.to_be_bytes());
        }
        let data = self.request(request_id, &payload)?;
        if data.len() < 3 || data[0] != 0x62 {
            return Err(Error::Protocol("unexpected multi-DID read response".into()));
        }
        // Records arrive as [did_hi, did_lo, value...] repeated. Record
        // lengths are not self-describing, so each record ends where the
        // next requested DID echo (or the end of the payload) begins.
        let mut out: Vec<(u16, Vec<u8>)> = Vec::new();
        let mut pos = 1usize;
        let mut wanted = dids.to_vec();
        while pos + 2 <= data.len() && !wanted.is_empty() {
            let did = u16::from_be_bytes([data[pos], data[pos + 1]]);
            let Some(idx) = wanted.iter().position(|d| *d == did) else {
                return Err(Error::Protocol(format!(
                    "unexpected or duplicate DID 0x{did:04X} in multi-DID read response"
                )));
            };
            wanted.remove(idx);
            let value_start = pos + 2;
            if value_start >= data.len() {
                return Err(Error::Protocol(format!(
                    "incomplete multi-DID record for 0x{did:04X}"
                )));
            }
            let mut end = data.len();
            // The next record starts at the next echo of a still-wanted DID.
            let mut scan = value_start + 1;
            while scan + 2 <= data.len() {
                let candidate = u16::from_be_bytes([data[scan], data[scan + 1]]);
                if wanted.contains(&candidate) {
                    end = scan;
                    break;
                }
                scan += 1;
            }
            out.push((did, data[value_start..end].to_vec()));
            pos = end;
        }
        if pos != data.len() {
            return Err(Error::Protocol(
                "trailing bytes in multi-DID read response".into(),
            ));
        }
        Ok(out)
    }

    /// Read VIN (DID 0xF190).
    pub fn read_vin(&mut self, request_id: u32) -> Result<String> {
        let bytes = self.read_did(request_id, 0xF190)?;
        let vin = String::from_utf8_lossy(&bytes).trim_matches('\0').to_string();
        Ok(vin)
    }

    /// WriteDataByIdentifier (0x2E). Blocked in RealReadOnly mode by the core gate.
    pub fn write_did(&mut self, request_id: u32, did: u16, value: &[u8]) -> Result<()> {
        let [hi, lo] = did.to_be_bytes();
        let mut payload = vec![0x2E, hi, lo];
        payload.extend_from_slice(value);
        let data = self.request(request_id, &payload)?;
        if data.len() < 3 || data[0] != 0x6E || data[1] != hi || data[2] != lo {
            return Err(Error::Protocol(format!(
                "unexpected write DID response for 0x{did:04X}"
            )));
        }
        Ok(())
    }

    /// SecurityAccess (0x27) for the given seed subfunction (odd, e.g. 0x01
    /// = level 1). Requests a seed, derives the key via `derive_key`, and
    /// sends it back with `level + 1`.
    pub fn security_access(
        &mut self,
        request_id: u32,
        level: u8,
        derive_key: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<()> {
        self.security_exchange(request_id, level, derive_key)
    }

    /// SecurityAccess using the deriver installed via
    /// [`set_key_deriver`](Self::set_key_deriver). In simulation mode the
    /// simulator key is used when none is configured; in any real mode a
    /// missing deriver fails closed before any frame is sent.
    pub fn security_access_auto(&mut self, request_id: u32, level: u8) -> Result<()> {
        if self.key_deriver.is_none() && self.mode.is_real() {
            return Err(Error::Blocked(REAL_SECURITY_DERIVER_REQUIRED.into()));
        }
        let deriver = self.key_deriver.take();
        let result = match deriver.as_deref() {
            Some(derive) => self.security_exchange(request_id, level, derive),
            None => self.security_exchange(request_id, level, crate::sim::sim_key_for_seed),
        };
        self.key_deriver = deriver;
        result
    }

    fn security_exchange(
        &mut self,
        request_id: u32,
        level: u8,
        derive_key: impl FnOnce(&[u8]) -> Vec<u8>,
    ) -> Result<()> {
        let data = self.request(request_id, &[0x27, level])?;
        if data.len() < 2 || data[0] != 0x67 || data[1] != level {
            return Err(Error::Protocol("unexpected seed response".into()));
        }
        let seed = &data[2..];
        if seed.is_empty() {
            return Err(Error::Protocol(
                "truncated SecurityAccess seed response".into(),
            ));
        }
        if !seed.iter().all(|byte| *byte == 0) {
            let key = derive_key(seed);
            if key.is_empty() {
                return Err(Error::Blocked(EMPTY_SECURITY_KEY.into()));
            }
            let mut payload = vec![0x27, level + 1];
            payload.extend_from_slice(&key);
            let data = self.request(request_id, &payload)?;
            if data.len() < 2 || data[0] != 0x67 || data[1] != level + 1 {
                return Err(Error::Protocol("unexpected security access response".into()));
            }
        }
        // Remember the unlocked level so a reset/relock can be recovered.
        self.unlocked.retain(|(id, _)| *id != request_id);
        self.unlocked.push((request_id, level));
        Ok(())
    }

    /// RoutineControl (0x31). Returns any routine status/result record bytes.
    pub fn routine_control(
        &mut self,
        request_id: u32,
        sub: u8,
        routine_id: u16,
        option: &[u8],
    ) -> Result<Vec<u8>> {
        let [hi, lo] = routine_id.to_be_bytes();
        let mut payload = vec![0x31, sub, hi, lo];
        payload.extend_from_slice(option);
        let data = self.request(request_id, &payload)?;
        if data.len() < 4
            || data[0] != 0x71
            || data[1] != sub
            || data[2] != hi
            || data[3] != lo
        {
            return Err(Error::Protocol(format!(
                "unexpected routine control response for 0x{routine_id:04X}"
            )));
        }
        Ok(data[4..].to_vec())
    }

    pub fn start_routine(&mut self, request_id: u32, routine_id: u16) -> Result<Vec<u8>> {
        self.routine_control(request_id, 0x01, routine_id, &[])
    }

    pub fn stop_routine(&mut self, request_id: u32, routine_id: u16) -> Result<Vec<u8>> {
        self.routine_control(request_id, 0x02, routine_id, &[])
    }

    pub fn routine_results(&mut self, request_id: u32, routine_id: u16) -> Result<Vec<u8>> {
        self.routine_control(request_id, 0x03, routine_id, &[])
    }

    /// Bounded `0x31 0x03` (RequestRoutineResults) poll loop with a
    /// suppressed TesterPresent (`0x3E 0x80`) keepalive before each poll.
    ///
    /// Calls `done` with the routine status/result bytes returned by each
    /// poll and returns the first accepted result. Gives up with a protocol
    /// error after `max_polls` polls. Every poll is still bounded by
    /// [`MAX_RESPONSE_PENDING`] and sends a keepalive on each `NRC 0x78`.
    ///
    /// In modes where `0x31` is blocked (e.g. RealReadOnly) this returns
    /// [`Error::Blocked`] before sending even a TesterPresent frame.
    pub fn poll_routine_results<F>(
        &mut self,
        request_id: u32,
        routine_id: u16,
        max_polls: usize,
        mut done: F,
    ) -> Result<Vec<u8>>
    where
        F: FnMut(&[u8]) -> bool,
    {
        if max_polls == 0 {
            return Err(Error::Protocol(
                "routine poll requires max_polls >= 1".into(),
            ));
        }
        let [hi, lo] = routine_id.to_be_bytes();
        let probe = [0x31, 0x03, hi, lo];
        self.check_request_gate(&probe)?;
        let mut last = Vec::new();
        for _ in 0..max_polls {
            self.tester_present_suppressed(request_id)?;
            let result = self.routine_control(request_id, 0x03, routine_id, &[])?;
            if done(&result) {
                return Ok(result);
            }
            last = result;
        }
        Err(Error::Protocol(format!(
            "routine 0x{routine_id:04X} did not complete after {max_polls} poll(s) (last result {last:02X?})"
        )))
    }

    /// Send one RealWrite-gated ISO 14229-1:2020 Authentication (`0x29`)
    /// request and return the validated positive `0x69 <subfunction>` payload.
    ///
    /// Every `0x29` subfunction other than the read-only `0x29 0x08`
    /// capability probe stays blocked for raw [`request`](Self::request)
    /// calls in real tiers. This dedicated path fails closed with
    /// [`Error::Blocked`] before sending a frame in every mode except
    /// [`SafetyMode::RealWrite`], enforces the KOEO write preflight, and
    /// delegates framing/NRC `0x78`/multi-frame handling to
    /// [`request_once`](Self::request_once).
    fn authentication_request_once(
        &mut self,
        request_id: u32,
        payload: &[u8],
        subfunction: u8,
    ) -> Result<Vec<u8>> {
        if self.mode != SafetyMode::RealWrite {
            return Err(Error::Blocked(format!(
                "UDS Authentication (0x29 0x{subfunction:02X}) requires SafetyMode::RealWrite (--allow-write); current mode {:?}",
                self.mode
            )));
        }
        if request_id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "CAN id 0x{request_id:X} out of range"
            )));
        }
        self.enforce_write_preflight()?;
        let (_, data) = match self.request_once(request_id, payload) {
            Err(Error::Nrc { service, code }) if matches!(code, 0x7F | 0x33) => {
                if self.restore_state(request_id)? {
                    self.request_once(request_id, payload)?
                } else {
                    return Err(Error::Nrc { service, code });
                }
            }
            other => other?,
        };
        if data.len() < 2
            || data[0] != AUTHENTICATION_POSITIVE_RESPONSE_SID
            || data[1] != subfunction
        {
            return Err(Error::Protocol(format!(
                "unexpected Authentication (0x29 0x{subfunction:02X}) response: {data:02X?}"
            )));
        }
        Ok(data)
    }

    /// ISO 14229-1:2020 `0x29 0x00` deAuthenticate. RealWrite + KOEO gated.
    pub fn de_authenticate(
        &mut self,
        request_id: u32,
    ) -> Result<AuthenticationReturnValueResponse> {
        let payload = [AUTHENTICATION_SERVICE_ID, AUTHENTICATION_DEAUTHENTICATE];
        let data =
            self.authentication_request_once(request_id, &payload, AUTHENTICATION_DEAUTHENTICATE)?;
        AuthenticationReturnValueResponse::decode(&data, AUTHENTICATION_DEAUTHENTICATE)
    }

    /// ISO 14229-1:2020 `0x29 0x01` verifyCertificateUnidirectional.
    /// RealWrite + KOEO gated; NRC 0x78 and multi-frame ISO-TP are handled by
    /// the shared request path.
    pub fn verify_certificate_unidirectional(
        &mut self,
        request_id: u32,
        comm_config: u8,
        client_cert: &[u8],
        client_challenge: &[u8],
    ) -> Result<VerifyCertificateResponse> {
        self.verify_certificate(
            request_id,
            AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL,
            comm_config,
            client_cert,
            client_challenge,
        )
    }

    /// ISO 14229-1:2020 `0x29 0x02` verifyCertificateBidirectional.
    /// RealWrite + KOEO gated.
    pub fn verify_certificate_bidirectional(
        &mut self,
        request_id: u32,
        comm_config: u8,
        client_cert: &[u8],
        client_challenge: &[u8],
    ) -> Result<VerifyCertificateResponse> {
        self.verify_certificate(
            request_id,
            AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL,
            comm_config,
            client_cert,
            client_challenge,
        )
    }

    fn verify_certificate(
        &mut self,
        request_id: u32,
        subfunction: u8,
        comm_config: u8,
        client_cert: &[u8],
        client_challenge: &[u8],
    ) -> Result<VerifyCertificateResponse> {
        let request = VerifyCertificateRequest {
            subfunction,
            comm_config,
            client_cert: client_cert.to_vec(),
            client_challenge: client_challenge.to_vec(),
        };
        let payload = request.encode()?;
        let data = self.authentication_request_once(request_id, &payload, subfunction)?;
        VerifyCertificateResponse::decode(&data)
    }

    /// ISO 14229-1:2020 `0x29 0x03` proofOfOwnership. Submits the caller's
    /// signed proof (plus optional ephemeral public key) and requires a
    /// successful `69 03` AuthenticationComplete response. RealWrite + KOEO
    /// gated; the proof bytes are sent unchanged and never generated here.
    pub fn proof_of_ownership(
        &mut self,
        request_id: u32,
        proof_of_ownership: &[u8],
        ephemeral_pub_key: Option<&[u8]>,
    ) -> Result<AuthenticationReturnValueResponse> {
        let request = ProofOfOwnershipRequest {
            proof_of_ownership: proof_of_ownership.to_vec(),
            ephemeral_pub_key: ephemeral_pub_key.map(|key| key.to_vec()),
        };
        let payload = request.encode()?;
        let data = self.authentication_request_once(
            request_id,
            &payload,
            AUTHENTICATION_PROOF_OF_OWNERSHIP,
        )?;
        let response =
            AuthenticationReturnValueResponse::decode(&data, AUTHENTICATION_PROOF_OF_OWNERSHIP)?;
        if !response.is_success() {
            return Err(Error::Protocol(format!(
                "Authentication (0x29 0x03 proofOfOwnership) did not complete successfully: returnValue 0x{:02X}",
                response.return_value
            )));
        }
        Ok(response)
    }

    /// ISO 14229-1:2020 `0x29 0x04` transmitCertificate. RealWrite + KOEO
    /// gated.
    pub fn transmit_certificate(
        &mut self,
        request_id: u32,
        certificate_evaluation_id: u16,
        certificate: &[u8],
    ) -> Result<AuthenticationReturnValueResponse> {
        let request = TransmitCertificateRequest {
            certificate_evaluation_id,
            certificate: certificate.to_vec(),
        };
        let payload = request.encode()?;
        let data = self.authentication_request_once(
            request_id,
            &payload,
            AUTHENTICATION_TRANSMIT_CERTIFICATE,
        )?;
        AuthenticationReturnValueResponse::decode(&data, AUTHENTICATION_TRANSMIT_CERTIFICATE)
    }

    /// Crate-private RealWrite-only challenge fetch for the legitimate SFD
    /// prepare flow. Sends `31 01 <resolved_rid> <role_or_option>` only in
    /// [`SafetyMode::RealWrite`] after the KOEO write preflight; every other
    /// mode returns [`Error::Blocked`] without sending a frame.
    pub(crate) fn fetch_explicit_sfd_challenge(
        &mut self,
        request_id: u32,
        resolved_rid: u16,
        role_or_option: &[u8],
    ) -> Result<Vec<u8>> {
        if self.mode != SafetyMode::RealWrite {
            return Err(Error::Blocked(format!(
                "SFD challenge fetch via 0x31 requires SafetyMode::RealWrite (--allow-write); current mode {:?}",
                self.mode
            )));
        }
        let [hi, lo] = resolved_rid.to_be_bytes();
        let mut request_payload = vec![0x31, 0x01, hi, lo];
        request_payload.extend_from_slice(role_or_option);
        if request_payload.len() > 0xFFF {
            return Err(Error::Protocol(
                "SFD challenge request exceeds ISO-TP multi-frame max 4095".into(),
            ));
        }
        self.enforce_write_preflight()?;
        let (_, data) = match self.request_once(request_id, &request_payload) {
            Err(Error::Nrc { service, code }) if matches!(code, 0x7F | 0x33) => {
                if self.restore_state(request_id)? {
                    self.request_once(request_id, &request_payload)?
                } else {
                    return Err(Error::Nrc { service, code });
                }
            }
            other => other?,
        };
        if data.len() < 4 || data[0] != 0x71 || data[1] != 0x01 || data[2] != hi || data[3] != lo {
            return Err(Error::Protocol(format!(
                "unexpected SFD challenge routine response for resolved RID 0x{resolved_rid:04X}"
            )));
        }
        Ok(data[4..].to_vec())
    }

    /// Crate-private RealWrite-only path for the legitimate SFD user-token
    /// helper ([`crate::sfd::submit_user_sfd_token`]).
    ///
    /// RoutineControl (`0x31`) remains blocked for ordinary callers in every
    /// real tier. This method accepts only a pre-built
    /// `31 01 <resolved_rid>` start-routine payload carrying non-empty
    /// caller-supplied user token bytes, enforces [`SafetyMode::RealWrite`]
    /// and the KOEO write preflight, and handles NRC 0x78 / multi-frame
    /// requests through [`Self::request_once`]. It never generates tokens.
    pub(crate) fn submit_explicit_sfd_routine_start(
        &mut self,
        request_id: u32,
        resolved_rid: u16,
        request_payload: &[u8],
    ) -> Result<Vec<u8>> {
        if self.mode != SafetyMode::RealWrite {
            return Err(Error::Blocked(format!(
                "SFD user token submission requires SafetyMode::RealWrite (--allow-write); current mode {:?}",
                self.mode
            )));
        }
        let [hi, lo] = resolved_rid.to_be_bytes();
        if request_payload.len() <= 4
            || request_payload.len() > 0xFFF
            || request_payload[0] != 0x31
            || request_payload[1] != 0x01
            || request_payload[2] != hi
            || request_payload[3] != lo
        {
            return Err(Error::Protocol(format!(
                "SFD token request must be a 5..=4095-byte RoutineControl startRoutine payload (31 01 {hi:02X} {lo:02X}) with non-empty user token bytes"
            )));
        }
        self.enforce_write_preflight()?;
        let (_, data) = match self.request_once(request_id, request_payload) {
            Err(Error::Nrc { service, code }) if matches!(code, 0x7F | 0x33) => {
                if self.restore_state(request_id)? {
                    self.request_once(request_id, request_payload)?
                } else {
                    return Err(Error::Nrc { service, code });
                }
            }
            other => other?,
        };
        if data.len() < 4
            || data[0] != 0x71
            || data[1] != 0x01
            || data[2] != hi
            || data[3] != lo
        {
            return Err(Error::Protocol(format!(
                "unexpected SFD token routine response for resolved RID 0x{resolved_rid:04X}"
            )));
        }
        Ok(data[4..].to_vec())
    }

    /// Read DTCs (0x19 0x02) with their status bytes (ISO 14229 layout:
    /// 4 bytes per DTC = 3-byte DTC + status byte).
    pub fn read_dtc_records(&mut self, request_id: u32) -> Result<Vec<DtcRecord>> {
        let data = self.request(request_id, &[0x19, 0x02, 0xFF])?;
        if data.len() < 3 || data[0] != 0x59 || data[1] != 0x02 {
            return Err(Error::Protocol("unexpected DTC response".into()));
        }
        parse_dtc_records(&data[3..], "ReadDTCInformation 0x02")
    }

    /// Read DTCs (0x19 0x02). Returns 5-char codes like "P0301".
    pub fn read_dtcs(&mut self, request_id: u32) -> Result<Vec<String>> {
        Ok(self
            .read_dtc_records(request_id)?
            .into_iter()
            .map(|r| r.code)
            .collect())
    }

    /// Clear DTCs (`0x14`) for an explicit 3-byte `groupOfDTC` (`[hi, mid, lo]`;
    /// all groups is `[0xFF, 0xFF, 0xFF]`). Blocked in RealReadOnly mode by
    /// the core gate; positive response must be `0x54`.
    pub fn clear_dtcs_group(&mut self, request_id: u32, group: [u8; 3]) -> Result<()> {
        let data = self.request(request_id, &[0x14, group[0], group[1], group[2]])?;
        if data.first() != Some(&0x54) {
            return Err(Error::Protocol(format!(
                "unexpected ClearDTC response: {data:02X?}"
            )));
        }
        Ok(())
    }

    /// Clear all DTCs (`0x14 0xFF 0xFF 0xFF`). Blocked in RealReadOnly mode
    /// by the core gate.
    pub fn clear_dtcs(&mut self, request_id: u32) -> Result<()> {
        self.clear_dtcs_group(request_id, [0xFF, 0xFF, 0xFF])
    }

    /// ECUReset (0x11). Reset types: 0x01 hard, 0x02 key-off-on, 0x03 soft.
    /// Blocked in RealReadOnly mode by the core gate.
    pub fn ecu_reset(&mut self, request_id: u32, reset_type: u8) -> Result<()> {
        let data = self.request(request_id, &[0x11, reset_type])?;
        if data.len() < 2 || data[0] != 0x51 || data[1] != reset_type {
            return Err(Error::Protocol("unexpected ECU reset response".into()));
        }
        Ok(())
    }

    /// InputOutputControlByIdentifier (0x2F). `control` is 0x00 return
    /// control to ECU, 0x01 reset to default, 0x02 freeze current state or
    /// 0x03 short-term adjustment (with `state`). Returns the response bytes
    /// after the `6F <did>` echo: `[control, state...]`.
    pub fn input_output_control(
        &mut self,
        request_id: u32,
        did: u16,
        control: u8,
        state: &[u8],
    ) -> Result<Vec<u8>> {
        let [hi, lo] = did.to_be_bytes();
        let mut payload = vec![0x2F, hi, lo, control];
        payload.extend_from_slice(state);
        let data = self.request(request_id, &payload)?;
        if data.len() < 4 || data[0] != 0x6F || data[1] != hi || data[2] != lo {
            return Err(Error::Protocol(format!(
                "unexpected IO control response for DID 0x{did:04X}"
            )));
        }
        Ok(data[3..].to_vec())
    }

    /// Perform an InputOutputControlByIdentifier short-term adjustment
    /// (`0x2F <did_hi> <did_lo> 0x03 <state>`) and return an RAII
    /// [`IoControlGuard`] that automatically sends
    /// `0x2F <did_hi> <did_lo> 0x00` (returnControlToECU) on drop.
    ///
    /// Uses the same safety-gated [`input_output_control`](Self::input_output_control)
    /// path, so modes that block `0x2F` (RealReadOnly and all real tiers
    /// today) refuse the initial adjustment before any frame is sent.
    pub fn input_output_control_short_term(
        &mut self,
        request_id: u32,
        did: u16,
        state: &[u8],
    ) -> Result<IoControlGuard<'_, 'a, T>> {
        self.input_output_control(request_id, did, 0x03, state)?;
        Ok(IoControlGuard {
            client: self,
            request_id,
            did,
            active: true,
        })
    }

    /// ControlDTCSetting (0x85): 0x01 on, 0x02 off. Blocked in real mode.
    pub fn control_dtc_setting(&mut self, request_id: u32, setting: u8) -> Result<()> {
        let data = self.request(request_id, &[0x85, setting])?;
        if data.len() < 2 || data[0] != 0xC5 || data[1] != setting {
            return Err(Error::Protocol(
                "unexpected control DTC setting response".into(),
            ));
        }
        Ok(())
    }

    /// CommunicationControl (0x28): control type (0x00..0x03) and
    /// communication type (0x01 normal, 0x02 network, 0x03 both).
    pub fn communication_control(
        &mut self,
        request_id: u32,
        control_type: u8,
        communication_type: u8,
    ) -> Result<()> {
        let data = self.request(
            request_id,
            &[0x28, control_type, communication_type],
        )?;
        if data.len() < 2 || data[0] != 0x68 || data[1] != control_type {
            return Err(Error::Protocol(
                "unexpected communication control response".into(),
            ));
        }
        Ok(())
    }

    /// ReadDTCInformation (0x19) subfunction 0x01:
    /// reportNumberOfDTCByStatusMask.
    pub fn dtc_count(&mut self, request_id: u32, status_mask: u8) -> Result<DtcCount> {
        let data = self.request(request_id, &[0x19, 0x01, status_mask])?;
        if data.len() < 6 || data[0] != 0x59 || data[1] != 0x01 {
            return Err(Error::Protocol("unexpected DTC count response".into()));
        }
        Ok(DtcCount {
            availability_mask: data[2],
            format: data[3],
            count: u16::from_be_bytes([data[4], data[5]]),
        })
    }

    /// ReadDTCInformation (0x19) subfunction 0x0A: reportSupportedDTC.
    /// Includes DTCs whose status byte is 0x00 (supported but not stored).
    pub fn read_supported_dtcs(&mut self, request_id: u32) -> Result<Vec<DtcRecord>> {
        let data = self.request(request_id, &[0x19, 0x0A])?;
        parse_dtc_list(&data, 0x0A)
    }

    fn read_dtc_detail(
        &mut self,
        request_id: u32,
        sub: u8,
        code: &str,
        record: u8,
    ) -> Result<(String, u8, u8, u8, Vec<u8>)> {
        let dtc_bytes = dtc::encode_uds(code, 0x2F)?;
        let data = self.request(
            request_id,
            &[0x19, sub, dtc_bytes[0], dtc_bytes[1], dtc_bytes[2], record],
        )?;
        if data.len() < 7 || data[0] != 0x59 || data[1] != sub {
            return Err(Error::Protocol(format!(
                "unexpected DTC detail response for subfunction 0x{sub:02X}"
            )));
        }
        if data[2..5] != dtc_bytes {
            return Err(Error::Protocol(
                "DTC detail response echoes a different DTC".into(),
            ));
        }
        if record != 0xFF && data[6] != record {
            return Err(Error::Protocol(format!(
                "DTC detail response echoes record 0x{:02X}, expected 0x{record:02X}",
                data[6]
            )));
        }
        Ok((
            code.to_ascii_uppercase(),
            data[4],
            data[5],
            data[6],
            data[7..].to_vec(),
        ))
    }

    /// ReadDTCInformation (0x19) subfunction 0x04:
    /// reportDTCSnapshotRecordByDTCNumber. Returns the raw snapshot record
    /// data bytes (after DTC status and record number).
    pub fn read_dtc_snapshot(
        &mut self,
        request_id: u32,
        code: &str,
        record: u8,
    ) -> Result<DtcSnapshotRecord> {
        let (code, failure_type, status, record, data) =
            self.read_dtc_detail(request_id, 0x04, code, record)?;
        Ok(DtcSnapshotRecord { code, failure_type, status, record, data })
    }

    /// ReadDTCInformation (0x19) subfunction 0x06:
    /// reportDTCExtDataRecordByDTCNumber. Returns the raw extended data
    /// bytes after the echoed DTC status and record number.
    pub fn read_dtc_extended_data(
        &mut self,
        request_id: u32,
        code: &str,
        record: u8,
    ) -> Result<DtcExtendedDataRecord> {
        let (code, failure_type, status, record, data) =
            self.read_dtc_detail(request_id, 0x06, code, record)?;
        Ok(DtcExtendedDataRecord { code, failure_type, status, record, data })
    }
}

/// ISO 14229-1:2020 Authentication service id.
pub const AUTHENTICATION_SERVICE_ID: u8 = 0x29;
/// Positive response service id for Authentication (`0x29 + 0x40`).
pub const AUTHENTICATION_POSITIVE_RESPONSE_SID: u8 = 0x69;
/// `0x29 0x00` deAuthenticate.
pub const AUTHENTICATION_DEAUTHENTICATE: u8 = 0x00;
/// `0x29 0x01` verifyCertificateUnidirectional.
pub const AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL: u8 = 0x01;
/// `0x29 0x02` verifyCertificateBidirectional.
pub const AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL: u8 = 0x02;
/// `0x29 0x03` proofOfOwnership.
pub const AUTHENTICATION_PROOF_OF_OWNERSHIP: u8 = 0x03;
/// `0x29 0x04` transmitCertificate.
pub const AUTHENTICATION_TRANSMIT_CERTIFICATE: u8 = 0x04;
/// `0x29 0x08` authenticationConfiguration (read-only capability probe).
pub const AUTHENTICATION_CONFIGURATION: u8 = 0x08;
/// `returnValue == 0x00` indicates Authentication success in the ISO
/// 14229-1:2020 Authentication positive response.
pub const AUTHENTICATION_RETURN_SUCCESS: u8 = 0x00;

fn push_u16_len_prefixed(out: &mut Vec<u8>, field: &str, bytes: &[u8]) -> Result<()> {
    let len = u16::try_from(bytes.len()).map_err(|_| {
        Error::Protocol(format!(
            "Authentication field '{field}' length {} exceeds u16",
            bytes.len()
        ))
    })?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_u16_len_prefixed<'a>(data: &'a [u8], pos: &mut usize, field: &str) -> Result<&'a [u8]> {
    if *pos + 2 > data.len() {
        return Err(Error::Protocol(format!(
            "truncated Authentication {field} length at byte {}",
            *pos
        )));
    }
    let len = u16::from_be_bytes([data[*pos], data[*pos + 1]]) as usize;
    *pos += 2;
    if *pos + len > data.len() {
        return Err(Error::Protocol(format!(
            "truncated Authentication {field}: declared {len} bytes, {} available",
            data.len() - *pos
        )));
    }
    let value = &data[*pos..*pos + len];
    *pos += len;
    Ok(value)
}

/// `0x29 0x00` deAuthenticate request payload (`29 00`).
pub fn encode_authentication_deauthenticate() -> Vec<u8> {
    vec![AUTHENTICATION_SERVICE_ID, AUTHENTICATION_DEAUTHENTICATE]
}

/// Structured ISO 14229-1:2020 request for `0x29 0x01`
/// verifyCertificateUnidirectional and `0x29 0x02`
/// verifyCertificateBidirectional.
///
/// Wire layout: `29 <01|02> <commConfig> <certLen:u16 BE> <clientCert>
/// <challengeLen:u16 BE> <clientChallenge>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyCertificateRequest {
    /// `0x01` (unidirectional) or `0x02` (bidirectional).
    pub subfunction: u8,
    pub comm_config: u8,
    pub client_cert: Vec<u8>,
    pub client_challenge: Vec<u8>,
}

impl VerifyCertificateRequest {
    pub fn unidirectional(comm_config: u8, client_cert: &[u8], client_challenge: &[u8]) -> Self {
        Self {
            subfunction: AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL,
            comm_config,
            client_cert: client_cert.to_vec(),
            client_challenge: client_challenge.to_vec(),
        }
    }

    pub fn bidirectional(comm_config: u8, client_cert: &[u8], client_challenge: &[u8]) -> Self {
        Self {
            subfunction: AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL,
            comm_config,
            client_cert: client_cert.to_vec(),
            client_challenge: client_challenge.to_vec(),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        if !matches!(
            self.subfunction,
            AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL | AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL
        ) {
            return Err(Error::Protocol(format!(
                "verifyCertificate subfunction must be 0x01 or 0x02, got 0x{:02X}",
                self.subfunction
            )));
        }
        let mut out = vec![
            AUTHENTICATION_SERVICE_ID,
            self.subfunction,
            self.comm_config,
        ];
        push_u16_len_prefixed(&mut out, "clientCertificate", &self.client_cert)?;
        push_u16_len_prefixed(&mut out, "clientChallenge", &self.client_challenge)?;
        if out.len() > 0xFFF {
            return Err(Error::Protocol(format!(
                "Authentication request {} bytes exceeds ISO-TP multi-frame max 4095",
                out.len()
            )));
        }
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < 3
            || data[0] != AUTHENTICATION_SERVICE_ID
            || !matches!(
                data[1],
                AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL
                    | AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL
            )
        {
            return Err(Error::Protocol(
                "invalid verifyCertificate (0x29 0x01/0x02) request header".into(),
            ));
        }
        let subfunction = data[1];
        let comm_config = data[2];
        let mut pos = 3usize;
        let cert = read_u16_len_prefixed(data, &mut pos, "clientCertificate")?.to_vec();
        let challenge = read_u16_len_prefixed(data, &mut pos, "clientChallenge")?.to_vec();
        if pos != data.len() {
            return Err(Error::Protocol(
                "trailing bytes after verifyCertificate request".into(),
            ));
        }
        Ok(Self {
            subfunction,
            comm_config,
            client_cert: cert,
            client_challenge: challenge,
        })
    }
}

/// Structured ISO 14229-1:2020 positive response for `0x29 0x01` /
/// `0x29 0x02`: `69 <sub> <returnValue> <challengeLen:u16 BE> <ecuChallenge>
/// [<ephemeralKeyLen:u16 BE> <ephemeralPublicKey>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyCertificateResponse {
    pub subfunction: u8,
    pub return_value: u8,
    pub ecu_challenge: Vec<u8>,
    pub ephemeral_pub_key: Vec<u8>,
}

impl VerifyCertificateResponse {
    pub fn is_success(&self) -> bool {
        self.return_value == AUTHENTICATION_RETURN_SUCCESS
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        if !matches!(
            self.subfunction,
            AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL | AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL
        ) {
            return Err(Error::Protocol(format!(
                "verifyCertificate response subfunction must be 0x01 or 0x02, got 0x{:02X}",
                self.subfunction
            )));
        }
        let mut out = vec![
            AUTHENTICATION_POSITIVE_RESPONSE_SID,
            self.subfunction,
            self.return_value,
        ];
        push_u16_len_prefixed(&mut out, "challengeEcu", &self.ecu_challenge)?;
        push_u16_len_prefixed(&mut out, "ephemeralPublicKey", &self.ephemeral_pub_key)?;
        if out.len() > 0xFFF {
            return Err(Error::Protocol(format!(
                "Authentication response {} bytes exceeds ISO-TP multi-frame max 4095",
                out.len()
            )));
        }
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < 3
            || data[0] != AUTHENTICATION_POSITIVE_RESPONSE_SID
            || !matches!(
                data[1],
                AUTHENTICATION_VERIFY_CERT_UNIDIRECTIONAL
                    | AUTHENTICATION_VERIFY_CERT_BIDIRECTIONAL
            )
        {
            return Err(Error::Protocol(
                "invalid verifyCertificate (0x69 0x01/0x02) response header".into(),
            ));
        }
        let subfunction = data[1];
        let return_value = data[2];
        let mut pos = 3usize;
        let challenge = read_u16_len_prefixed(data, &mut pos, "challengeEcu")?.to_vec();
        let ephemeral = if pos < data.len() {
            read_u16_len_prefixed(data, &mut pos, "ephemeralPublicKey")?.to_vec()
        } else {
            Vec::new()
        };
        if pos != data.len() {
            return Err(Error::Protocol(
                "trailing bytes after verifyCertificate response".into(),
            ));
        }
        Ok(Self {
            subfunction,
            return_value,
            ecu_challenge: challenge,
            ephemeral_pub_key: ephemeral,
        })
    }
}

/// Structured positive response for `0x29 0x00` / `0x29 0x03` / `0x29 0x04`:
/// `69 <sub> <returnValue>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthenticationReturnValueResponse {
    pub subfunction: u8,
    pub return_value: u8,
}

impl AuthenticationReturnValueResponse {
    pub fn is_success(&self) -> bool {
        self.return_value == AUTHENTICATION_RETURN_SUCCESS
    }

    pub fn encode(&self) -> Vec<u8> {
        vec![
            AUTHENTICATION_POSITIVE_RESPONSE_SID,
            self.subfunction,
            self.return_value,
        ]
    }

    pub fn decode(data: &[u8], expected_subfunction: u8) -> Result<Self> {
        if data.len() != 3
            || data[0] != AUTHENTICATION_POSITIVE_RESPONSE_SID
            || data[1] != expected_subfunction
        {
            return Err(Error::Protocol(format!(
                "unexpected Authentication 0x69 0x{expected_subfunction:02X} response: {data:02X?}"
            )));
        }
        Ok(Self {
            subfunction: data[1],
            return_value: data[2],
        })
    }
}

/// Structured ISO 14229-1:2020 `0x29 0x03` proofOfOwnership request:
/// `29 03 <proofLen:u16 BE> <proofOfOwnership> [<keyLen:u16 BE>
/// <ephemeralPublicKey>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofOfOwnershipRequest {
    pub proof_of_ownership: Vec<u8>,
    pub ephemeral_pub_key: Option<Vec<u8>>,
}

impl ProofOfOwnershipRequest {
    pub fn encode(&self) -> Result<Vec<u8>> {
        if self.proof_of_ownership.is_empty() {
            return Err(Error::Protocol(
                "proofOfOwnership payload must not be empty".into(),
            ));
        }
        let mut out = vec![AUTHENTICATION_SERVICE_ID, AUTHENTICATION_PROOF_OF_OWNERSHIP];
        push_u16_len_prefixed(&mut out, "proofOfOwnership", &self.proof_of_ownership)?;
        if let Some(key) = &self.ephemeral_pub_key {
            push_u16_len_prefixed(&mut out, "ephemeralPublicKey", key)?;
        }
        if out.len() > 0xFFF {
            return Err(Error::Protocol(format!(
                "Authentication request {} bytes exceeds ISO-TP multi-frame max 4095",
                out.len()
            )));
        }
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < 4
            || data[0] != AUTHENTICATION_SERVICE_ID
            || data[1] != AUTHENTICATION_PROOF_OF_OWNERSHIP
        {
            return Err(Error::Protocol(
                "invalid proofOfOwnership (0x29 0x03) request header".into(),
            ));
        }
        let mut pos = 2usize;
        let proof = read_u16_len_prefixed(data, &mut pos, "proofOfOwnership")?.to_vec();
        if proof.is_empty() {
            return Err(Error::Protocol(
                "proofOfOwnership payload must not be empty".into(),
            ));
        }
        let ephemeral_pub_key = if pos < data.len() {
            Some(read_u16_len_prefixed(data, &mut pos, "ephemeralPublicKey")?.to_vec())
        } else {
            None
        };
        if pos != data.len() {
            return Err(Error::Protocol(
                "trailing bytes after proofOfOwnership request".into(),
            ));
        }
        Ok(Self {
            proof_of_ownership: proof,
            ephemeral_pub_key,
        })
    }
}

/// Structured ISO 14229-1:2020 `0x29 0x04` transmitCertificate request:
/// `29 04 <certificateEvaluationId:u16 BE> <certLen:u16 BE> <certificate>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransmitCertificateRequest {
    pub certificate_evaluation_id: u16,
    pub certificate: Vec<u8>,
}

impl TransmitCertificateRequest {
    pub fn encode(&self) -> Result<Vec<u8>> {
        if self.certificate.is_empty() {
            return Err(Error::Protocol(
                "transmitCertificate payload must not be empty".into(),
            ));
        }
        let [hi, lo] = self.certificate_evaluation_id.to_be_bytes();
        let mut out = vec![
            AUTHENTICATION_SERVICE_ID,
            AUTHENTICATION_TRANSMIT_CERTIFICATE,
            hi,
            lo,
        ];
        push_u16_len_prefixed(&mut out, "certificate", &self.certificate)?;
        if out.len() > 0xFFF {
            return Err(Error::Protocol(format!(
                "Authentication request {} bytes exceeds ISO-TP multi-frame max 4095",
                out.len()
            )));
        }
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        if data.len() < 6
            || data[0] != AUTHENTICATION_SERVICE_ID
            || data[1] != AUTHENTICATION_TRANSMIT_CERTIFICATE
        {
            return Err(Error::Protocol(
                "invalid transmitCertificate (0x29 0x04) request header".into(),
            ));
        }
        let certificate_evaluation_id = u16::from_be_bytes([data[2], data[3]]);
        let mut pos = 4usize;
        let certificate = read_u16_len_prefixed(data, &mut pos, "certificate")?.to_vec();
        if certificate.is_empty() {
            return Err(Error::Protocol(
                "transmitCertificate payload must not be empty".into(),
            ));
        }
        if pos != data.len() {
            return Err(Error::Protocol(
                "trailing bytes after transmitCertificate request".into(),
            ));
        }
        Ok(Self {
            certificate_evaluation_id,
            certificate,
        })
    }
}

/// Convenience helper for building a `0x29 0x03` proofOfOwnership request.
pub fn encode_proof_of_ownership_request(
    proof_of_ownership: &[u8],
    ephemeral_pub_key: Option<&[u8]>,
) -> Result<Vec<u8>> {
    ProofOfOwnershipRequest {
        proof_of_ownership: proof_of_ownership.to_vec(),
        ephemeral_pub_key: ephemeral_pub_key.map(|key| key.to_vec()),
    }
    .encode()
}

/// RAII guard for `0x2F` InputOutputControlByIdentifier short-term
/// adjustment (`0x03`).
///
/// On drop the guard sends `0x2F <did_hi> <did_lo> 0x00`
/// (returnControlToECU) through the client's safety-gated
/// [`UdsClient::input_output_control`] path, on both normal exit and early
/// error/unwind. Because Rust's `Drop` cannot return a `Result`, the drop
/// cleanup is **best-effort**: transport/protocol/NRC failures are not
/// propagated and do not panic. Modes that block `0x2F` (including every
/// real tier today) reject the return-control frame in the gate and send
/// nothing. Callers that must confirm the return-control response should
/// call [`release`](Self::release) explicitly before the guard drops (and
/// inspect its `Result`); `Drop` then becomes a no-op.
pub struct IoControlGuard<'guard, 'client, T: Transport> {
    client: &'guard mut UdsClient<'client, T>,
    request_id: u32,
    did: u16,
    active: bool,
}

impl<'guard, 'client, T: Transport> IoControlGuard<'guard, 'client, T> {
    /// Arm a guard for a DID whose control has already been taken (e.g. via
    /// [`UdsClient::input_output_control`] with control `0x03`). Prefer
    /// [`UdsClient::input_output_control_short_term`], which performs the
    /// short-term adjustment and arms the guard in one step.
    pub fn new(
        client: &'guard mut UdsClient<'client, T>,
        request_id: u32,
        did: u16,
    ) -> Self {
        IoControlGuard {
            client,
            request_id,
            did,
            active: true,
        }
    }

    pub fn request_id(&self) -> u32 {
        self.request_id
    }

    pub fn did(&self) -> u16 {
        self.did
    }

    /// Whether returnControlToECU still needs to be sent.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Send `0x2F <did_hi> <did_lo> 0x00` (returnControlToECU) explicitly and
    /// disarm the guard on success. Returns any gate/protocol/NRC error; on
    /// failure the guard stays armed so `Drop` makes one more best-effort
    /// attempt.
    pub fn release(&mut self) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        self.client
            .input_output_control(self.request_id, self.did, 0x00, &[])?;
        self.active = false;
        Ok(())
    }
}

impl<T: Transport> Drop for IoControlGuard<'_, '_, T> {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        // Best-effort cleanup on normal exit, early return or unwind. The
        // call still goes through the service gate and response validation;
        // errors cannot be propagated from Drop and are intentionally
        // ignored rather than panicking. Use `release()` for checked cleanup.
        let _ = self
            .client
            .input_output_control(self.request_id, self.did, 0x00, &[]);
        self.active = false;
    }
}

fn parse_dtc_records(data: &[u8], context: &str) -> Result<Vec<DtcRecord>> {
    if !data.len().is_multiple_of(4) {
        return Err(Error::Protocol(format!(
            "{context}: DTC payload of {} bytes is not a multiple of 4",
            data.len()
        )));
    }
    let mut out = Vec::with_capacity(data.len() / 4);
    for chunk in data.as_chunks::<4>().0 {
        let code = dtc::decode_uds(&chunk[..3])?;
        out.push(DtcRecord {
            code,
            status: chunk[3],
            failure_type: chunk[2],
            snapshot: None,
            extended: None,
            snapshot_entries: Vec::new(),
            extended_entries: Vec::new(),
            obdex_title: None,
            obdex_causes: Vec::new(),
            local_description: None,
            local_description_tr: None,
            dtc_source: None,
            dtc_tier: None,
        });
    }
    Ok(out)
}

fn parse_dtc_list(data: &[u8], sub: u8) -> Result<Vec<DtcRecord>> {
    if data.len() < 3 || data[0] != 0x59 || data[1] != sub {
        return Err(Error::Protocol(format!(
            "unexpected DTC list response for subfunction 0x{sub:02X}"
        )));
    }
    parse_dtc_records(&data[3..], &format!("ReadDTCInformation 0x{sub:02X}"))
}

/// One UDS DTC record returned by ReadDTCInformation (0x19 0x02 / 0x0A).
/// `snapshot`/`extended` stay `None` unless explicitly enriched via
/// `read_dtc_snapshot`/`read_dtc_extended_data` (0x19 0x04/0x06).
#[derive(Clone, Debug, PartialEq)]
pub struct DtcRecord {
    pub code: String,
    pub status: u8,
    pub failure_type: u8,
    pub snapshot: Option<DtcSnapshotRecord>,
    pub extended: Option<DtcExtendedDataRecord>,
    /// Decoded snapshot DID entries (DB/OBD/raw) when enrichment ran.
    pub snapshot_entries: Vec<FreezeFrameEntry>,
    /// Decoded OEM DID entries appended to extended data when present.
    pub extended_entries: Vec<FreezeFrameEntry>,
    /// OBDex enriched title when an OBDex database was supplied.
    pub obdex_title: Option<String>,
    /// OBDex likely-cause labels (English), when available.
    pub obdex_causes: Vec<String>,
    /// Resolved local/OEM DTC description when `--auto9` / `--dtc-table`
    /// sources are supplied to `health` (never guessed).
    pub local_description: Option<String>,
    /// Resolved Turkish description when available.
    pub local_description_tr: Option<String>,
    /// Resolver source label (`auto9:<Manufacturer>`, `family:<scope>`,
    /// `brand:<scope>`, `obdex`, `builtin`, ...).
    pub dtc_source: Option<String>,
    /// Resolver tier (1 brand, 2 family, 3 OEM/generic).
    pub dtc_tier: Option<u8>,
}

/// Result of ReadDTCInformation 0x19 0x01 (number of DTCs by status mask).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DtcCount {
    pub availability_mask: u8,
    pub format: u8,
    pub count: u16,
}

/// Result of ReadDTCInformation 0x19 0x04 (snapshot / freeze-frame record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcSnapshotRecord {
    pub code: String,
    pub failure_type: u8,
    pub status: u8,
    pub record: u8,
    pub data: Vec<u8>,
}

/// Result of ReadDTCInformation 0x19 0x06 (extended data record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcExtendedDataRecord {
    pub code: String,
    pub failure_type: u8,
    pub status: u8,
    pub record: u8,
    pub data: Vec<u8>,
}

/// Scan a DID range with ReadDataByIdentifier (0x22, read-class so it also
/// works in RealReadOnly mode). Negative responses and timeouts are skipped;
/// transport errors abort the scan.
pub fn scan_dids<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    start: u16,
    end: u16,
) -> Result<Vec<(u16, Vec<u8>)>> {
    let mut found = Vec::new();
    for did in start..=end {
        match client.read_did(request_id, did) {
            Ok(data) => found.push((did, data)),
            Err(Error::Nrc { .. }) | Err(Error::Timeout) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

/// Probe every ECU in a brand pack by reading its VIN.
pub fn autoscan<T: Transport>(
    client: &mut UdsClient<T>,
    brand: &BrandProfile,
) -> Result<Vec<FoundEcu>> {
    let mut found = Vec::new();
    for ecu in brand.ecus {
        if let Ok(vin) = client.read_vin(ecu.request_id) {
            found.push(FoundEcu {
                name: ecu.name,
                request_id: ecu.request_id,
                response_id: ecu.response_id,
                vin,
            });
        }
    }
    Ok(found)
}

/// Sweep physical request IDs in the given inclusive ranges with
/// TesterPresent (0x3E 0x00) and return every responder with the frame ID
/// it answered from. TesterPresent is read-class, so this also works in
/// RealReadOnly mode.
pub fn sweep<T: Transport>(
    client: &mut UdsClient<T>,
    ranges: &[(u32, u32)],
) -> Result<Vec<SweptEcu>> {
    let mut found = Vec::new();
    for &(start, end) in ranges {
        for req in start..=end {
            match client.request_with_id(req, &[0x3E, 0x00]) {
                Ok((source, data)) if data.first() == Some(&0x7E) => {
                    found.push(SweptEcu { request_id: req, response_id: source });
                }
                Ok(_) | Err(Error::Timeout) | Err(Error::Nrc { .. }) => {}
                Err(e) => return Err(e),
            }
        }
    }
    found.sort_by_key(|e| e.request_id);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::{
        sim_key_for_seed, MockTransport, ROUTINE_OIL_RESET, SESSION_DEFAULT, SESSION_EXTENDED,
        WRITABLE_CODING_DID,
    };

    fn unlock<T: Transport>(client: &mut UdsClient<T>, req: u32) {
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        client
            .security_access(req, 0x01, sim_key_for_seed)
            .unwrap();
    }

    struct ScriptedUds {
        responses: std::collections::VecDeque<Vec<u8>>,
        frames: Vec<Frame>,
        queue: std::collections::VecDeque<Frame>,
    }

    impl ScriptedUds {
        fn new(responses: Vec<Vec<u8>>) -> Self {
            ScriptedUds {
                responses: responses.into(),
                frames: Vec::new(),
                queue: Default::default(),
            }
        }
    }

    impl Transport for ScriptedUds {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.frames.push(frame.clone());
            // One tester request releases the whole scripted response
            // sequence (e.g. several NRC 0x78 pending replies then the
            // final response).
            while let Some(payload) = self.responses.pop_front() {
                if let Ok(encoded) = crate::isotp::encode_frames(&payload) {
                    for f in encoded {
                        self.queue.push_back(Frame::for_id(0x7E8, f));
                    }
                }
            }
            Ok(())
        }
        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn clear_dtcs_group_sends_three_byte_group_on_wire() {
        let mut scripted = ScriptedUds::new(vec![
            vec![0x54],
            vec![0x54],
            vec![0x54],
            vec![0x54],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.clear_dtcs(0x7E0).unwrap();
            client.clear_dtcs_group(0x7E0, [0xFF, 0x00, 0x00]).unwrap();
            client.clear_dtcs_group(0x7E0, [0x40, 0x00, 0x00]).unwrap();
            client.clear_dtcs_group(0x7E0, [0x12, 0x34, 0x56]).unwrap();
        }
        let payloads: Vec<Vec<u8>> = scripted
            .frames
            .iter()
            .map(|f| crate::isotp::decode_single_frame(&f.data).unwrap())
            .collect();
        assert_eq!(
            payloads,
            vec![
                vec![0x14, 0xFF, 0xFF, 0xFF],
                vec![0x14, 0xFF, 0x00, 0x00],
                vec![0x14, 0x40, 0x00, 0x00],
                vec![0x14, 0x12, 0x34, 0x56],
            ]
        );
    }

    #[test]
    fn nrc_0x78_response_pending_is_not_a_failure() {
        let mut vin_response = vec![0x62, 0xF1, 0x90];
        vin_response.extend_from_slice(b"VF112345678901234");
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x22, 0x78],
            vec![0x7F, 0x22, 0x78],
            vin_response.clone(),
        ]);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        let data = client.request(0x7E0, &[0x22, 0xF1, 0x90]).unwrap();
        assert_eq!(data, vin_response);
        // The original request plus one tester Flow Control CTS for the final
        // multi-frame VIN response; pending replies are awaited.
        assert_eq!(scripted.frames.len(), 2);
        assert_eq!(scripted.frames[1].id, 0x7E0);
        assert_eq!(scripted.frames[1].data, vec![0x30, 0x00, 0x00]);

        // Pending followed by a real NRC still surfaces the final NRC.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x22, 0x78],
            vec![0x7F, 0x22, 0x31],
        ]);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        let err = client.request(0x7E0, &[0x22, 0x12, 0x34]).unwrap_err();
        assert!(
            matches!(err, Error::Nrc { service: 0x22, code: 0x31 }),
            "{err:?}"
        );

        // An endless stream of pending responses is bounded.
        let pending = vec![0x7F, 0x22, 0x78];
        let responses = std::iter::repeat_n(pending, super::MAX_RESPONSE_PENDING + 2)
            .collect::<Vec<_>>();
        let mut scripted = ScriptedUds::new(responses);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        let err = client.request(0x7E0, &[0x22, 0x12, 0x34]).unwrap_err();
        assert!(err.to_string().contains("pending"), "{err}");
    }

    #[test]
    fn session_and_security_are_restored_after_ecu_reset() {
        let brand = by_id("renault").unwrap();
        let req = brand.ecus[0].request_id;
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        client
            .diagnostic_session_control(req, SESSION_EXTENDED)
            .unwrap();
        client.security_access_auto(req, 0x01).unwrap();
        let coding = vec![0xAA, 0xBB, 0xCC, 0xDD];
        client
            .write_did(req, WRITABLE_CODING_DID, &coding)
            .unwrap();

        // ECU reset drops the session to default and relocks SecurityAccess.
        client.ecu_reset(req, crate::sim::RESET_SOFT).unwrap();
        // The next write transparently re-enters the extended session,
        // redoes SecurityAccess and retries once.
        let coding2 = vec![0x11, 0x22, 0x33];
        client
            .write_did(req, WRITABLE_CODING_DID, &coding2)
            .unwrap();
        assert_eq!(
            client.read_did(req, WRITABLE_CODING_DID).unwrap(),
            coding2
        );

        // Explicitly returning to the default session clears the remembered
        // state: no silent restore afterwards.
        client
            .diagnostic_session_control(req, SESSION_DEFAULT)
            .unwrap();
        let err = client
            .write_did(req, WRITABLE_CODING_DID, &[0x01])
            .unwrap_err();
        assert!(
            matches!(err, Error::Nrc { service: 0x2E, code: 0x7F }),
            "{err:?}"
        );
    }

    #[test]
    fn sim_autoscan_finds_all_ecus_and_reads_vin() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let found = autoscan(&mut client, brand).unwrap();
        assert_eq!(found.len(), brand.ecus.len());
        assert!(found.iter().all(|f| f.vin == brand.vin));
    }

    #[test]
    fn sim_clear_dtcs_empties_list() {
        let brand = by_id("fiat").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        assert_eq!(client.read_dtcs(req).unwrap().len(), brand.dtcs.len());
        client.clear_dtcs(req).unwrap();
        assert!(client.read_dtcs(req).unwrap().is_empty());
    }

    #[test]
    fn real_readonly_blocks_clear_but_allows_reads() {
        let brand = by_id("ford").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        let req = brand.ecus[0].request_id;
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        assert!(!client.read_dtcs(req).unwrap().is_empty());
        match client.clear_dtcs(req) {
            Err(Error::Blocked(_)) => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        // Nothing was sent, so the simulator DTCs are untouched.
        assert!(!client.read_dtcs(req).unwrap().is_empty());
    }

    #[test]
    fn real_readonly_blocks_writes_and_routines_but_allows_tester_present() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        let req = brand.ecus[0].request_id;
        assert!(matches!(
            client.write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4]),
            Err(Error::Blocked(_))
        ));
        assert!(matches!(
            client.start_routine(req, ROUTINE_OIL_RESET),
            Err(Error::Blocked(_))
        ));
        client.tester_present(req).unwrap();
        let found = sweep(&mut client, &[(0x7E0, 0x7EF)]).unwrap();
        assert_eq!(
            found,
            vec![
                SweptEcu { request_id: 0x7E0, response_id: 0x7E8 },
                SweptEcu { request_id: 0x7E1, response_id: 0x7E9 },
            ]
        );
    }

    #[test]
    fn security_access_auto_uses_configured_deriver() {
        let brand = by_id("renault").unwrap();
        let req = brand.ecus[0].request_id;

        // XOR deriver from the seedkey port (equivalent to the simulator
        // key bytes) unlocks through the auto path.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        client.set_key_deriver(Box::new(|seed| {
            crate::seedkey::unlock("xor", seed, &[0xA5, 0x5A, 0xA5, 0x5A])
                .expect("xor params")
        }));
        client.security_access_auto(req, 0x01).unwrap();
        client
            .write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4])
            .unwrap();

        // No deriver configured: simulator key fallback.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        client.security_access_auto(req, 0x01).unwrap();

        // Wrong deriver surfaces invalidKey from the ECU.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        client.set_key_deriver(Box::new(|_seed| vec![0, 0, 0, 0]));
        assert_eq!(
            client.security_access_auto(req, 0x01),
            Err(Error::Nrc { service: 0x27, code: 0x35 })
        );
    }

    #[test]
    fn sim_write_did_requires_extended_session_and_security() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;

        // Default session: service not supported in active session.
        assert_eq!(
            client.write_did(req, WRITABLE_CODING_DID, &[0xDE, 0xAD, 0xBE, 0xEF]),
            Err(Error::Nrc { service: 0x2E, code: 0x7F })
        );

        // Extended session but locked.
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        assert_eq!(
            client.write_did(req, WRITABLE_CODING_DID, &[0xDE, 0xAD, 0xBE, 0xEF]),
            Err(Error::Nrc { service: 0x2E, code: 0x33 })
        );

        // Wrong key is rejected with invalidKey.
        assert_eq!(
            client.security_access(req, 0x01, |_| vec![0, 0, 0, 0]),
            Err(Error::Nrc { service: 0x27, code: 0x35 })
        );

        // Correct key unlocks, write persists and reads back.
        client
            .security_access(req, 0x01, sim_key_for_seed)
            .unwrap();
        client
            .write_did(req, WRITABLE_CODING_DID, &[0xDE, 0xAD, 0xBE, 0xEF])
            .unwrap();
        assert_eq!(
            client.read_did(req, WRITABLE_CODING_DID).unwrap(),
            vec![0xDE, 0xAD, 0xBE, 0xEF]
        );

        // Unknown DID is rejected as requestOutOfRange.
        assert_eq!(
            client.write_did(req, 0x1234, &[0x00]),
            Err(Error::Nrc { service: 0x2E, code: 0x31 })
        );
    }

    #[test]
    fn sim_switching_back_to_default_session_relocks() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        unlock(&mut client, req);
        client.clear_dtcs(req).unwrap();
        client.diagnostic_session_control(req, SESSION_DEFAULT).unwrap();
        assert_eq!(
            client.write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4]),
            Err(Error::Nrc { service: 0x2E, code: 0x7F })
        );
    }

    #[test]
    fn sim_routine_control_flow() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        unlock(&mut client, req);

        assert_eq!(client.start_routine(req, ROUTINE_OIL_RESET).unwrap(), vec![0x01]);
        assert_eq!(client.routine_results(req, ROUTINE_OIL_RESET).unwrap(), vec![0x01]);
        assert_eq!(client.stop_routine(req, ROUTINE_OIL_RESET).unwrap(), vec![0x02]);
        assert_eq!(client.routine_results(req, ROUTINE_OIL_RESET).unwrap(), vec![0x02]);
        assert_eq!(
            client.start_routine(req, 0x1234),
            Err(Error::Nrc { service: 0x31, code: 0x31 })
        );
    }

    #[test]
    fn sim_sweep_finds_brand_topology() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let found = sweep(&mut client, STANDARD_SWEEP_RANGES).unwrap();
        let ids: Vec<(u32, u32)> = found.iter().map(|e| (e.request_id, e.response_id)).collect();
        assert_eq!(
            ids,
            vec![(0x720, 0x728), (0x760, 0x768), (0x7E0, 0x7E8), (0x7E1, 0x7E9)]
        );
    }

    #[test]
    fn sim_sweep_finds_300_range_brand_ecus() {
        let brand = by_id("bmw").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let found = sweep(&mut client, STANDARD_SWEEP_RANGES).unwrap();
        let ids: Vec<(u32, u32)> = found.iter().map(|e| (e.request_id, e.response_id)).collect();
        assert_eq!(
            ids,
            vec![
                (0x300, 0x308), (0x310, 0x318), (0x330, 0x338), (0x340, 0x348),
                (0x350, 0x358), (0x360, 0x368), (0x370, 0x378), (0x380, 0x388),
                (0x390, 0x398),
            ]
        );
    }

    #[test]
    fn sim_did_scan_finds_known_dids_in_both_modes() {
        let brand = by_id("renault").unwrap();
        let req = brand.ecus[0].request_id;
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, mode);
            let found = scan_dids(&mut client, req, 0xF180, 0xF1FF).unwrap();
            let dids: Vec<u16> = found.iter().map(|(d, _)| *d).collect();
            assert_eq!(
                dids,
                vec![
                    0xF186, 0xF187, 0xF188, 0xF189, 0xF18A, 0xF18C, 0xF190, 0xF193, 0xF195,
                    0xF197, WRITABLE_CODING_DID
                ]
            );
            let value = |did: u16| -> Vec<u8> {
                found.iter().find(|(d, _)| *d == did).unwrap().1.clone()
            };
            assert_eq!(value(0xF186), vec![SESSION_DEFAULT]);
            assert_eq!(value(0xF190), brand.vin.as_bytes());
            assert_eq!(value(WRITABLE_CODING_DID), vec![0x00, 0x00, 0x00, 0x00]);
            assert_eq!(value(0xF187).len(), 16);
            assert_eq!(value(0xF18C).len(), 16);
            assert_eq!(value(0xF197), {
                let mut name = vec![b' '; 20];
                name[..6].copy_from_slice(b"Engine");
                name
            });
        }
    }

    #[test]
    fn sim_advanced_uds_ecu_reset_and_io_control() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;

        // Reset is rejected with an unknown reset type.
        assert_eq!(
            client.ecu_reset(req, 0x7F),
            Err(Error::Nrc { service: 0x11, code: 0x12 })
        );
        unlock(&mut client, req);
        client.write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4]).unwrap();

        // IO control before security/after unlock; need fresh session+security.
        let fan = crate::sim::IO_COOLING_FAN;
        let rec = client.input_output_control(req, fan, 0x03, &[75]).unwrap();
        assert_eq!(rec, vec![0x03, 75]);
        assert_eq!(
            client.input_output_control(req, fan, 0x03, &[101]),
            Err(Error::Nrc { service: 0x2F, code: 0x31 })
        );
        assert_eq!(
            client.input_output_control(req, 0x1234, 0x03, &[1]),
            Err(Error::Nrc { service: 0x2F, code: 0x31 })
        );
        assert_eq!(
            client.input_output_control(req, fan, 0x07, &[1]),
            Err(Error::Nrc { service: 0x2F, code: 0x12 })
        );
        assert_eq!(
            client.input_output_control(req, fan, 0x03, &[]),
            Err(Error::Nrc { service: 0x2F, code: 0x13 })
        );
        assert_eq!(
            client.input_output_control(req, fan, 0x02, &[]).unwrap(),
            vec![0x02, 75]
        );
        assert_eq!(
            client.input_output_control(req, fan, 0x01, &[]).unwrap(),
            vec![0x01, 0]
        );
        assert_eq!(
            client.input_output_control(req, fan, 0x00, &[]).unwrap(),
            vec![0x00]
        );

        // Harsh reset returns to default session and relocks; coding persists.
        client.ecu_reset(req, crate::sim::RESET_HARD).unwrap();
        // A read still works in the default session and shows the reset state.
        assert_eq!(client.read_did(req, 0xF186).unwrap(), vec![SESSION_DEFAULT]);
        assert_eq!(
            client.read_did(req, WRITABLE_CODING_DID).unwrap(),
            vec![1, 2, 3, 4]
        );
        // The next write transparently re-enters the extended session,
        // redoes SecurityAccess and succeeds.
        client.write_did(req, WRITABLE_CODING_DID, &[9]).unwrap();
        assert_eq!(
            client.read_did(req, WRITABLE_CODING_DID).unwrap(),
            vec![9]
        );
        assert_eq!(
            client.read_did(req, 0xF186).unwrap(),
            vec![SESSION_EXTENDED]
        );
    }

    #[test]
    fn sim_advanced_uds_control_services() {
        let brand = by_id("fiat").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;

        // Session-gated services need extended session.
        assert_eq!(
            client.control_dtc_setting(req, 0x02),
            Err(Error::Nrc { service: 0x85, code: 0x7F })
        );
        assert_eq!(
            client.communication_control(req, 0x00, 0x01),
            Err(Error::Nrc { service: 0x28, code: 0x7F })
        );
        client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
        client.control_dtc_setting(req, 0x02).unwrap();
        assert_eq!(
            client.control_dtc_setting(req, 0x09),
            Err(Error::Nrc { service: 0x85, code: 0x12 })
        );
        client.communication_control(req, 0x03, 0x01).unwrap();
        assert_eq!(
            client.communication_control(req, 0x00, 0x09),
            Err(Error::Nrc { service: 0x28, code: 0x12 })
        );

        // Real mode blocks every control service, including communication.
        drop(client);
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        for (result, service) in [
            (client.ecu_reset(req, crate::sim::RESET_SOFT).map(|_| ()), 0x11),
            (
                client
                    .control_dtc_setting(req, 0x02)
                    .map(|_| ()),
                0x85,
            ),
            (
                client.communication_control(req, 0x00, 0x01).map(|_| ()),
                0x28,
            ),
            (
                client
                    .input_output_control(req, crate::sim::IO_HORN, 0x03, &[1])
                    .map(|_| ()),
                0x2F,
            ),
        ] {
            assert!(
                matches!(result, Err(Error::Blocked(_))),
                "service 0x{service:02X} should be blocked, got {result:?}"
            );
        }
    }

    #[test]
    fn sim_dtc_information_subfunctions_snapshots_and_extended_data() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        let code = brand.dtcs[0].0;

        let count = client.dtc_count(req, 0xFF).unwrap();
        assert_eq!(count.count as usize, brand.dtcs.len());
        assert_eq!(count.availability_mask, 0xFF);
        assert_eq!(count.format, 0x01);
        assert_eq!(client.dtc_count(req, 0x00).unwrap().count, 0);

        let supported = client.read_supported_dtcs(req).unwrap();
        assert_eq!(supported.len(), brand.dtcs.len());
        assert!(supported.iter().all(|d| d.status == crate::sim::SIM_DTC_STATUS));

        let snapshot = client.read_dtc_snapshot(req, code, 0x01).unwrap();
        assert_eq!(snapshot.code, code);
        assert_eq!(snapshot.record, 0x01);
        assert_eq!(snapshot.status, crate::sim::SIM_DTC_STATUS);
        let entries =
            crate::obd::snapshot_entries(&snapshot.data).expect("snapshot layout");
        assert_eq!(entries.len(), 4);
        let dids: Vec<u16> = entries.iter().map(|(d, _)| *d).collect();
        assert_eq!(dids, vec![0x0104, 0x0105, 0x010C, 0x010D]);
        let rpm = crate::obd::decode_pid(0x0C, &entries[2].1).unwrap();
        assert_eq!(rpm.value, Some(1450.0));
        let coolant = crate::obd::decode_pid(0x05, &entries[1].1).unwrap();
        assert_eq!(coolant.value, Some(72.0));
        // Whole-record request (0xFF) is accepted too.
        assert_eq!(
            client.read_dtc_snapshot(req, code, 0xFF).unwrap().record,
            0xFF
        );
        assert_eq!(
            client.read_dtc_snapshot(req, "P0999", 0x01),
            Err(Error::Nrc { service: 0x19, code: 0x31 })
        );

        let ext = client.read_dtc_extended_data(req, code, 0x01).unwrap();
        assert_eq!(ext.code, code);
        assert!(ext.data.len() >= 8);
        assert_eq!(ext.data[0], 3); // occurrence counter
        assert_eq!(ext.data[1], 15); // aging counter
        assert_eq!(
            u32::from_be_bytes([ext.data[2], ext.data[3], ext.data[4], ext.data[5]]),
            123_456
        );

        // Reading with a required session extended and unlocked: 0x19 is read-class.
        // After clear, supported DTCs remain with status 0.
        client.clear_dtcs(req).unwrap();
        let after = client.read_supported_dtcs(req).unwrap();
        assert!(after.iter().all(|d| d.status == 0x00));
        assert_eq!(client.dtc_count(req, 0xFF).unwrap().count, 0);
        assert_eq!(
            client.read_dtc_snapshot(req, code, 0x01),
            Err(Error::Nrc { service: 0x19, code: 0x31 })
        );
        assert!(client.read_dtc_records(req).unwrap().is_empty());
        // Unsupported subfunction -> incorrectSubFunction.
        assert_eq!(
            client.request(req, &[0x19, 0x03]),
            Err(Error::Nrc { service: 0x19, code: 0x12 })
        );
    }

    #[test]
    fn sim_multi_did_batch_read_one_request() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;

        let records = client
            .read_dids(req, &[0xF190, 0x2001, 0x2008, WRITABLE_CODING_DID])
            .unwrap();
        assert_eq!(records.len(), 4);
        assert_eq!(records[0].0, 0xF190);
        assert_eq!(records[0].1, brand.vin.as_bytes());
        assert_eq!(records[1].0, 0x2001);
        assert_eq!(records[1].1, vec![0x0C, 0x30]); // tick 0: 780 rpm * 4
        assert_eq!(records[2].0, 0x2008);
        assert_eq!(records[2].1, vec![0x37, 0x14]); // 14100 mV
        assert_eq!(records[3].0, WRITABLE_CODING_DID);
        assert_eq!(records[3].1, vec![0x00, 0x00, 0x00, 0x00]);

        // Single-DID path still works through the same simulator code.
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        assert_eq!(
            client.read_dids(req, &[0x1234]).unwrap_err(),
            Error::Nrc { service: 0x22, code: 0x31 }
        );
        assert!(client.read_dids(req, &[]).is_err());
    }

    #[test]
    fn sim_fd_mode_multiframe_write_and_read() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        client.set_fd_mode(true);
        assert!(client.fd_mode());
        unlock(&mut client, req);

        // 40-byte coding value: FD multi-frame on the wire.
        let coding: Vec<u8> = (0..40u8).map(|i| 0xC0u8.wrapping_add(i)).collect();
        client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
        assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);

        // Same simulator still serves a classical-mode client afterwards.
        client.set_fd_mode(false);
        assert!(!client.fd_mode());
        assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);
    }

    #[test]
    fn sim_multiframe_write_and_read_did() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        unlock(&mut client, req);

        // 3-byte header + 24 bytes = 27-byte payload: FF + 3 CFs.
        let coding: Vec<u8> = (0..24u8).map(|i| 0xA0u8.wrapping_add(i)).collect();
        client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
        assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);
    }

    // ------------------------------------------------------------------
    // WP14-1: ISO-TP tester Flow Control, response filtering, drain,
    // and fail-closed SecurityAccess
    // ------------------------------------------------------------------

    struct QueueTransport {
        sent: Vec<Frame>,
        inbox: std::collections::VecDeque<Frame>,
    }

    impl QueueTransport {
        fn new(inbox: Vec<Frame>) -> Self {
            QueueTransport {
                sent: Vec::new(),
                inbox: inbox.into(),
            }
        }
    }

    impl Transport for QueueTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.push(frame.clone());
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.inbox.pop_front())
        }
    }

    struct DelayedCfTransport {
        response: Vec<u8>,
        sent: Vec<Frame>,
        inbox: std::collections::VecDeque<Frame>,
        pending_cfs: std::collections::VecDeque<Frame>,
        fc_frames: usize,
        release_on_fc: bool,
        fail_fc_send: bool,
    }

    impl DelayedCfTransport {
        fn new(response: Vec<u8>) -> Self {
            DelayedCfTransport {
                response,
                sent: Vec::new(),
                inbox: std::collections::VecDeque::new(),
                pending_cfs: std::collections::VecDeque::new(),
                fc_frames: 0,
                release_on_fc: true,
                fail_fc_send: false,
            }
        }
    }

    impl Transport for DelayedCfTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.push(frame.clone());
            if frame.id == 0x7E0 && frame.data == [0x03, 0x22, 0xF1, 0x90] {
                let frames = crate::isotp::encode_frames(&self.response)?;
                self.inbox
                    .push_back(Frame::standard(0x7E8, frames[0].clone()));
                // Unrelated traffic whose single-frame payload would be a
                // wrong answer if it were not filtered by CAN id.
                self.inbox.push_back(Frame::standard(
                    0x123,
                    vec![0x06, 0x62, 0xF1, 0x90, 0xEE, 0xEE, 0xEE],
                ));
                self.pending_cfs = frames[1..]
                    .iter()
                    .cloned()
                    .map(|data| Frame::standard(0x7E8, data))
                    .collect();
            } else if frame.id == 0x7E0 && frame.data == [0x30, 0x00, 0x00] {
                self.fc_frames += 1;
                if self.fail_fc_send {
                    return Err(Error::Io("injected FC send failure".into()));
                }
                if self.release_on_fc {
                    self.release_on_fc = false;
                    for cf in std::mem::take(&mut self.pending_cfs) {
                        self.inbox.push_back(cf);
                    }
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.inbox.pop_front())
        }
    }

    #[test]
    fn delayed_consecutive_frames_release_after_tester_flow_control_and_ignore_noise() {
        let payload: Vec<u8> = (0..20u8).map(|i| 0x40 + i).collect();
        let mut response = vec![0x62, 0xF1, 0x90];
        response.extend_from_slice(&payload);
        let mut transport = DelayedCfTransport::new(response);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let got = client.read_did(0x7E0, 0xF190).unwrap();
        assert_eq!(got, payload);
        drop(client);
        assert_eq!(transport.fc_frames, 1);
        assert_eq!(transport.sent.len(), 2);
        assert_eq!(transport.sent[0].id, 0x7E0);
        assert_eq!(transport.sent[0].data, vec![0x03, 0x22, 0xF1, 0x90]);
        assert_eq!(transport.sent[1].id, 0x7E0);
        assert_eq!(transport.sent[1].data, vec![0x30, 0x00, 0x00]);
    }

    #[test]
    fn tester_flow_control_send_failure_is_propagated() {
        let payload: Vec<u8> = (0..20u8).map(|i| 0xA0 + i).collect();
        let mut response = vec![0x62, 0xF1, 0x90];
        response.extend_from_slice(&payload);
        let mut transport = DelayedCfTransport::new(response);
        transport.fail_fc_send = true;
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let err = client.read_did(0x7E0, 0xF190).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        drop(client);
        assert_eq!(transport.fc_frames, 1);
    }

    #[test]
    fn single_frame_response_does_not_send_tester_flow_control() {
        let response = crate::isotp::encode_single_frame(&[0x62, 0xF1, 0x90, 0x01]).unwrap();
        let mut transport = QueueTransport::new(vec![Frame::standard(0x7E8, response)]);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert_eq!(client.read_did(0x7E0, 0xF190).unwrap(), vec![0x01]);
        drop(client);
        assert_eq!(transport.sent.len(), 1);
        assert_eq!(
            transport.sent[0].data,
            crate::isotp::encode_single_frame(&[0x22, 0xF1, 0x90]).unwrap()
        );
    }

    #[test]
    fn response_id_matching_rules_cover_11bit_29bit_and_fallbacks() {
        assert!(response_id_matches(0x7DF, 0x7E8));
        assert!(response_id_matches(0x7DF, 0x7EF));
        assert!(!response_id_matches(0x7DF, 0x7E7));
        assert!(!response_id_matches(0x7DF, 0x7F0));
        assert!(!response_id_matches(0x7DF, 0x123));

        assert!(response_id_matches(0x7E0, 0x7E8));
        assert!(!response_id_matches(0x7E0, 0x7E9));
        assert!(response_id_matches(0x720, 0x728));
        assert!(response_id_matches(0x7F7, 0x7FF));

        assert!(response_id_matches(0x18DA10F1, 0x18DAF110));
        assert!(!response_id_matches(0x18DA10F1, 0x18DAF111));
        assert!(!response_id_matches(0x18DA10F1, 0x7E8));
        assert!(response_id_matches(0x18DAF110, 0x18DA10F1));

        assert!(response_id_matches(0x18DB33F1, 0x18DAF100));
        assert!(response_id_matches(0x18DB33F1, 0x18DAF1FF));
        assert!(!response_id_matches(0x18DB33F1, 0x18DAF0FF));
        assert!(!response_id_matches(0x18DB33F1, 0x18DAF200));

        // Unknown/custom request ids keep the permissive fallback.
        assert!(response_id_matches(0x7F8, 0x7E8));
        assert!(response_id_matches(0x1234, 0x5678));
        assert!(response_id_matches(0x18DB1234, 0x7E8));
        assert!(response_id_matches(0x1FFF_FFFF, 0x18DAF110));
    }

    #[test]
    fn functional_7df_interleaved_responders_keep_separate_reassemblies() {
        let mut payload_a = vec![0x41, 0x0C];
        payload_a.extend(0xA1..=0xA8);
        let mut payload_b = vec![0x41, 0x0C];
        payload_b.extend(0xB1..=0xB8);
        assert_eq!(payload_a.len(), 10);
        assert_eq!(payload_b.len(), 10);
        let frames_a = crate::isotp::encode_frames(&payload_a).unwrap();
        let frames_b = crate::isotp::encode_frames(&payload_b).unwrap();
        assert_eq!(frames_a.len(), 2);
        assert_eq!(frames_b.len(), 2);

        // Out-of-range functional responders (0x7E7/0x7F0) are noise too.
        let inbox = vec![
            Frame::standard(0x7E7, vec![0x03, 0x41, 0x0C, 0x00]),
            Frame::standard(0x7E8, frames_a[0].clone()),
            Frame::standard(0x7E9, frames_b[0].clone()),
            Frame::standard(0x7F0, vec![0x03, 0x41, 0x0C, 0x00]),
            Frame::standard(0x7E9, frames_b[1].clone()),
            Frame::standard(0x7E8, frames_a[1].clone()),
        ];
        let mut transport = QueueTransport::new(inbox);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let (resp_id, data) = client
            .request_with_id(0x7DF, &[0x01, 0x0C])
            .unwrap();
        drop(client);
        assert_eq!(resp_id, 0x7E9);
        assert_eq!(data, payload_b);
        // Request + one tester FC per First Frame / responder id on the
        // functional request id.
        assert_eq!(transport.sent.len(), 3);
        assert_eq!(transport.sent[0].id, 0x7DF);
        assert_eq!(
            transport.sent[0].data,
            crate::isotp::encode_single_frame(&[0x01, 0x0C]).unwrap()
        );
        for fc in &transport.sent[1..] {
            assert_eq!(fc.id, 0x7DF);
            assert_eq!(fc.data, vec![0x30, 0x00, 0x00]);
        }
    }

    #[test]
    fn fiat_29bit_filtering_ignores_wrong_ids_and_noise_between_frames() {
        let payload: Vec<u8> = (0..17u8).map(|i| 0x60 + i).collect();
        let mut response = vec![0x62, 0xF1, 0x90];
        response.extend_from_slice(&payload);
        let frames = crate::isotp::encode_frames(&response).unwrap();
        assert!(frames.len() > 1);
        let mut inbox = vec![
            Frame::standard(0x7E8, vec![0x03, 0x62, 0xF1, 0x90]),
            Frame::extended(0x18DAF111, vec![0x10, 0x0A, 1, 2, 3, 4, 5, 6]),
            Frame::for_id(0x18DAF110, frames[0].clone()),
            Frame::extended(0x18DAF111, vec![0x22, 0xAA]),
        ];
        for frame in &frames[1..] {
            inbox.push(Frame::for_id(0x18DAF110, frame.clone()));
        }
        let mut transport = QueueTransport::new(inbox);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let (resp_id, data) = client
            .request_with_id(0x18DA10F1, &[0x22, 0xF1, 0x90])
            .unwrap();
        drop(client);
        assert_eq!(resp_id, 0x18DAF110);
        assert_eq!(data, response);
        assert_eq!(transport.sent.len(), 2);
        assert!(transport.sent.iter().all(|f| f.extended));
        assert_eq!(transport.sent[0].id, 0x18DA10F1);
        assert_eq!(
            transport.sent[0].data,
            crate::isotp::encode_single_frame(&[0x22, 0xF1, 0x90]).unwrap()
        );
        assert_eq!(transport.sent[1].id, 0x18DA10F1);
        assert_eq!(transport.sent[1].data, vec![0x30, 0x00, 0x00]);
    }

    #[test]
    fn multiframe_request_flow_control_ignores_noise_from_other_ids() {
        let payload = vec![0x2E, 0xF1, 0x90, 1, 2, 3, 4, 5, 6, 7];
        let encoded = crate::isotp::encode_frames(&payload).unwrap();
        assert_eq!(encoded.len(), 2);
        let inbox = vec![
            Frame::standard(0x123, vec![0x32, 0, 0]),
            Frame::standard(0x7E9, vec![0x32, 0, 0]),
            Frame::standard(0x7E8, vec![0x30, 0, 0]),
            Frame::standard(0x7E8, vec![0x03, 0x6E, 0xF1, 0x90]),
        ];
        let mut transport = QueueTransport::new(inbox);
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let data = client.request(0x7E0, &payload).unwrap();
        assert_eq!(data, vec![0x6E, 0xF1, 0x90]);
        drop(client);
        assert_eq!(transport.sent.len(), 2);
        assert_eq!(transport.sent[0].data, encoded[0]);
        assert_eq!(transport.sent[1].data, encoded[1]);
    }

    struct StaleDrainTransport {
        stale: Option<Frame>,
        inbox: std::collections::VecDeque<Frame>,
        sent: Vec<Frame>,
        drain_calls: usize,
        drained: Vec<Frame>,
    }

    impl Transport for StaleDrainTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.push(frame.clone());
            if frame.id == 0x7E0 && frame.data == [0x03, 0x22, 0xF1, 0x90] {
                self.inbox
                    .push_back(Frame::standard(0x7E8, vec![0x04, 0x62, 0xF1, 0x90, 0xAA]));
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            if let Some(frame) = self.stale.take() {
                return Ok(Some(frame));
            }
            Ok(self.inbox.pop_front())
        }

        fn drain_rx(&mut self) -> Vec<Frame> {
            self.drain_calls += 1;
            let frames: Vec<Frame> = self.stale.take().into_iter().collect();
            self.drained.extend(frames.iter().cloned());
            frames
        }
    }

    #[test]
    fn stale_rx_frame_is_drained_before_each_new_request() {
        let stale = Frame::standard(0x7E8, vec![0x04, 0x62, 0xF1, 0x90, 0xEE]);
        let mut transport = StaleDrainTransport {
            stale: Some(stale.clone()),
            inbox: std::collections::VecDeque::new(),
            sent: Vec::new(),
            drain_calls: 0,
            drained: Vec::new(),
        };
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert_eq!(client.read_did(0x7E0, 0xF190).unwrap(), vec![0xAA]);
        assert_eq!(client.read_did(0x7E0, 0xF190).unwrap(), vec![0xAA]);
        drop(client);
        assert_eq!(transport.drain_calls, 2);
        assert_eq!(transport.drained, vec![stale]);
        assert_eq!(transport.sent.len(), 2);
    }

    struct MultiFrameRequestTransport {
        sent: Vec<Frame>,
        inbox: std::collections::VecDeque<Frame>,
        drain_calls: usize,
    }

    impl Transport for MultiFrameRequestTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.push(frame.clone());
            match frame.data.first().copied().unwrap_or(0) >> 4 {
                1 => self
                    .inbox
                    .push_back(Frame::standard(0x7E8, vec![0x30, 0x00, 0x00])),
                2 => self
                    .inbox
                    .push_back(Frame::standard(0x7E8, vec![0x03, 0x6E, 0xF1, 0x90])),
                _ => {}
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.inbox.pop_front())
        }

        fn drain_rx(&mut self) -> Vec<Frame> {
            self.drain_calls += 1;
            self.inbox.drain(..).collect()
        }
    }

    #[test]
    fn multiframe_request_drains_once_before_first_frame_only() {
        let payload = vec![0x2E, 0xF1, 0x90, 1, 2, 3, 4, 5, 6, 7];
        let mut transport = MultiFrameRequestTransport {
            sent: Vec::new(),
            inbox: std::collections::VecDeque::new(),
            drain_calls: 0,
        };
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        assert_eq!(
            client.request(0x7E0, &payload).unwrap(),
            vec![0x6E, 0xF1, 0x90]
        );
        drop(client);
        assert_eq!(transport.drain_calls, 1);
        assert_eq!(transport.sent.len(), 2);
        assert_eq!(transport.sent[0].data[0] >> 4, 1);
        assert_eq!(transport.sent[1].data[0] >> 4, 2);
    }

    #[test]
    fn real_mode_security_access_auto_blocks_without_deriver_before_send() {
        for mode in [
            SafetyMode::RealWrite,
            SafetyMode::RealClearDtc,
            SafetyMode::RealReadOnly,
        ] {
            let mut scripted = ScriptedUds::new(vec![]);
            let err = {
                let mut client = UdsClient::new(&mut scripted, mode);
                client.security_access_auto(0x7E0, 0x01).unwrap_err()
            };
            match err {
                Error::Blocked(msg) => {
                    assert!(msg.contains("explicit verified seed-key deriver"), "{mode:?}: {msg}")
                }
                other => panic!("{mode:?}: expected Blocked, got {other:?}"),
            }
            assert!(scripted.frames.is_empty(), "{mode:?}: no frame may be sent");
        }
    }

    #[test]
    fn simulation_auto_falls_back_but_real_write_uses_configured_deriver() {
        let seed = [0x12, 0x34, 0x56, 0x78];
        let responses = || {
            vec![
                vec![0x67, 0x01, seed[0], seed[1], seed[2], seed[3]],
                vec![0x67, 0x02],
            ]
        };

        let mut scripted = ScriptedUds::new(responses());
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.security_access_auto(0x7E0, 0x01).unwrap();
        }
        assert_eq!(scripted.frames.len(), 2);
        assert_eq!(scripted.frames[0].data, vec![0x02, 0x27, 0x01]);
        let key_frame = crate::isotp::decode_single_frame(&scripted.frames[1].data).unwrap();
        assert_eq!(&key_frame[..2], &[0x27, 0x02]);
        assert_eq!(&key_frame[2..], sim_key_for_seed(&seed).as_slice());

        // RealWrite runs the battery/RPM preflight before 0x27.
        let preflight = || vec![
            vec![0x41, 0x42, 0x31, 0x38], // 12.6 V
            vec![0x41, 0x0C, 0x00, 0x00], // 0 RPM
        ];
        let mut real_responses = preflight();
        real_responses.extend(responses());
        let mut scripted = ScriptedUds::new(real_responses);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealWrite);
            client.set_key_deriver(Box::new(sim_key_for_seed));
            client.security_access_auto(0x7E0, 0x01).unwrap();
        }
        assert_eq!(scripted.frames.len(), 4);
        assert_eq!(scripted.frames[2].data, vec![0x02, 0x27, 0x01]);
        let key_frame = crate::isotp::decode_single_frame(&scripted.frames[3].data).unwrap();
        assert_eq!(&key_frame[..2], &[0x27, 0x02]);
        assert_eq!(&key_frame[2..], sim_key_for_seed(&seed).as_slice());
    }

    #[test]
    fn security_access_empty_key_blocks_before_key_frame() {
        let seed_response = || vec![0x67, 0x01, 0x11, 0x22, 0x33, 0x44];

        // RealWrite auto path with a deriver returning no key (after the
        // RealWrite PID 0x42/0x0C preflight).
        let mut scripted = ScriptedUds::new(vec![
            vec![0x41, 0x42, 0x31, 0x38],
            vec![0x41, 0x0C, 0x00, 0x00],
            seed_response(),
        ]);
        let err = {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealWrite);
            client.set_key_deriver(Box::new(|_| Vec::new()));
            client.security_access_auto(0x7E0, 0x01).unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(ref msg) if msg.contains("returned no key")), "{err:?}");
        assert_eq!(scripted.frames.len(), 3);
        assert_eq!(scripted.frames[2].data, vec![0x02, 0x27, 0x01]);
        assert!(
            !scripted
                .frames
                .iter()
                .any(|f| f.data.get(1) == Some(&0x27) && f.data.get(2) == Some(&0x02)),
            "no key frame may be sent: {:?}",
            scripted.frames
        );

        // Explicit closure path too (same guard in security_exchange).
        let mut scripted = ScriptedUds::new(vec![seed_response()]);
        let err = {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client
                .security_access(0x7E0, 0x01, |_| Vec::new())
                .unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(ref msg) if msg.contains("returned no key")), "{err:?}");
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(scripted.frames[0].data, vec![0x02, 0x27, 0x01]);
    }

    #[test]
    fn real_clear_and_readonly_block_direct_security_access_before_send() {
        for mode in [SafetyMode::RealClearDtc, SafetyMode::RealReadOnly] {
            let mut scripted = ScriptedUds::new(vec![]);
            let err = {
                let mut client = UdsClient::new(&mut scripted, mode);
                client
                    .security_access(0x7E0, 0x01, sim_key_for_seed)
                    .unwrap_err()
            };
            assert!(matches!(err, Error::Blocked(_)), "{mode:?}: {err:?}");
            assert!(scripted.frames.is_empty(), "{mode:?}");
        }
    }

    #[test]
    fn real_write_restore_state_without_deriver_fails_closed() {
        let mut scripted = ScriptedUds::new(vec![
            vec![0x41, 0x42, 0x31, 0x38],
            vec![0x41, 0x0C, 0x00, 0x00],
            vec![0x67, 0x01, 0x12, 0x34, 0x56, 0x78],
            vec![0x67, 0x02],
            vec![0x7F, 0x22, 0x33],
        ]);
        let err = {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealWrite);
            client
                .security_access(0x7E0, 0x01, sim_key_for_seed)
                .unwrap();
            client.read_did(0x7E0, 0xF190).unwrap_err()
        };
        assert!(
            matches!(err, Error::Blocked(ref msg) if msg.contains("explicit verified seed-key deriver")),
            "{err:?}"
        );
        // Two preflight reads, seed, key and the read that hit NRC 0x33;
        // restore refused before re-seeding.
        assert_eq!(scripted.frames.len(), 5);
    }

    #[test]
    fn disallowed_service_message_describes_realwrite_scope() {
        let mut scripted = ScriptedUds::new(vec![]);
        let err = {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealWrite);
            client.request(0x7E0, &[0x34, 0x00]).unwrap_err()
        };
        match err {
            Error::Blocked(msg) => {
                assert!(msg.contains("RealWrite only permits reads/clear"), "{msg}");
                assert!(msg.contains("explicit SecurityAccess 0x27"), "{msg}");
                assert!(msg.contains("backup-guarded 0x2E"), "{msg}");
                assert!(msg.contains("snapshot/rollback"), "{msg}");
            }
            other => panic!("expected Blocked, got {other:?}"),
        }
        assert!(scripted.frames.is_empty());
    }

    #[test]
    fn malformed_dtc_layouts_return_protocol_error() {
        let req = 0x7E0;
        // Every truncated 0x19 0x01 response (must be at least 6 bytes) is a
        // protocol error; the harmless trailing-extra-byte reference vector
        // from python-udsoncan stays accepted.
        for response in [
            vec![0x59],
            vec![0x59, 0x01],
            vec![0x59, 0x01, 0xFB],
            vec![0x59, 0x01, 0xFB, 0x01],
            vec![0x59, 0x01, 0xFB, 0x01, 0x12],
        ] {
            let mut scripted = ScriptedUds::new(vec![response.clone()]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.dtc_count(req, 0x5A).unwrap_err();
            assert!(
                matches!(err, Error::Protocol(_)),
                "0x19 01 response {response:02X?} should be malformed, got {err:?}"
            );
        }
        let mut scripted = ScriptedUds::new(vec![vec![
            0x59, 0x01, 0xFB, 0x01, 0x12, 0x34, 0x00, 0x11, 0x22,
        ]]);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        let count = client.dtc_count(req, 0x5A).unwrap();
        assert_eq!(
            count,
            DtcCount {
                availability_mask: 0xFB,
                format: 0x01,
                count: 0x1234,
            }
        );

        // 0x19 0x02 body after the 3-byte header must be a multiple of 4.
        let valid_record = [0x12, 0x34, 0x56, 0x20];
        for extra in 1..=3 {
            let mut response = vec![0x59, 0x02, 0xFB];
            response.extend_from_slice(&valid_record[..extra]);
            let mut scripted = ScriptedUds::new(vec![response.clone()]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.read_dtc_records(req).unwrap_err();
            assert!(
                matches!(err, Error::Protocol(_)),
                "0x19 02 response with {extra} payload bytes should fail, got {err:?}"
            );
        }
        for response in [
            vec![0x59],
            vec![0x59, 0x02],
            vec![0x59, 0x02, 0xFB],
        ] {
            let mut scripted = ScriptedUds::new(vec![response.clone()]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let result = client.read_dtc_records(req);
            if response.len() < 3 {
                assert!(
                    matches!(result, Err(Error::Protocol(_))),
                    "0x19 02 header {response:02X?} should fail, got {result:?}"
                );
            } else {
                assert_eq!(result.unwrap(), Vec::new());
            }
        }
        let mut scripted = ScriptedUds::new(vec![vec![
            0x59, 0x02, 0xFB, 0x12, 0x34, 0x56, 0x20, 0x12, 0x34, 0x57, 0x60,
        ]]);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        let records = client.read_dtc_records(req).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].code, "P1234");
        assert_eq!(records[0].failure_type, 0x56);
        assert_eq!(records[0].status, 0x20);
        assert_eq!(records[1].failure_type, 0x57);
        assert_eq!(records[1].status, 0x60);

        // 0x19 0x0A uses the same 4-byte record payload rule.
        for extra in 1..=3 {
            let mut response = vec![0x59, 0x0A, 0xFB];
            response.extend_from_slice(&valid_record[..extra]);
            let mut scripted = ScriptedUds::new(vec![response]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.read_supported_dtcs(req).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }
        for response in [vec![0x59], vec![0x59, 0x0A]] {
            let mut scripted = ScriptedUds::new(vec![response]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            assert!(matches!(
                client.read_supported_dtcs(req),
                Err(Error::Protocol(_))
            ));
        }
        let mut scripted = ScriptedUds::new(vec![vec![0x59, 0x0A, 0xFB]]);
        let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
        assert!(client.read_supported_dtcs(req).unwrap().is_empty());

        // 0x19 0x04 / 0x06 need SID+sub+DTC(3)+status+recordNumber (7 bytes),
        // must echo the requested DTC and, unless record 0xFF was requested,
        // must echo the requested record number.
        let dtc_bytes = dtc::encode_uds("P1234", 0x2F).unwrap();
        let mut header = vec![0x59, 0x04];
        header.extend_from_slice(&dtc_bytes);
        for response in [
            header[..4].to_vec(),
            header[..5].to_vec(),
            vec![0x59, 0x04, 0x12, 0x34, 0x2F, 0x24],
        ] {
            for sub in [0x04u8, 0x06u8] {
                let mut response = response.clone();
                response[1] = sub;
                let mut scripted = ScriptedUds::new(vec![response]);
                let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
                let err = if sub == 0x04 {
                    client.read_dtc_snapshot(req, "P1234", 0x01).unwrap_err()
                } else {
                    client.read_dtc_extended_data(req, "P1234", 0x01).unwrap_err()
                };
                assert!(matches!(err, Error::Protocol(_)), "sub 0x{sub:02X}: {err:?}");
            }
        }
        for sub in [0x04u8, 0x06u8] {
            // Wrong DTC echo.
            let mut response = header.clone();
            response[1] = sub;
            response[4] ^= 0x01;
            response.extend_from_slice(&[0x24, 0x01, 0xAA]);
            let mut scripted = ScriptedUds::new(vec![response]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = if sub == 0x04 {
                client.read_dtc_snapshot(req, "P1234", 0x01).unwrap_err()
            } else {
                client.read_dtc_extended_data(req, "P1234", 0x01).unwrap_err()
            };
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");

            // Wrong echoed record number for a specific-record request.
            let mut response = header.clone();
            response[1] = sub;
            response.extend_from_slice(&[0x24, 0x02, 0xAA]);
            let mut scripted = ScriptedUds::new(vec![response.clone()]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = if sub == 0x04 {
                client.read_dtc_snapshot(req, "P1234", 0x01).unwrap_err()
            } else {
                client.read_dtc_extended_data(req, "P1234", 0x01).unwrap_err()
            };
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");

            // Record 0xFF (all records) accepts the ECU's concrete record number.
            let mut scripted = ScriptedUds::new(vec![response]);
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let snapshot = if sub == 0x04 {
                client.read_dtc_snapshot(req, "P1234", 0xFF).unwrap()
            } else {
                let ext = client.read_dtc_extended_data(req, "P1234", 0xFF).unwrap();
                DtcSnapshotRecord {
                    code: ext.code,
                    failure_type: ext.failure_type,
                    status: ext.status,
                    record: ext.record,
                    data: ext.data,
                }
            };
            assert_eq!(snapshot.record, 0x02);
            assert_eq!(snapshot.data, vec![0xAA]);
        }
    }

    #[test]
    fn security_access_reference_truncated_and_unlocked_vectors() {
        let req = 0x7E0;
        let derive = |seed: &[u8]| -> Vec<u8> {
            assert_eq!(seed, &[0x99, 0x88, 0x77, 0x66]);
            vec![0x11, 0x22, 0x33, 0x44]
        };

        // Seed + key success (python-udsoncan TestRequestSeed/TestSendKey).
        let mut scripted = ScriptedUds::new(vec![
            vec![0x67, 0x05, 0x99, 0x88, 0x77, 0x66],
            vec![0x67, 0x06],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.security_access(req, 0x05, derive).unwrap();
        }
        assert_eq!(
            crate::isotp::decode_single_frame(&scripted.frames[0].data).unwrap(),
            vec![0x27, 0x05]
        );
        assert_eq!(
            crate::isotp::decode_single_frame(&scripted.frames[1].data).unwrap(),
            vec![0x27, 0x06, 0x11, 0x22, 0x33, 0x44]
        );

        // Suppress-positive-response bit (0x80) is preserved in both the
        // seed and key subfunction bytes when the caller passes the flagged
        // level; this client still reads a positive response when one is sent.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x67, 0x85, 0x99, 0x88, 0x77, 0x66],
            vec![0x67, 0x86],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.security_access(req, 0x85, derive).unwrap();
        }
        assert_eq!(
            crate::isotp::decode_single_frame(&scripted.frames[0].data).unwrap(),
            vec![0x27, 0x85]
        );
        assert_eq!(
            crate::isotp::decode_single_frame(&scripted.frames[1].data).unwrap(),
            vec![0x27, 0x86, 0x11, 0x22, 0x33, 0x44]
        );

        // Truncated seed response `67 05` must fail as a protocol error
        // before deriving/sending any key (python-udsoncan
        // test_request_seed_incomplete_response_exception).
        let mut scripted = ScriptedUds::new(vec![vec![0x67, 0x05]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client
                .security_access(req, 0x05, |_| vec![0x01, 0x02])
                .unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }
        assert_eq!(scripted.frames.len(), 1);

        // Truncated key response `67` -> protocol error.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x67, 0x05, 0x99, 0x88, 0x77, 0x66],
            vec![0x67],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // Wrong seed subfunction / wrong service / NRC vectors.
        let mut scripted = ScriptedUds::new(vec![vec![0x67, 0x06, 0x99, 0x88, 0x77, 0x66]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }
        let mut scripted = ScriptedUds::new(vec![vec![0x7E, 0x00]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }
        let mut scripted = ScriptedUds::new(vec![vec![0x7F, 0x27, 0x22]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert_eq!(err, Error::Nrc { service: 0x27, code: 0x22 });
        }
        let mut scripted = ScriptedUds::new(vec![
            vec![0x67, 0x05, 0x99, 0x88, 0x77, 0x66],
            vec![0x7F, 0x27, 0x35],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert_eq!(err, Error::Nrc { service: 0x27, code: 0x35 });
        }
        let mut scripted = ScriptedUds::new(vec![
            vec![0x67, 0x05, 0x99, 0x88, 0x77, 0x66],
            vec![0x67, 0x08, 0x99, 0x88, 0x77, 0x66],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.security_access(req, 0x05, derive).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // All-zero seed means the ECU is already unlocked: accept without
        // deriving or sending a key frame (python-udsoncan
        // test_unlock_already_unlocked).
        let mut scripted = ScriptedUds::new(vec![vec![0x67, 0x05, 0x00, 0x00, 0x00, 0x00]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client
                .security_access(req, 0x05, |_| panic!("derive_key must not run for zero seed"))
                .unwrap();
        }
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(
            crate::isotp::decode_single_frame(&scripted.frames[0].data).unwrap(),
            vec![0x27, 0x05]
        );
    }

    #[test]
    fn multi_did_incomplete_and_unknown_vectors() {
        let req = 0x7E0;
        // Request with <=3 DIDs fits one single frame for ScriptedUds.
        let mut scripted = ScriptedUds::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x03, 0x11,
        ]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let records = client.read_dids(req, &[1, 2, 3]).unwrap();
            assert_eq!(
                records,
                vec![
                    (1, vec![0x12, 0x34]),
                    (2, vec![0x56, 0x78]),
                    (3, vec![0x11]),
                ]
            );
        }

        // Incomplete last record (python-udsoncan
        // test_rdbi_incomplete_response_exception).
        let mut scripted = ScriptedUds::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x03,
        ]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.read_dids(req, &[1, 2, 3]).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // Unknown/unrequested DID in the response (python-udsoncan
        // test_rdbi_unknown_did_exception).
        let mut scripted = ScriptedUds::new(vec![vec![
            0x62, 0x00, 0x09, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x03, 0x11,
        ]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.read_dids(req, &[1, 2, 3]).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // Note: an unrequested DID that appears between requested records
        // cannot be distinguished from opaque value bytes without per-DID
        // length metadata, so only an unrequested DID at a record boundary
        // (the first record above) is detected by this architecture.

        // Fewer records than requested stay absent.
        let mut scripted = ScriptedUds::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78,
        ]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let records = client.read_dids(req, &[1, 2, 3]).unwrap();
            assert_eq!(records, vec![(1, vec![0x12, 0x34]), (2, vec![0x56, 0x78])]);
        }

        // Single-DID response header without value data is incomplete.
        let mut scripted = ScriptedUds::new(vec![vec![0x62, 0x00, 0x01]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.read_did(req, 0x0001).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }
        let mut scripted = ScriptedUds::new(vec![vec![0x62, 0x00, 0x01, 0x12, 0x34]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            assert_eq!(client.read_did(req, 0x0001).unwrap(), vec![0x12, 0x34]);
        }
    }

    #[test]
    fn clear_dtcs_group_sends_exact_group_bytes_and_verifies_54() {
        let req = 0x7E0;
        for group in [[0xFF, 0xFF, 0xFF], [0x40, 0x00, 0x00], [0x00, 0x00, 0x00]] {
            let mut scripted = ScriptedUds::new(vec![vec![0x54]]);
            {
                let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
                client.clear_dtcs_group(req, group).unwrap();
            }
            assert_eq!(scripted.frames.len(), 1);
            assert_eq!(scripted.frames[0].id, req);
            assert_eq!(
                scripted.frames[0].data,
                vec![0x04, 0x14, group[0], group[1], group[2]]
            );
        }

        // Default clear_dtcs delegates with the all-groups mask.
        let mut scripted = ScriptedUds::new(vec![vec![0x54]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.clear_dtcs(req).unwrap();
        }
        assert_eq!(scripted.frames[0].data, vec![0x04, 0x14, 0xFF, 0xFF, 0xFF]);

        // NRC surfaces; a non-0x54 positive response is a protocol error.
        let mut scripted = ScriptedUds::new(vec![vec![0x7F, 0x14, 0x22]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            assert_eq!(
                client.clear_dtcs_group(req, [0x40, 0x00, 0x00]),
                Err(Error::Nrc {
                    service: 0x14,
                    code: 0x22
                })
            );
        }
        let mut scripted = ScriptedUds::new(vec![vec![0x55]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.clear_dtcs_group(req, [0xFF, 0xFF, 0xFF]).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // RealReadOnly blocks before any frame is sent.
        let mut scripted = ScriptedUds::new(vec![vec![0x54]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.clear_dtcs_group(req, [0xFF, 0xFF, 0xFF]),
                Err(Error::Blocked(_))
            ));
        }
        assert!(scripted.frames.is_empty());
    }

    #[test]
    fn nrc_0x78_pending_loop_covers_clear_write_io_and_routine() {
        let req = 0x7E0;
        // 0x14 clear: pending replies are awaited, no keepalive needed.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x14, 0x78],
            vec![0x7F, 0x14, 0x78],
            vec![0x54],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.clear_dtcs_group(req, [0x40, 0x00, 0x00]).unwrap();
        }
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(scripted.frames[0].data, vec![0x04, 0x14, 0x40, 0x00, 0x00]);

        // 0x2E write: pending then positive echo.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x2E, 0x78],
            vec![0x6E, 0x12, 0x34],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            client.write_did(req, 0x1234, &[0xAA]).unwrap();
        }
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(
            scripted.frames[0].data,
            vec![0x04, 0x2E, 0x12, 0x34, 0xAA]
        );

        // 0x2F IO control: pending then positive echo.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x2F, 0x78],
            vec![0x6F, 0xF0, 0x04, 0x03, 0x01],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let result = client
                .input_output_control(req, crate::sim::IO_HORN, 0x03, &[1])
                .unwrap();
            assert_eq!(result, vec![0x03, 0x01]);
        }
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(
            scripted.frames[0].data,
            vec![0x05, 0x2F, 0xF0, 0x04, 0x03, 0x01]
        );

        // 0x31 routine: each pending reply triggers a suppressed
        // TesterPresent keepalive (0x3E 0x80); a late positive TesterPresent
        // reply (suppress bit ignored by an ECU) is ignored.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x7F, 0x31, 0x78],
            vec![0x7E, 0x80],
            vec![0x7F, 0x31, 0x78],
            vec![0x71, 0x01, 0xFF, 0x01, 0x01],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let status = client.start_routine(req, 0xFF01).unwrap();
            assert_eq!(status, vec![0x01]);
        }
        assert_eq!(scripted.frames.len(), 3);
        assert_eq!(
            scripted.frames[0].data,
            vec![0x04, 0x31, 0x01, 0xFF, 0x01]
        );
        assert_eq!(scripted.frames[1].data, vec![0x02, 0x3E, 0x80]);
        assert_eq!(scripted.frames[2].data, vec![0x02, 0x3E, 0x80]);
    }

    #[test]
    fn nrc_0x78_pending_exhaustion_is_bounded_with_keepalive_cap() {
        let req = 0x7E0;
        let pending = vec![0x7F, 0x31, 0x78];
        let responses = std::iter::repeat_n(pending, super::MAX_RESPONSE_PENDING + 2)
            .collect::<Vec<_>>();
        let mut scripted = ScriptedUds::new(responses);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.start_routine(req, 0xFF01).unwrap_err();
            assert!(
                matches!(err, Error::Protocol(ref m) if m.contains("too many NRC 0x78")),
                "{err:?}"
            );
        }
        // Initial 0x31 request + one keepalive per accepted pending reply
        // (capped at MAX_RESPONSE_PENDING), never unbounded.
        assert_eq!(scripted.frames.len(), 1 + super::MAX_RESPONSE_PENDING);
        assert!(scripted.frames[1..]
            .iter()
            .all(|f| f.data == vec![0x02, 0x3E, 0x80]));

        // Same bound for 0x14 pending stream.
        let pending14 = vec![0x7F, 0x14, 0x78];
        let responses = std::iter::repeat_n(pending14, super::MAX_RESPONSE_PENDING + 2)
            .collect::<Vec<_>>();
        let mut scripted = ScriptedUds::new(responses);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client.clear_dtcs(req).unwrap_err();
            assert!(
                matches!(err, Error::Protocol(ref m) if m.contains("too many NRC 0x78")),
                "{err:?}"
            );
        }
        assert_eq!(scripted.frames.len(), 1);
    }

    #[test]
    fn suppressed_tester_present_is_3e80_and_readonly_safe() {
        let mut scripted = ScriptedUds::new(Vec::new());
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealReadOnly);
            client.tester_present_suppressed(0x7E0).unwrap();
        }
        assert_eq!(scripted.frames.len(), 1);
        assert_eq!(scripted.frames[0].id, 0x7E0);
        assert_eq!(scripted.frames[0].data, vec![0x02, 0x3E, 0x80]);
    }

    #[test]
    fn poll_routine_results_keepalive_is_bounded_and_gated() {
        let req = 0x7E0;
        let rid = 0x1234;
        let mut scripted = ScriptedUds::new(vec![
            vec![0x71, 0x03, 0x12, 0x34, 0x01],
            vec![0x71, 0x03, 0x12, 0x34, 0x02],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let result = client
                .poll_routine_results(req, rid, 8, |r| r.first() == Some(&0x02))
                .unwrap();
            assert_eq!(result, vec![0x02]);
        }
        assert_eq!(scripted.frames.len(), 4);
        assert_eq!(scripted.frames[0].data, vec![0x02, 0x3E, 0x80]);
        assert_eq!(scripted.frames[1].data, vec![0x04, 0x31, 0x03, 0x12, 0x34]);
        assert_eq!(scripted.frames[2].data, vec![0x02, 0x3E, 0x80]);
        assert_eq!(scripted.frames[3].data, vec![0x04, 0x31, 0x03, 0x12, 0x34]);

        // Bounded poll: never completes -> protocol error after max_polls.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x71, 0x03, 0x12, 0x34, 0x01],
            vec![0x71, 0x03, 0x12, 0x34, 0x01],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let err = client
                .poll_routine_results(req, rid, 2, |_| false)
                .unwrap_err();
            assert!(
                matches!(err, Error::Protocol(ref m) if m.contains("did not complete after 2 poll")),
                "{err:?}"
            );
        }
        assert_eq!(scripted.frames.len(), 4);

        // max_polls == 0 is rejected before sending anything.
        let mut scripted = ScriptedUds::new(Vec::new());
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            assert!(client.poll_routine_results(req, rid, 0, |_| true).is_err());
        }
        assert!(scripted.frames.is_empty());

        // RealReadOnly blocks 0x31 before even a keepalive frame is sent.
        let mut scripted = ScriptedUds::new(vec![vec![0x71, 0x03, 0x12, 0x34, 0x02]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealReadOnly);
            let err = client
                .poll_routine_results(req, rid, 4, |_| true)
                .unwrap_err();
            assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        }
        assert!(scripted.frames.is_empty());
    }

    #[test]
    fn io_control_guard_returns_control_on_drop_and_early_error() {
        let req = 0x7E0;
        let did = crate::sim::IO_HORN;

        // Normal scope exit sends 0x2F <hi> <lo> 0x00 after the 0x03 adjust.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x6F, 0xF0, 0x04, 0x03, 0x01],
            vec![0x6F, 0xF0, 0x04, 0x00],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let guard = client
                .input_output_control_short_term(req, did, &[1])
                .unwrap();
            assert!(guard.is_active());
            assert_eq!(guard.request_id(), req);
            assert_eq!(guard.did(), did);
        }
        assert_eq!(scripted.frames.len(), 2);
        assert_eq!(
            scripted.frames[0].data,
            vec![0x05, 0x2F, 0xF0, 0x04, 0x03, 0x01]
        );
        assert_eq!(
            scripted.frames[1].data,
            vec![0x04, 0x2F, 0xF0, 0x04, 0x00]
        );

        // Early error / early return path still sends the return-control.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x6F, 0xF0, 0x04, 0x03, 0x01],
            vec![0x6F, 0xF0, 0x04, 0x00],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let outcome: Result<()> = (|| {
                let _guard = client.input_output_control_short_term(req, did, &[1])?;
                Err(Error::Protocol("simulated mid-actuation failure".into()))
            })();
            assert!(matches!(outcome, Err(Error::Protocol(_))));
        }
        assert_eq!(scripted.frames.len(), 2);
        assert_eq!(
            scripted.frames[0].data,
            vec![0x05, 0x2F, 0xF0, 0x04, 0x03, 0x01]
        );
        assert_eq!(
            scripted.frames[1].data,
            vec![0x04, 0x2F, 0xF0, 0x04, 0x00]
        );

        // Explicit release returns the error and disarms Drop.
        let mut scripted = ScriptedUds::new(vec![
            vec![0x6F, 0xF0, 0x04, 0x03, 0x01],
            vec![0x6F, 0xF0, 0x04, 0x00],
        ]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let mut guard = client
                .input_output_control_short_term(req, did, &[1])
                .unwrap();
            guard.release().unwrap();
            assert!(!guard.is_active());
            assert!(guard.release().is_ok());
        }
        assert_eq!(scripted.frames.len(), 2);

        // Drop is best-effort: a timeout/error on return-control never panics.
        let mut scripted = ScriptedUds::new(vec![vec![0x6F, 0xF0, 0x04, 0x03, 0x01]]);
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::Simulation);
            let _guard = client
                .input_output_control_short_term(req, did, &[1])
                .unwrap();
        }
        assert_eq!(scripted.frames.len(), 2);
        assert_eq!(
            scripted.frames[1].data,
            vec![0x04, 0x2F, 0xF0, 0x04, 0x00]
        );

        // RealReadOnly: the initial 0x03 adjust is blocked, and even an
        // armed guard cannot send return-control (no widening of safety gate).
        let mut scripted = ScriptedUds::new(Vec::new());
        {
            let mut client = UdsClient::new(&mut scripted, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.input_output_control_short_term(req, did, &[1]),
                Err(Error::Blocked(_))
            ));
            {
                let guard = IoControlGuard::new(&mut client, req, did);
                assert!(guard.is_active());
            }
        }
        assert!(scripted.frames.is_empty());
    }
}

#[cfg(test)]
mod authentication_tests {
    use super::*;
    use crate::isotp::{self, Reassembler};
    use std::collections::VecDeque;

    struct AuthMockTransport {
        queue: VecDeque<Frame>,
        sent_payloads: Vec<Vec<u8>>,
        frames_sent: usize,
        reassembler: Option<Reassembler>,
        pending_78_once: bool,
        proof_return_value: u8,
    }

    impl AuthMockTransport {
        fn new() -> Self {
            AuthMockTransport {
                queue: VecDeque::new(),
                sent_payloads: Vec::new(),
                frames_sent: 0,
                reassembler: None,
                pending_78_once: false,
                proof_return_value: 0,
            }
        }

        fn enqueue(&mut self, payload: &[u8]) -> Result<()> {
            for data in isotp::encode_frames(payload)? {
                self.queue.push_back(Frame::for_id(0x7E8, data));
            }
            Ok(())
        }

        fn handle_payload(&mut self, payload: &[u8]) -> Result<()> {
            self.sent_payloads.push(payload.to_vec());
            match payload {
                [0x01, 0x42] => self.enqueue(&[0x41, 0x42, 0x31, 0x38])?,
                [0x01, 0x0C] => self.enqueue(&[0x41, 0x0C, 0x00, 0x00])?,
                [0x29, 0x00] => self.enqueue(&[0x69, 0x00, 0x00])?,
                [0x29, sub @ (0x01 | 0x02), ..] => {
                    let _ = VerifyCertificateRequest::decode(payload)?;
                    if self.pending_78_once {
                        self.pending_78_once = false;
                        self.enqueue(&[0x7F, 0x29, 0x78])?;
                    }
                    let response = VerifyCertificateResponse {
                        subfunction: *sub,
                        return_value: 0x00,
                        ecu_challenge: vec![0xAA, 0xBB, 0xCC, 0xDD],
                        ephemeral_pub_key: vec![0x11, 0x22, 0x33, 0x44],
                    };
                    self.enqueue(&response.encode()?)?;
                }
                [0x29, 0x03, ..] => {
                    let _ = ProofOfOwnershipRequest::decode(payload)?;
                    self.enqueue(&[0x69, 0x03, self.proof_return_value])?;
                }
                [0x29, 0x04, ..] => {
                    let _ = TransmitCertificateRequest::decode(payload)?;
                    self.enqueue(&[0x69, 0x04, 0x00])?;
                }
                [0x29, 0x08] => self.enqueue(&[0x69, 0x08, 0x01])?,
                _ => {
                    self.enqueue(&[0x7F, payload[0], 0x11])?;
                }
            }
            Ok(())
        }
    }

    impl Transport for AuthMockTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.frames_sent += 1;
            if frame.id != 0x7E0 {
                return Ok(());
            }
            let Some(&pci) = frame.data.first() else {
                return Ok(());
            };
            match pci >> 4 {
                0 => {
                    let payload = isotp::decode_single_frame(&frame.data)?;
                    self.handle_payload(&payload)?;
                }
                1 => {
                    let mut reassembler = Reassembler::new();
                    match reassembler.push(&frame.data)? {
                        Some(payload) => self.handle_payload(&payload)?,
                        None => {
                            self.reassembler = Some(reassembler);
                            self.queue.push_back(Frame::for_id(
                                0x7E8,
                                isotp::encode_flow_control(0, 0, 0),
                            ));
                        }
                    }
                }
                2 => {
                    let Some(mut reassembler) = self.reassembler.take() else {
                        return Err(Error::Protocol(
                            "unexpected consecutive frame in auth mock".into(),
                        ));
                    };
                    match reassembler.push(&frame.data)? {
                        Some(payload) => self.handle_payload(&payload)?,
                        None => self.reassembler = Some(reassembler),
                    }
                }
                _ => {}
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn authentication_0x29_encode_decode_roundtrip() {
        assert_eq!(encode_authentication_deauthenticate(), vec![0x29, 0x00]);
        let deauth = AuthenticationReturnValueResponse {
            subfunction: AUTHENTICATION_DEAUTHENTICATE,
            return_value: 0x00,
        };
        assert_eq!(deauth.encode(), vec![0x69, 0x00, 0x00]);
        assert_eq!(
            AuthenticationReturnValueResponse::decode(&[0x69, 0x00, 0x00], 0x00).unwrap(),
            deauth
        );
        assert!(AuthenticationReturnValueResponse::decode(&[0x69, 0x01, 0x00], 0x00).is_err());
        assert!(AuthenticationReturnValueResponse::decode(&[0x69, 0x00], 0x00).is_err());

        // verifyCertificateUnidirectional exact wire layout.
        let uni =
            VerifyCertificateRequest::unidirectional(0x01, &[0xAA, 0xBB, 0xCC], &[0x10, 0x20]);
        let wire = uni.encode().unwrap();
        assert_eq!(
            wire,
            vec![0x29, 0x01, 0x01, 0x00, 0x03, 0xAA, 0xBB, 0xCC, 0x00, 0x02, 0x10, 0x20]
        );
        assert_eq!(VerifyCertificateRequest::decode(&wire).unwrap(), uni);

        let bi = VerifyCertificateRequest::bidirectional(0x00, &[0x01, 0x02], &[0x03]);
        let wire = bi.encode().unwrap();
        assert_eq!(wire[..3], [0x29, 0x02, 0x00]);
        assert_eq!(VerifyCertificateRequest::decode(&wire).unwrap(), bi);

        let bad_sub = VerifyCertificateRequest {
            subfunction: 0x03,
            comm_config: 0x00,
            client_cert: vec![],
            client_challenge: vec![],
        };
        assert!(bad_sub.encode().is_err());
        assert!(VerifyCertificateRequest::decode(&wire[..wire.len() - 1]).is_err());
        let mut trailing = wire.clone();
        trailing.push(0x00);
        assert!(VerifyCertificateRequest::decode(&trailing).is_err());

        // Positive response fields return_value, ecu_challenge, ephemeral key.
        let response = VerifyCertificateResponse {
            subfunction: 0x01,
            return_value: 0x00,
            ecu_challenge: vec![0xAA, 0xBB, 0xCC, 0xDD],
            ephemeral_pub_key: vec![0x11, 0x22, 0x33, 0x44],
        };
        let wire = response.encode().unwrap();
        assert_eq!(
            wire,
            vec![
                0x69, 0x01, 0x00, 0x00, 0x04, 0xAA, 0xBB, 0xCC, 0xDD, 0x00, 0x04, 0x11, 0x22, 0x33,
                0x44
            ]
        );
        assert_eq!(VerifyCertificateResponse::decode(&wire).unwrap(), response);
        // Ephemeral pubkey is optional when omitted by the ECU.
        let no_ephemeral = &wire[..9];
        let decoded = VerifyCertificateResponse::decode(no_ephemeral).unwrap();
        assert_eq!(decoded.ecu_challenge, vec![0xAA, 0xBB, 0xCC, 0xDD]);
        assert!(decoded.ephemeral_pub_key.is_empty());
        assert!(VerifyCertificateResponse::decode(&wire[..5]).is_err());
        let mut trailing = wire.clone();
        trailing.push(0x00);
        assert!(VerifyCertificateResponse::decode(&trailing).is_err());

        // proofOfOwnership with and without optional ephemeral pubkey.
        let proof = ProofOfOwnershipRequest {
            proof_of_ownership: vec![0xDE, 0xAD, 0xBE, 0xEF],
            ephemeral_pub_key: None,
        };
        let wire = proof.encode().unwrap();
        assert_eq!(wire, vec![0x29, 0x03, 0x00, 0x04, 0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(ProofOfOwnershipRequest::decode(&wire).unwrap(), proof);
        assert_eq!(
            encode_proof_of_ownership_request(&[0xDE, 0xAD, 0xBE, 0xEF], Some(&[0x01, 0x02]))
                .unwrap(),
            vec![0x29, 0x03, 0x00, 0x04, 0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x02, 0x01, 0x02]
        );
        assert!(ProofOfOwnershipRequest {
            proof_of_ownership: vec![],
            ephemeral_pub_key: None
        }
        .encode()
        .is_err());
        assert!(ProofOfOwnershipRequest::decode(&[0x29, 0x03, 0x00, 0x04, 0xDE]).is_err());

        // transmitCertificate exact wire layout.
        let cert = TransmitCertificateRequest {
            certificate_evaluation_id: 0x1234,
            certificate: vec![0xAA, 0xBB],
        };
        let wire = cert.encode().unwrap();
        assert_eq!(wire, vec![0x29, 0x04, 0x12, 0x34, 0x00, 0x02, 0xAA, 0xBB]);
        assert_eq!(TransmitCertificateRequest::decode(&wire).unwrap(), cert);
        assert!(TransmitCertificateRequest {
            certificate_evaluation_id: 0,
            certificate: vec![]
        }
        .encode()
        .is_err());
        assert!(TransmitCertificateRequest::decode(&wire[..6]).is_err());
    }

    #[test]
    fn authentication_methods_require_real_write_with_zero_frames_elsewhere() {
        for mode in [
            SafetyMode::Simulation,
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
        ] {
            let mut transport = AuthMockTransport::new();
            {
                let mut client = UdsClient::new(&mut transport, mode);
                let checks: Vec<Result<()>> = vec![
                    client.de_authenticate(0x7E0).map(|_| ()),
                    client
                        .verify_certificate_unidirectional(0x7E0, 0, &[1], &[2])
                        .map(|_| ()),
                    client
                        .verify_certificate_bidirectional(0x7E0, 0, &[1], &[2])
                        .map(|_| ()),
                    client
                        .proof_of_ownership(0x7E0, &[0xAA, 0xBB], None)
                        .map(|_| ()),
                    client.transmit_certificate(0x7E0, 1, &[0xAA]).map(|_| ()),
                ];
                for (idx, result) in checks.into_iter().enumerate() {
                    let err = result.unwrap_err();
                    assert!(
                        matches!(err, Error::Blocked(_)),
                        "{mode:?} method {idx} must be Blocked, got {err:?}"
                    );
                }
            }
            assert_eq!(transport.frames_sent, 0, "{mode:?}: zero frames");
            assert!(transport.sent_payloads.is_empty(), "{mode:?}");
        }

        // Raw request() stays fail-closed for 0x29 non-08 subfunctions in
        // every real tier; the dedicated methods did not widen the gate.
        for mode in [
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
            SafetyMode::RealWrite,
        ] {
            let mut transport = AuthMockTransport::new();
            {
                let mut client = UdsClient::new(&mut transport, mode);
                for blocked in [
                    &[0x29][..],
                    &[0x29, 0x00][..],
                    &[0x29, 0x01][..],
                    &[0x29, 0x02][..],
                    &[0x29, 0x03][..],
                    &[0x29, 0x04][..],
                ] {
                    let err = client.request(0x7E0, blocked).unwrap_err();
                    assert!(
                        matches!(err, Error::Blocked(_)),
                        "{mode:?} raw {blocked:02X?}: {err:?}"
                    );
                }
            }
            assert_eq!(
                transport.frames_sent, 0,
                "{mode:?}: raw blocked before frame"
            );
        }
    }

    #[test]
    fn authentication_handshake_0x29_01_then_0x03_over_mock_ecu() {
        let mut transport = AuthMockTransport::new();
        transport.pending_78_once = true;
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            let cert: Vec<u8> = (0u8..20).collect();
            let challenge = vec![0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80];
            let response = client
                .verify_certificate_unidirectional(0x7E0, 0x00, &cert, &challenge)
                .unwrap();
            assert_eq!(response.subfunction, 0x01);
            assert!(response.is_success());
            assert_eq!(response.ecu_challenge, vec![0xAA, 0xBB, 0xCC, 0xDD]);
            assert_eq!(response.ephemeral_pub_key, vec![0x11, 0x22, 0x33, 0x44]);

            let proof_response = client
                .proof_of_ownership(0x7E0, &[0xDE, 0xAD, 0xBE, 0xEF], Some(&[0xAA, 0xBB]))
                .unwrap();
            assert_eq!(proof_response.subfunction, 0x03);
            assert!(proof_response.is_success());

            // Preflight PID reads happened once, then 0x29 01 (multi-frame
            // with NRC 0x78) and 0x29 03.
            assert_eq!(transport.sent_payloads[0], vec![0x01, 0x42]);
            assert_eq!(transport.sent_payloads[1], vec![0x01, 0x0C]);
            let expected_verify = VerifyCertificateRequest::unidirectional(0x00, &cert, &challenge)
                .encode()
                .unwrap();
            assert_eq!(transport.sent_payloads[2], expected_verify);
            let expected_proof =
                encode_proof_of_ownership_request(&[0xDE, 0xAD, 0xBE, 0xEF], Some(&[0xAA, 0xBB]))
                    .unwrap();
            assert_eq!(transport.sent_payloads[3], expected_proof);
            // Multi-frame verify request sent FF + CFs.
            assert!(transport.frames_sent > 4);
        }

        // Bidirectional verify + transmitCertificate + deAuthenticate all
        // work on the same RealWrite-gated path.
        let mut transport = AuthMockTransport::new();
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            let response = client
                .verify_certificate_bidirectional(0x7E0, 0x01, &[0x01, 0x02], &[0x03])
                .unwrap();
            assert_eq!(response.subfunction, 0x02);
            assert_eq!(response.ecu_challenge, vec![0xAA, 0xBB, 0xCC, 0xDD]);
            let tx = client
                .transmit_certificate(0x7E0, 0x1234, &[0xAA, 0xBB])
                .unwrap();
            assert!(tx.is_success());
            let deauth = client.de_authenticate(0x7E0).unwrap();
            assert!(deauth.is_success());
        }
        // The same preflight cached; 0x29 02, 0x29 04 and 0x29 00 frames sent.
        let sent: Vec<&[u8]> = transport.sent_payloads.iter().map(Vec::as_slice).collect();
        assert!(sent.iter().any(|p| p.starts_with(&[0x29, 0x02])));
        assert!(sent
            .iter()
            .any(|p| p == &[0x29, 0x04, 0x12, 0x34, 0x00, 0x02, 0xAA, 0xBB]));
        assert!(sent.iter().any(|p| p == &[0x29, 0x00]));
    }

    #[test]
    fn authentication_proof_of_ownership_rejects_unsuccessful_return_value() {
        let mut transport = AuthMockTransport::new();
        transport.proof_return_value = 0x01;
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            client
                .proof_of_ownership(0x7E0, &[0xDE, 0xAD], None)
                .unwrap_err()
        };
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
    }
}
