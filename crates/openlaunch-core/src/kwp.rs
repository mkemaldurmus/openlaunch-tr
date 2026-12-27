//! KWP2000 (ISO 14230) client and simulator — the pre-2008-check protocol
//! still used by early-2000s Fiat/Renault/Ford ECUs on K-line/CAN.
//!
//! Frame format (physical addressing):
//! `[Fmt][Len?][Target][Source][payload...][Checksum]`
//! - `Fmt = 0x80 | min(payload_len, 63)`; payloads of 63+ bytes use
//!   `Fmt = 0x80` followed by an explicit length byte.
//! - `Checksum` is the byte-sum (mod 256) of all preceding bytes.
//! - Positive responses increment the service id by `0x40`;
//!   negative responses are `[0x7F, sid, nrc]`.
//!
//! The client talks to a byte-oriented [`KwpLink`]: [`KwpSimLink`] in-memory,
//! [`ElmKwpLink`] over an ELM327/STN stream, or [`SerialKwpLink`] over a real
//! K-Line serial port. The [`SafetyMode`] gate is KWP-specific: real mode
//! allows StartCommunication/ReadDTC/ReadData/TesterPresent and blocks
//! writes. `RealClearDtc` additionally allows ClearDTC (`0x14`); `RealWrite`
//! stays fail-closed on KWP (no backup/snapshot support), so it permits the
//! same read + clear set and blocks SecurityAccess/WriteData/RoutineControl.
//!
//! **`vehicle_verified: false`**: [`SerialKwpLink`] is exercised against a
//! pseudo-terminal simulator with an injected clock; no physical adapter or
//! vehicle ECU was used.

pub use crate::edc15;

use crate::brands::BrandProfile;
use crate::dtc;
use crate::kline_hal::{self, KLineClock, KLineLine, SerialKLine, SystemClock};
use crate::sim::sim_signal_raw;
use crate::transport::{Error, Result, SafetyMode};
use std::collections::VecDeque;
use std::time::Duration;

/// Tester (client) logical address, conventional KWP tester address.
pub const TESTER_ADDRESS: u8 = 0xF1;
/// Default ECU logical address used by the simulator.
pub const DEFAULT_ECU_ADDRESS: u8 = 0x33;

/// ISO 14230-3 `groupOfDTC` for all DTC groups (`0xFF00`).
pub const KWP_CLEAR_GROUP_ALL: u16 = 0xFF00;
/// ISO 14230-3 `groupOfDTC` for powertrain / older VAG-Fiat-PSA ECUs
/// (`0x0000`).
pub const KWP_CLEAR_GROUP_POWERTRAIN: u16 = 0x0000;
/// ISO 14230-3 `groupOfDTC` for the chassis / ABS group (`0x4000`, e.g.
/// Hyundai/Kia ABS ECUs).
pub const KWP_CLEAR_GROUP_CHASSIS: u16 = 0x4000;

/// Whether a KWP service may run under `mode`
/// (read-class services stay available in real-vehicle read-only mode).
pub fn kwp_allows(mode: SafetyMode, sid: u8) -> bool {
    match mode {
        SafetyMode::Simulation => true,
        SafetyMode::RealReadOnly => matches!(sid, 0x10 | 0x81 | 0x18 | 0x21 | 0x3E),
        SafetyMode::RealClearDtc => matches!(sid, 0x10 | 0x81 | 0x14 | 0x18 | 0x21 | 0x3E),
        // KWP has no pre-write backup/snapshot support, so RealWrite stays
        // fail-closed: reads + ClearDTC only (0x27/0x2E/0x31 stay blocked).
        SafetyMode::RealWrite => matches!(sid, 0x10 | 0x81 | 0x14 | 0x18 | 0x21 | 0x3E),
    }
}

/// Encode one KWP frame: `[Fmt][Len?][Target][Source][payload][Checksum]`.
pub fn encode_kwp_frame(target: u8, source: u8, payload: &[u8]) -> Result<Vec<u8>> {
    if payload.is_empty() {
        return Err(Error::Protocol("empty KWP payload".into()));
    }
    if payload.len() > 255 {
        return Err(Error::Protocol(format!(
            "KWP payload {} bytes exceeds 255",
            payload.len()
        )));
    }
    let mut frame = Vec::with_capacity(payload.len() + 5);
    if payload.len() < 63 {
        frame.push(0x80 | payload.len() as u8);
    } else {
        frame.push(0x80);
        frame.push(payload.len() as u8);
    }
    frame.push(target);
    frame.push(source);
    frame.extend_from_slice(payload);
    let checksum: u8 = frame.iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    frame.push(checksum);
    Ok(frame)
}

/// Decode one KWP frame into `(target, source, payload)`.
pub fn decode_kwp_frame(frame: &[u8]) -> Result<(u8, u8, Vec<u8>)> {
    if frame.len() < 5 {
        return Err(Error::Protocol("truncated KWP frame".into()));
    }
    let fmt = frame[0];
    if fmt & 0xC0 != 0x80 {
        return Err(Error::Protocol(format!(
            "unsupported KWP addressing mode in Fmt byte 0x{fmt:02X}"
        )));
    }
    let mut pos = 1usize;
    let payload_len = if fmt & 0x3F == 0 {
        let len = *frame
            .get(pos)
            .ok_or_else(|| Error::Protocol("truncated KWP length byte".into()))?;
        pos += 1;
        len as usize
    } else {
        (fmt & 0x3F) as usize
    };
    let expected = pos + 2 + payload_len + 1;
    if frame.len() != expected {
        return Err(Error::Protocol(format!(
            "KWP frame length {} does not match declared payload length {payload_len}",
            frame.len()
        )));
    }
    let expect_cs: u8 = frame[..frame.len() - 1]
        .iter()
        .fold(0u8, |acc, b| acc.wrapping_add(*b));
    if expect_cs != *frame.last().unwrap() {
        return Err(Error::Protocol("KWP checksum mismatch".into()));
    }
    let target = frame[pos];
    let source = frame[pos + 1];
    let payload = frame[pos + 2..pos + 2 + payload_len].to_vec();
    Ok((target, source, payload))
}

/// KWP2000 physical header address after a 5-baud wake-up.
///
/// Most VAG KWP2000 controllers use the same byte for wake-up and framed
/// messages; EDC16 is the confirmed exception (wake-up `0x01`, keyword 2031,
/// header `0x10`). Port of `vag-kw1281test/Kwp2000/Kwp2000Addressing.cs`
/// (`HeaderAddress`).
pub fn kwp2000_header_address(wakeup_address: u8, keyword: u16) -> u8 {
    match (wakeup_address, keyword) {
        (0x01, 2031) => 0x10, // EDC16
        (0x01, 2027) => 0x01, // EDC15
        _ => wakeup_address,
    }
}

/// Header addresses to probe, in order, after a 5-baud wake-up.
///
/// Confirmed or unknown pairs return one address; otherwise the wake-up
/// address is tried first followed by the SAE J2178 fallback (`0x03 -> 0x28`,
/// port of `Kwp2000Addressing.Candidates`).
pub fn kwp2000_header_candidates(wakeup_address: u8, keyword: u16) -> Vec<u8> {
    if matches!((wakeup_address, keyword), (0x01, 2031) | (0x01, 2027))
        || wakeup_address != 0x03
    {
        return vec![kwp2000_header_address(wakeup_address, keyword)];
    }
    vec![wakeup_address, 0x28]
}

/// Byte-stream link underneath the KWP client (K-line, ELM, simulator...).
pub trait KwpLink {
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()>;
    fn recv_bytes(&mut self) -> Result<Vec<u8>>;
    /// Drop stale bytes left from a previous reply before sending the next
    /// request (ports the pre-request stale-byte draining of
    /// `KW2000Dialog.DrainForP3`). Default is a no-op for links that cannot
    /// inspect their receive buffer cheaply.
    fn clear_receive_buffer(&mut self) -> Result<()> {
        Ok(())
    }
}

/// One KWP DTC record (2-byte SAE code + status byte).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KwpDtc {
    pub code: String,
    pub status: u8,
}

/// Result of StartCommunication (`0x10`): keyword bytes from the ECU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KwpSession {
    pub kb1: u8,
    pub kb2: u8,
}

/// KWP2000 client over a [`KwpLink`].
pub struct KwpClient<'a, L: KwpLink> {
    link: &'a mut L,
    mode: SafetyMode,
    tester: u8,
    ecu: u8,
    iso9141: bool,
}

impl<'a, L: KwpLink> KwpClient<'a, L> {
    pub fn new(link: &'a mut L, mode: SafetyMode) -> Self {
        Self::with_addresses(link, mode, TESTER_ADDRESS, DEFAULT_ECU_ADDRESS)
    }

    pub fn with_addresses(link: &'a mut L, mode: SafetyMode, tester: u8, ecu: u8) -> Self {
        KwpClient {
            link,
            mode,
            tester,
            ecu,
            iso9141: false,
        }
    }

    /// ISO 9141-2 client: the ELM 5-baud init already established the
    /// link, so `start_communication` reports the fixed 0x08/0x08
    /// keyword bytes without wire traffic (services are identical).
    pub fn iso9141(link: &'a mut L, mode: SafetyMode) -> Self {
        let mut client = Self::new(link, mode);
        client.iso9141 = true;
        client
    }

    pub fn is_iso9141(&self) -> bool {
        self.iso9141
    }

    pub fn mode(&self) -> SafetyMode {
        self.mode
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty KWP request".into()));
        }
        let sid = payload[0];
        if !kwp_allows(self.mode, sid) {
            return Err(Error::Blocked(format!(
                "KWP service 0x{sid:02X} is blocked in {:?} mode (read-only: StartCommunication 0x81/0x18/0x21/0x3E allowed)",
                self.mode
            )));
        }
        let frame = encode_kwp_frame(self.ecu, self.tester, payload)?;
        self.link.clear_receive_buffer()?;
        self.link.send_bytes(&frame)?;
        let response_frame = self.link.recv_bytes()?;
        let (target, source, response) = decode_kwp_frame(&response_frame)?;
        if target != self.tester || source != self.ecu {
            return Err(Error::Protocol(format!(
                "KWP response addressed {source:02X}->{target:02X}, expected {:02X}->{:02X}",
                self.ecu, self.tester
            )));
        }
        if response.first() == Some(&0x7F) {
            let nrc = response.get(2).copied().unwrap_or(0);
            return Err(Error::Nrc { service: sid, code: nrc });
        }
        let expected = sid.wrapping_add(0x40);
        if response.first() != Some(&expected) {
            return Err(Error::Protocol(format!(
                "unexpected KWP response SID (expected 0x{expected:02X}, got {})",
                response
                    .first()
                    .map(|b| format!("0x{b:02X}"))
                    .unwrap_or_else(|| "empty".into())
            )));
        }
        Ok(response)
    }

    /// StartCommunication (`0x81`): returns the ECU keyword bytes from the
    /// positive response `[0xC1, kb1, kb2]` (ISO 14230).
    pub fn start_communication(&mut self) -> Result<KwpSession> {
        if self.iso9141 {
            return Ok(KwpSession { kb1: 0x08, kb2: 0x08 });
        }
        let response = self.request(&[0x81])?;
        if response.len() < 3 {
            return Err(Error::Protocol(
                "short StartCommunication response".into(),
            ));
        }
        Ok(KwpSession {
            kb1: response[1],
            kb2: response[2],
        })
    }

    /// Read DTCs (`0x18`): `[0x58, count, (code_hi, code_lo, status)*]`.
    pub fn read_dtcs(&mut self) -> Result<Vec<KwpDtc>> {
        let response = self.request(&[0x18])?;
        if response.len() < 2 {
            return Err(Error::Protocol("short KWP DTC response".into()));
        }
        let mut out = Vec::new();
        for record in response[2..].as_chunks::<3>().0 {
            out.push(KwpDtc {
                code: dtc::decode_sae(record[0], record[1]),
                status: record[2],
            });
        }
        Ok(out)
    }

    /// ReadDataByLocalIdentifier (`0x21`): raw data record bytes.
    pub fn read_data(&mut self, local_id: u16) -> Result<Vec<u8>> {
        let [hi, lo] = local_id.to_be_bytes();
        let response = self.request(&[0x21, hi, lo])?;
        if response.len() < 3 || response[1] != hi || response[2] != lo {
            return Err(Error::Protocol(format!(
                "unexpected KWP live-data response for local id 0x{local_id:04X}"
            )));
        }
        Ok(response[3..].to_vec())
    }

    /// Clear DTCs (`0x14`) for an explicit ISO 14230-3 2-byte `groupOfDTC`.
    ///
    /// KWP2000 ClearDiagnosticInformation is a 3-byte request payload
    /// `[0x14, group_hi, group_lo]` (unlike UDS 4-byte `0x14`). Common groups:
    /// [`KWP_CLEAR_GROUP_ALL`] (`0xFF00`, all DTCs),
    /// [`KWP_CLEAR_GROUP_POWERTRAIN`] (`0x0000`, powertrain / older VAG-Fiat-PSA)
    /// and [`KWP_CLEAR_GROUP_CHASSIS`] (`0x4000`, chassis / Hyundai-Kia ABS).
    ///
    /// Blocked in RealReadOnly mode by the KWP gate; requires
    /// SafetyMode::RealClearDtc or RealWrite on real vehicles. The positive
    /// response must be `[0x54]` (or `[0x54, group_hi, group_lo]` when the ECU
    /// echoes the group); negative responses surface as [`Error::Nrc`].
    pub fn clear_dtcs_group(&mut self, group: u16) -> Result<()> {
        let [hi, lo] = group.to_be_bytes();
        let response = self.request(&[0x14, hi, lo])?;
        if response.first() != Some(&0x54) {
            return Err(Error::Protocol(format!(
                "unexpected KWP ClearDTC response (expected 0x54, got {:02X?})",
                response
            )));
        }
        if response.len() != 1
            && !(response.len() == 3 && response[1] == hi && response[2] == lo)
        {
            return Err(Error::Protocol(format!(
                "unexpected KWP ClearDTC response for group 0x{group:04X}: {response:02X?}"
            )));
        }
        Ok(())
    }

    /// Clear all DTCs (`0x14 0xFF 0x00`, ISO 14230-3 default groupOfDTC).
    /// Blocked in RealReadOnly mode by the KWP gate.
    pub fn clear_dtcs(&mut self) -> Result<()> {
        self.clear_dtcs_group(KWP_CLEAR_GROUP_ALL)
    }

    /// TesterPresent (`0x3E`, no optional test-mode body, matching
    /// `vag-kw1281test`'s KWP2000 wire vector `81 28 F1 3E D8`).
    pub fn tester_present(&mut self) -> Result<()> {
        self.request(&[0x3E])?;
        Ok(())
    }
}

/// In-memory KWP2000 ECU simulator (single ECU at [`DEFAULT_ECU_ADDRESS`]).
pub struct KwpSimLink {
    brand: &'static BrandProfile,
    started: bool,
    iso9141: bool,
    dtcs_cleared: bool,
    tick: u32,
    inbox: VecDeque<Vec<u8>>,
}

impl KwpSimLink {
    pub fn new(brand: &'static BrandProfile) -> Self {
        KwpSimLink {
            brand,
            started: false,
            iso9141: false,
            dtcs_cleared: false,
            tick: 0,
            inbox: VecDeque::new(),
        }
    }

    pub fn brand(&self) -> &'static BrandProfile {
        self.brand
    }

    /// ISO 9141-2 mode: services answer without a StartCommunication
    /// exchange (the ELM 5-baud init already opened the link).
    pub fn iso9141(brand: &'static BrandProfile) -> Self {
        let mut sim = Self::new(brand);
        sim.iso9141 = true;
        sim
    }

    pub fn is_iso9141(&self) -> bool {
        self.iso9141
    }
}

impl KwpSimLink {
    fn handle(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let sid = payload[0];
        if sid != 0x81 && !self.started && !self.iso9141 {
            return Ok(vec![0x7F, sid, 0x7F]);
        }
        Ok(match sid {
            0x81 => {
                self.started = true;
                vec![0xC1, 0x8F, 0x8F]
            }
            0x18 => {
                if self.dtcs_cleared {
                    vec![0x58, 0]
                } else {
                    let mut r = vec![0x58, self.brand.dtcs.len().min(255) as u8];
                    for (code, _) in self.brand.dtcs {
                        r.extend_from_slice(&dtc::encode_sae(code)?);
                        r.push(0x2F);
                    }
                    r
                }
            }
            0x21 => {
                if payload.len() < 3 {
                    vec![0x7F, 0x21, 0x13]
                } else {
                    let local_id = u16::from_be_bytes([payload[1], payload[2]]);
                    let tick = self.tick;
                    self.tick = self.tick.wrapping_add(1);
                    match sim_signal_raw(local_id, tick) {
                        Some(data) => {
                            let mut r = vec![0x61, payload[1], payload[2]];
                            r.extend_from_slice(&data);
                            r
                        }
                        None => vec![0x7F, 0x21, 0x31],
                    }
                }
            }
            0x14 => {
                if payload.len() != 3 {
                    vec![0x7F, 0x14, 0x13]
                } else {
                    self.dtcs_cleared = true;
                    vec![0x54]
                }
            }
            0x3E => vec![0x7E, payload.get(1).copied().unwrap_or(0)],
            _ => vec![0x7F, sid, 0x11],
        })
    }
}

impl KwpLink for KwpSimLink {
    fn clear_receive_buffer(&mut self) -> Result<()> {
        self.inbox.clear();
        Ok(())
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let (target, source, payload) = decode_kwp_frame(bytes)?;
        if target != DEFAULT_ECU_ADDRESS || payload.is_empty() {
            return Ok(()); // not for us: stay silent (client will time out)
        }
        let response = self.handle(&payload)?;
        let frame = encode_kwp_frame(source, DEFAULT_ECU_ADDRESS, &response)?;
        self.inbox.push_back(frame);
        Ok(())
    }

    fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        self.inbox.pop_front().ok_or(Error::Timeout)
    }
}

/// Real K-line adapter: an ELM327/STN speaking KWP2000/ISO 9141-2. The
/// adapter sends only the data payload as hex; the ELM builds the
/// header/checksum itself (`ATH0` keeps responses payload-only) and
/// terminates output with the `>` prompt. Verified against a fake ELM in
/// tests; no physical adapter was used.
///
/// ELM327 K-line protocol selection (`ATSPn`) per the ELM327 datasheet:
/// 3 = ISO 9141-2, 4 = ISO 14230 KWP2000 5-baud init, 5 = ISO 14230
/// KWP2000 fast init.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElmKwpProtocol {
    /// KWP2000 (ISO 14230) with fast initialization (`ATSP5`).
    KwpFastInit,
    /// KWP2000 (ISO 14230) with 5-baud initialization (`ATSP4`).
    Kwp5Baud,
    /// ISO 9141-2 K-Line (`ATSP3`).
    Iso9141,
}

impl ElmKwpProtocol {
    fn at_command(self) -> &'static str {
        match self {
            ElmKwpProtocol::KwpFastInit => "ATSP5",
            ElmKwpProtocol::Kwp5Baud => "ATSP4",
            ElmKwpProtocol::Iso9141 => "ATSP3",
        }
    }
}

pub struct ElmKwpLink<S: std::io::Read + std::io::Write> {
    stream: S,
    tester: u8,
    ecu: u8,
    protocol: ElmKwpProtocol,
    rx_buf: Vec<u8>,
}

fn elm_io(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock {
        Error::Timeout
    } else {
        Error::Io(format!("elm kwp: {e}"))
    }
}

impl<S: std::io::Read + std::io::Write> ElmKwpLink<S> {
    pub fn new(stream: S) -> Self {
        Self::with_addresses(stream, TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, true)
    }

    pub fn with_addresses(stream: S, tester: u8, ecu: u8, fast_init: bool) -> Self {
        Self::with_protocol(
            stream,
            tester,
            ecu,
            if fast_init {
                ElmKwpProtocol::KwpFastInit
            } else {
                ElmKwpProtocol::Kwp5Baud
            },
        )
    }

    pub fn with_protocol(stream: S, tester: u8, ecu: u8, protocol: ElmKwpProtocol) -> Self {
        ElmKwpLink {
            stream,
            tester,
            ecu,
            protocol,
            rx_buf: Vec::new(),
        }
    }

    /// Initialize the adapter: echo off, LF off, protocol select
    /// (ATSP3 ISO 9141-2 / ATSP4 KWP 5-baud / ATSP5 KWP fast init),
    /// headers off, header destination = ECU.
    pub fn init(&mut self) -> Result<()> {
        self.at_command("ATE0")?;
        self.at_command("ATL0")?;
        self.at_command(self.protocol.at_command())?;
        self.at_command("ATH0")?;
        self.at_command(&format!("ATSH{:02X}", self.ecu))?;
        Ok(())
    }

    fn write_line(&mut self, line: &str) -> Result<()> {
        self.stream
            .write_all(line.as_bytes())
            .map_err(elm_io)?;
        self.stream.write_all(b"\r").map_err(elm_io)?;
        self.stream.flush().map_err(elm_io)
    }

    fn read_until_prompt(&mut self) -> Result<String> {
        let mut chunk = [0u8; 128];
        loop {
            if let Some(pos) = self.rx_buf.iter().position(|b| *b == b'>') {
                let content: Vec<u8> = self.rx_buf.drain(..=pos).collect();
                return Ok(
                    String::from_utf8_lossy(&content[..content.len() - 1]).into_owned(),
                );
            }
            let n = self.stream.read(&mut chunk).map_err(elm_io)?;
            if n == 0 {
                return Err(Error::Timeout);
            }
            self.rx_buf.extend_from_slice(&chunk[..n]);
        }
    }

    fn at_command(&mut self, cmd: &str) -> Result<String> {
        self.write_line(cmd)?;
        self.read_until_prompt()
    }
}

impl<S: std::io::Read + std::io::Write> KwpLink for ElmKwpLink<S> {
    fn clear_receive_buffer(&mut self) -> Result<()> {
        self.rx_buf.clear();
        Ok(())
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let (_, _, payload) = decode_kwp_frame(bytes)?;
        let hex: String = payload.iter().map(|b| format!("{b:02X}")).collect();
        self.write_line(&hex)
    }

    fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        let text = self.read_until_prompt()?;
        let trimmed = text.trim();
        if trimmed.contains("NO DATA") {
            return Err(Error::Timeout);
        }
        if trimmed.contains("ERROR") || trimmed == "?" {
            return Err(Error::Protocol(format!(
                "ELM KWP error response: {trimmed}"
            )));
        }
        let digits: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        if digits.is_empty() {
            return Err(Error::Timeout);
        }
        if !digits.len().is_multiple_of(2) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Protocol(format!(
                "bad ELM KWP response hex: {trimmed:?}"
            )));
        }
        let mut payload = Vec::with_capacity(digits.len() / 2);
        for i in (0..digits.len()).step_by(2) {
            payload.push(
                u8::from_str_radix(&digits[i..i + 2], 16)
                    .map_err(|_| Error::Protocol(format!("bad ELM KWP response hex: {trimmed:?}")))?,
            );
        }
        encode_kwp_frame(self.tester, self.ecu, &payload)
    }
}

/// Real serial K-Line adapter for KWP2000 (ISO 14230 fast init).
///
/// Wraps [`crate::kline_hal::SerialKLine`] at
/// [`crate::kline_hal::KLINE_BAUD_RATE`]. The first `StartCommunication`
/// (`0x81`) frame triggers a one-time
/// [`crate::kline_hal::fast_init_pulse`] (25 ms low / 25 ms high) before the
/// frame bytes are written; every other request is sent/read as a raw KWP
/// frame. `clear_receive_buffer` is a best-effort no-op because the
/// [`crate::serial::SerialPort`] wrapper does not expose a buffer-drain call.
///
/// Fast-init pulse timing is validated non-strictly by default: the
/// `FastInitConfig::default()` ±1 ms gate around 25 ms is meant for
/// deterministic `SimClock` tests, while real `std::thread::sleep` / OS
/// scheduling jitter can exceed it and must not abort a real KWP session.
/// Strict validation is preserved as an explicit opt-in via
/// [`SerialKwpLink::set_strict_timing`]`(true)` (deterministic tests/bench);
/// it rejects an out-of-spec pulse with `Error::Protocol` before any request
/// bytes are written. Safety gates are unaffected.
///
/// **`vehicle_verified: false`**: exercised only against a pseudo-terminal
/// simulator with an injected [`KLineClock`]; no physical KKL/adapter or
/// vehicle ECU was used.
pub struct SerialKwpLink<C: KLineClock = SystemClock> {
    line: SerialKLine,
    clock: C,
    pulsed: bool,
    /// Opt-in strict 25 ms ± 1 ms fast-init pulse validation (default false
    /// for real serial links to tolerate OS sleep/scheduling jitter).
    strict_timing: bool,
    /// Request frame just written, used to strip its exact half-duplex echo
    /// before parsing the ECU response. Cleared after one receive attempt.
    pending_echo: Option<Vec<u8>>,
}

impl SerialKwpLink<SystemClock> {
    /// Open `path` at `10400` baud K-Line with the wall clock.
    pub fn open(path: &str, timeout: Duration) -> Result<Self> {
        Self::open_with_clock(path, timeout, SystemClock::new())
    }
}

impl<C: KLineClock> SerialKwpLink<C> {
    /// Open `path` with an injected clock (deterministic tests never sleep).
    pub fn open_with_clock(path: &str, timeout: Duration, clock: C) -> Result<Self> {
        let line = SerialKLine::open(path, kline_hal::KLINE_BAUD_RATE, timeout)?;
        Ok(Self {
            line,
            clock,
            pulsed: false,
            strict_timing: false,
            pending_echo: None,
        })
    }

    /// Whether the one-time fast-init pulse has already been emitted.
    pub fn is_pulsed(&self) -> bool {
        self.pulsed
    }

    /// Enable or disable strict 25 ms ± 1 ms validation of the fast-init
    /// pulse. Defaults to `false` so real serial links tolerate OS sleep and
    /// scheduling jitter; opt in to `true` for deterministic tests/bench runs.
    pub fn set_strict_timing(&mut self, strict: bool) {
        self.strict_timing = strict;
    }

    /// Whether the fast-init pulse enforces the strict ±1 ms timing gate
    /// (default `false`).
    pub fn strict_timing(&self) -> bool {
        self.strict_timing
    }

    pub fn line(&self) -> &SerialKLine {
        &self.line
    }

    pub fn line_mut(&mut self) -> &mut SerialKLine {
        &mut self.line
    }
}

impl<C: KLineClock> KwpLink for SerialKwpLink<C> {
    fn clear_receive_buffer(&mut self) -> Result<()> {
        self.pending_echo = None;
        Ok(())
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        let (_, _, payload) = decode_kwp_frame(bytes)?;
        if !self.pulsed && payload.starts_with(&[0x81]) {
            let config = kline_hal::FastInitConfig {
                strict_timing: self.strict_timing,
                ..kline_hal::FastInitConfig::default()
            };
            kline_hal::fast_init_pulse(&mut self.line, &mut self.clock, &config)?;
            self.pulsed = true;
        }
        self.pending_echo = Some(bytes.to_vec());
        let result = KLineLine::write_bytes(&mut self.line, bytes);
        if result.is_err() {
            self.pending_echo = None;
        }
        result
    }

    fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        // A K-Line adapter is half-duplex and echoes every transmitted byte
        // before the ECU answer. Strip the exact request frame when present
        // (once, bounded) and otherwise return the first frame unchanged so
        // no-echo adapters keep working.
        let echo = self.pending_echo.take();
        let frame = kline_hal::read_kwp_frame(&mut self.line)?;
        if echo.as_deref() == Some(frame.as_slice()) {
            return kline_hal::read_kwp_frame(&mut self.line);
        }
        Ok(frame)
    }
}

impl KwpLink for Box<dyn KwpLink> {
    fn clear_receive_buffer(&mut self) -> Result<()> {
        (**self).clear_receive_buffer()
    }

    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        (**self).send_bytes(bytes)
    }

    fn recv_bytes(&mut self) -> Result<Vec<u8>> {
        (**self).recv_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;

    struct RecordingKwpLink {
        sent: Vec<Vec<u8>>,
        response: Vec<u8>,
    }

    impl KwpLink for RecordingKwpLink {
        fn clear_receive_buffer(&mut self) -> Result<()> {
            Ok(())
        }
        fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
            self.sent.push(bytes.to_vec());
            Ok(())
        }
        fn recv_bytes(&mut self) -> Result<Vec<u8>> {
            Ok(self.response.clone())
        }
    }

    #[test]
    fn kwp_clear_uses_two_byte_group_of_dtc() {
        let response = encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x54]).unwrap();
        let mut link = RecordingKwpLink {
            sent: Vec::new(),
            response,
        };
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
            client.clear_dtcs().unwrap();
            client.clear_dtcs_group(0x0000).unwrap();
            client.clear_dtcs_group(0x4000).unwrap();
            client.clear_dtcs_group(0xFF00).unwrap();
        }
        let payloads: Vec<Vec<u8>> = link
            .sent
            .iter()
            .map(|frame| decode_kwp_frame(frame).unwrap().2)
            .collect();
        assert_eq!(
            payloads,
            vec![
                vec![0x14, 0xFF, 0x00],
                vec![0x14, 0x00, 0x00],
                vec![0x14, 0x40, 0x00],
                vec![0x14, 0xFF, 0x00],
            ]
        );
        // No 4-byte UDS-style 0x14 frame may ever be emitted on KWP.
        assert!(payloads.iter().all(|p| p.len() == 3));
    }

    #[test]
    fn frame_roundtrip_short_long_and_checksum() {
        let frame = encode_kwp_frame(0x33, 0xF1, &[0x81]).unwrap();
        // Fmt=0x81 (len 1), target, source, payload, checksum.
        assert_eq!(frame[0], 0x81);
        assert_eq!(frame[1], 0x33);
        assert_eq!(frame[2], 0xF1);
        let expect_cs: u8 = frame[..frame.len() - 1].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        assert_eq!(*frame.last().unwrap(), expect_cs);
        let (tgt, src, payload) = decode_kwp_frame(&frame).unwrap();
        assert_eq!((tgt, src), (0x33, 0xF1));
        assert_eq!(payload, vec![0x81]);

        // >=63-byte payload uses the extended length byte.
        let long = vec![0x21u8; 70];
        let frame = encode_kwp_frame(0x33, 0xF1, &long).unwrap();
        assert_eq!(frame[0], 0x80);
        assert_eq!(frame[1], 70);
        let (_, _, decoded) = decode_kwp_frame(&frame).unwrap();
        assert_eq!(decoded, long);

        // Checksum corruption is rejected.
        let mut bad = encode_kwp_frame(0x33, 0xF1, &[0x18]).unwrap();
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        assert!(decode_kwp_frame(&bad).is_err());
        // Truncated / empty frames are rejected.
        assert!(decode_kwp_frame(&[]).is_err());
        assert!(decode_kwp_frame(&[0x81, 0x33]).is_err());
        assert!(encode_kwp_frame(0x33, 0xF1, &[]).is_err());
        assert!(encode_kwp_frame(0x33, 0xF1, &vec![0u8; 300]).is_err());
    }

    #[test]
    fn kwp_gate_allows_reads_blocks_writes_in_real_mode() {
        for sid in [0x10, 0x81, 0x18, 0x21, 0x3E] {
            assert!(kwp_allows(SafetyMode::RealReadOnly, sid), "0x{sid:02X}");
        }
        for sid in [0x14, 0x2E, 0x31, 0x27] {
            assert!(!kwp_allows(SafetyMode::RealReadOnly, sid), "0x{sid:02X}");
            assert!(kwp_allows(SafetyMode::Simulation, sid));
        }
        // RealClearDtc unlocks only 0x14; RealWrite stays fail-closed on KWP
        // (reads + clear only): 0x2E/0x27/0x31 stay blocked.
        assert!(kwp_allows(SafetyMode::RealClearDtc, 0x14));
        assert!(!kwp_allows(SafetyMode::RealClearDtc, 0x2E));
        assert!(!kwp_allows(SafetyMode::RealClearDtc, 0x27));
        assert!(!kwp_allows(SafetyMode::RealClearDtc, 0x31));
        for sid in [0x10, 0x81, 0x14, 0x18, 0x21, 0x3E] {
            assert!(kwp_allows(SafetyMode::RealWrite, sid), "0x{sid:02X}");
            assert!(kwp_allows(SafetyMode::RealClearDtc, sid), "0x{sid:02X}");
        }
        for sid in [0x27, 0x2E, 0x31] {
            assert!(!kwp_allows(SafetyMode::RealWrite, sid), "0x{sid:02X}");
        }
    }

    /// Minimal in-memory ELM327 AT-command responder for init tests:
    /// records every CR-terminated command and answers each with `OK\r>`.
    struct FakeAtStream {
        captured: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        line: Vec<u8>,
        rx: std::collections::VecDeque<u8>,
    }

    impl FakeAtStream {
        fn new(captured: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> Self {
            FakeAtStream {
                captured,
                line: Vec::new(),
                rx: std::collections::VecDeque::new(),
            }
        }
    }

    impl std::io::Write for FakeAtStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            for &b in buf {
                if b == b'\r' {
                    let cmd = String::from_utf8_lossy(&self.line).into_owned();
                    self.line.clear();
                    self.captured.lock().unwrap().push(cmd);
                    self.rx.extend(b"OK\r>");
                } else {
                    self.line.push(b);
                }
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Read for FakeAtStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.rx.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "no queued ELM response",
                ));
            }
            let mut n = 0;
            while n < buf.len() {
                match self.rx.pop_front() {
                    Some(b) => {
                        buf[n] = b;
                        n += 1;
                    }
                    None => break,
                }
            }
            Ok(n)
        }
    }

    #[test]
    fn elm_kwp_link_init_selects_datasheet_protocols() {
        for (protocol, expected, forbidden) in [
            (ElmKwpProtocol::Iso9141, "ATSP3", ["ATSP4", "ATSP5"]),
            (ElmKwpProtocol::Kwp5Baud, "ATSP4", ["ATSP3", "ATSP5"]),
            (ElmKwpProtocol::KwpFastInit, "ATSP5", ["ATSP3", "ATSP4"]),
        ] {
            assert_eq!(protocol.at_command(), expected);
            let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let stream = FakeAtStream::new(captured.clone());
            let mut link = ElmKwpLink::with_protocol(
                stream,
                TESTER_ADDRESS,
                DEFAULT_ECU_ADDRESS,
                protocol,
            );
            link.init().unwrap();
            let cmds = captured.lock().unwrap().clone();
            assert!(cmds.iter().any(|c| c == expected), "{cmds:?}");
            for bad in forbidden {
                assert!(!cmds.iter().any(|c| c == bad), "{cmds:?}");
            }
            assert!(cmds.iter().any(|c| c == "ATSH33"), "{cmds:?}");
            assert!(!cmds.iter().any(|c| c == "ATSP6"), "{cmds:?}");
        }
    }

    /// Fake link that records every raw KWP frame sent and answers from a
    /// scripted queue of response payloads (encoded with the simulator's
    /// address pair).
    struct QueueRecordingKwpLink {
        sent: Vec<Vec<u8>>,
        responses: std::collections::VecDeque<Vec<u8>>,
    }

    impl QueueRecordingKwpLink {
        fn new(responses: Vec<Vec<u8>>) -> Self {
            QueueRecordingKwpLink {
                sent: Vec::new(),
                responses: responses.into(),
            }
        }
    }

    impl KwpLink for QueueRecordingKwpLink {
        fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
            self.sent.push(bytes.to_vec());
            Ok(())
        }

        fn recv_bytes(&mut self) -> Result<Vec<u8>> {
            let payload = self.responses.pop_front().ok_or(Error::Timeout)?;
            encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &payload)
        }
    }

    #[test]
    fn kwp_clear_dtcs_uses_two_byte_group_frames() {
        let mut link = QueueRecordingKwpLink::new(vec![
            vec![0x54],
            vec![0x54],
            vec![0x54],
            vec![0x54],
        ]);
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
            client.clear_dtcs().unwrap();
            client
                .clear_dtcs_group(KWP_CLEAR_GROUP_ALL)
                .unwrap();
            client
                .clear_dtcs_group(KWP_CLEAR_GROUP_POWERTRAIN)
                .unwrap();
            client
                .clear_dtcs_group(KWP_CLEAR_GROUP_CHASSIS)
                .unwrap();
        }
        let expected_payloads = [
            vec![0x14, 0xFF, 0x00],
            vec![0x14, 0xFF, 0x00],
            vec![0x14, 0x00, 0x00],
            vec![0x14, 0x40, 0x00],
        ];
        assert_eq!(link.sent.len(), expected_payloads.len());
        for (frame, expected) in link.sent.iter().zip(expected_payloads.iter()) {
            assert_eq!(
                *frame,
                encode_kwp_frame(DEFAULT_ECU_ADDRESS, TESTER_ADDRESS, expected).unwrap(),
                "exact wire frame for payload {expected:02X?}"
            );
            let (target, source, payload) = decode_kwp_frame(frame).unwrap();
            assert_eq!((target, source), (DEFAULT_ECU_ADDRESS, TESTER_ADDRESS));
            assert_eq!(&payload, expected);
            // ISO 14230-3 ClearDTC is a 3-byte payload (never 4-byte UDS).
            assert_eq!(payload.len(), 3);
        }
    }

    #[test]
    fn kwp_clear_dtcs_surfaces_nrc_and_respects_gate() {
        // NRC 0x22 conditionsNotCorrect from the ECU surfaces on the clear.
        let mut link = QueueRecordingKwpLink::new(vec![vec![0x7F, 0x14, 0x22]]);
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
            assert_eq!(
                client.clear_dtcs_group(KWP_CLEAR_GROUP_CHASSIS),
                Err(Error::Nrc {
                    service: 0x14,
                    code: 0x22
                })
            );
        }
        assert_eq!(link.sent.len(), 1);

        // RealReadOnly blocks the clear before any frame is sent.
        let mut link = QueueRecordingKwpLink::new(vec![vec![0x54]]);
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.clear_dtcs_group(KWP_CLEAR_GROUP_ALL),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(client.clear_dtcs(), Err(Error::Blocked(_))));
        }
        assert!(link.sent.is_empty());

        // RealClearDtc allows the clear with the exact 3-byte payload.
        let mut link = QueueRecordingKwpLink::new(vec![vec![0x54]]);
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealClearDtc);
            client.clear_dtcs().unwrap();
        }
        let (_, _, payload) = decode_kwp_frame(&link.sent[0]).unwrap();
        assert_eq!(payload, vec![0x14, 0xFF, 0x00]);

        // Simulator rejects the old malformed 4-byte UDS-style group length.
        let brand = by_id("fiat").unwrap();
        let mut sim = KwpSimLink::new(brand);
        let mut client = KwpClient::new(&mut sim, SafetyMode::Simulation);
        client.start_communication().unwrap();
        let bad = client.request(&[0x14, 0xFF, 0xFF, 0xFF]);
        assert_eq!(
            bad,
            Err(Error::Nrc {
                service: 0x14,
                code: 0x13
            })
        );
    }

    #[test]
    fn kwp_session_dtcs_live_data_and_clear_simulator() {
        let brand = by_id("fiat").unwrap();
        let mut link = KwpSimLink::new(brand);
        let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);

        // Services before StartCommunication are rejected by the ECU.
        match client.read_dtcs() {
            Err(Error::Nrc { service: 0x18, code: 0x7F }) => {}
            other => panic!("expected session NRC, got {other:?}"),
        }

        let session = client.start_communication().unwrap();
        assert_eq!(session.kb1, 0x8F);
        assert_eq!(session.kb2, 0x8F);
        client.tester_present().unwrap();

        let dtcs = client.read_dtcs().unwrap();
        assert_eq!(
            dtcs.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
            brand.dtcs.iter().map(|(c, _)| *c).collect::<Vec<_>>()
        );
        assert!(dtcs.iter().all(|d| d.status == 0x2F));

        // Live data: local id 0x2001 is the simulator RPM signal (tick 0).
        let data = client.read_data(0x2001).unwrap();
        assert_eq!(data, vec![0x0C, 0x30]);
        match client.read_data(0x9999) {
            Err(Error::Nrc { service: 0x21, code: 0x31 }) => {}
            other => panic!("expected unknown-id NRC, got {other:?}"),
        }

        client.clear_dtcs().unwrap();
        assert!(client.read_dtcs().unwrap().is_empty());
    }

    /// Fake ELM327 in KWP mode (ATH0): AT commands answer OK, hex data
    /// payloads are forwarded to the KWP simulator brain and answered
    /// with hex payload + prompt. With `no_data`, data commands answer
    /// "NO DATA" like a silent ECU.
    #[cfg(unix)]
    fn spawn_fake_elm(
        brand: &'static BrandProfile,
        no_data: bool,
    ) -> std::os::unix::net::UnixStream {
        spawn_fake_elm_captured(brand, no_data, false).0
    }

    #[cfg(unix)]
    fn spawn_fake_elm_captured(
        brand: &'static BrandProfile,
        no_data: bool,
        iso9141: bool,
    ) -> (
        std::os::unix::net::UnixStream,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        use std::io::Write;
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let captured_writer = captured.clone();
        let (client_end, device_end) = std::os::unix::net::UnixStream::pair().unwrap();
        std::thread::spawn(move || {
            use std::io::Read as _;
            let mut reader = device_end.try_clone().unwrap();
            let mut writer = device_end;
            let mut sim = if iso9141 {
                KwpSimLink::iso9141(brand)
            } else {
                KwpSimLink::new(brand)
            };
            'outer: loop {
                // ELM commands are CR-terminated; read byte-wise to '\r'.
                let mut line_bytes: Vec<u8> = Vec::new();
                let mut byte = [0u8; 1];
                loop {
                    match reader.read(&mut byte) {
                        Ok(0) | Err(_) => break 'outer,
                        Ok(_) => {}
                    }
                    if byte[0] == b'\r' {
                        break;
                    }
                    line_bytes.push(byte[0]);
                }
                let line = String::from_utf8_lossy(&line_bytes).into_owned();
                let cmd = line.trim();
                if cmd.is_empty() {
                    continue;
                }
                captured_writer.lock().unwrap().push(cmd.to_string());
                if cmd.starts_with("AT") {
                    let _ = writer.write_all(b"OK\r>");
                    let _ = writer.flush();
                    continue;
                }
                if no_data {
                    let _ = writer.write_all(b"NO DATA\r>");
                    let _ = writer.flush();
                    continue;
                }
                // Hex payload -> simulator -> hex payload response.
                let digits: String = cmd.chars().filter(|c| !c.is_whitespace()).collect();
                let mut payload = Vec::new();
                let mut i = 0;
                while i + 1 < digits.len() {
                    match u8::from_str_radix(&digits[i..i + 2], 16) {
                        Ok(b) => payload.push(b),
                        Err(_) => break,
                    }
                    i += 2;
                }
                let frame = match encode_kwp_frame(DEFAULT_ECU_ADDRESS, TESTER_ADDRESS, &payload) {
                    Ok(f) => f,
                    Err(_) => continue,
                };
                if sim.send_bytes(&frame).is_err() {
                    continue;
                }
                match sim.recv_bytes() {
                    Ok(resp) => {
                        if let Ok((_, _, resp_payload)) = decode_kwp_frame(&resp) {
                            let hex: String =
                                resp_payload.iter().map(|b| format!("{b:02X}")).collect();
                            let _ = writer.write_all(format!("{hex}\r>").as_bytes());
                        }
                    }
                    Err(_) => {
                        let _ = writer.write_all(b"NO DATA\r>");
                    }
                }
                let _ = writer.flush();
            }
        });
        (client_end, captured)
    }

    #[test]
    fn iso9141_sim_skips_session_gate_and_client_keywords() {
        let brand = by_id("fiat").unwrap();
        let mut link = KwpSimLink::iso9141(brand);
        let mut client = KwpClient::iso9141(&mut link, SafetyMode::Simulation);
        // No wire session exchange in ISO 9141 mode: keywords are the
        // fixed 0x08/0x08 pair and services answer immediately.
        let session = client.start_communication().unwrap();
        assert_eq!(session.kb1, 0x08);
        assert_eq!(session.kb2, 0x08);
        let dtcs = client.read_dtcs().unwrap();
        assert_eq!(dtcs.len(), brand.dtcs.len());
        assert!(client.read_data(0x2001).is_ok());

        // Even without start_communication, the ISO 9141 simulator
        // answers (link init already happened on the ELM side).
        let mut link2 = KwpSimLink::iso9141(brand);
        let mut client2 = KwpClient::iso9141(&mut link2, SafetyMode::Simulation);
        assert_eq!(client2.read_dtcs().unwrap().len(), brand.dtcs.len());
    }

    #[cfg(unix)]
    #[test]
    fn elm_iso9141_selects_atsp3() {
        let brand = by_id("fiat").unwrap();
        let (stream, captured) = spawn_fake_elm_captured(brand, false, true);
        let mut link = ElmKwpLink::with_protocol(
            stream,
            TESTER_ADDRESS,
            DEFAULT_ECU_ADDRESS,
            ElmKwpProtocol::Iso9141,
        );
        link.init().unwrap();
        let cmds = captured.lock().unwrap().clone();
        assert!(cmds.iter().any(|c| c == "ATSP3"), "{cmds:?}");
        assert!(
            !cmds
                .iter()
                .any(|c| c == "ATSP4" || c == "ATSP5" || c == "ATSP6"),
            "{cmds:?}"
        );
        let mut client = KwpClient::iso9141(&mut link, SafetyMode::Simulation);
        assert_eq!(client.read_dtcs().unwrap().len(), brand.dtcs.len());
    }

    #[cfg(unix)]
    #[test]
    fn elm_kwp_link_full_client_flow_against_fake_elm() {
        let brand = by_id("fiat").unwrap();
        let stream = spawn_fake_elm(brand, false);
        let mut link = ElmKwpLink::new(stream);
        link.init().unwrap();
        let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
        let session = client.start_communication().unwrap();
        assert_eq!(session.kb1, 0x8F);
        assert_eq!(session.kb2, 0x8F);
        let dtcs = client.read_dtcs().unwrap();
        assert_eq!(dtcs.len(), brand.dtcs.len());
        assert_eq!(client.read_data(0x2001).unwrap(), vec![0x0C, 0x30]);
        client.clear_dtcs().unwrap();
        assert!(client.read_dtcs().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn elm_kwp_link_no_data_maps_to_timeout() {
        let brand = by_id("renault").unwrap();
        let stream = spawn_fake_elm(brand, true);
        let mut link = ElmKwpLink::new(stream);
        link.init().unwrap();
        let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
        match client.start_communication() {
            Err(Error::Timeout) => {}
            other => panic!("expected Timeout, got {other:?}"),
        }
    }

    #[cfg(unix)]
    struct PtyPair {
        master: serialport::TTYPort,
        _slave: serialport::TTYPort,
        path: String,
    }

    #[cfg(unix)]
    fn pty_pair() -> Option<PtyPair> {
        use serialport::SerialPort as _;
        let (master, slave) = serialport::TTYPort::pair().ok()?;
        let path = slave.name()?;
        Some(PtyPair {
            master,
            _slave: slave,
            path,
        })
    }

    #[cfg(unix)]
    fn pty_write_all(port: &mut serialport::TTYPort, bytes: &[u8]) {
        use std::io::Write as _;
        port.write_all(bytes).expect("PTY write");
        port.flush().expect("PTY flush");
    }

    #[cfg(unix)]
    fn pty_read_exact(port: &mut serialport::TTYPort, buf: &mut [u8]) {
        use std::io::Read as _;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut filled = 0;
        while filled < buf.len() {
            match port.read(&mut buf[filled..]) {
                Ok(0) => panic!("PTY EOF at byte {filled}/{}", buf.len()),
                Ok(n) => filled += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "PTY read timed out at byte {filled}/{}",
                        buf.len()
                    );
                }
                Err(e) => panic!("PTY read failed: {e}"),
            }
        }
    }

    #[cfg(unix)]
    fn pty_read_frame(port: &mut serialport::TTYPort) -> Vec<u8> {
        let mut fmt = [0u8; 1];
        pty_read_exact(port, &mut fmt);
        assert_eq!(
            fmt[0] & 0xC0,
            0x80,
            "unexpected KWP fmt byte 0x{:02X}",
            fmt[0]
        );
        let mut payload_len = (fmt[0] & 0x3F) as usize;
        let mut frame = vec![fmt[0]];
        if payload_len == 0 {
            let mut len = [0u8; 1];
            pty_read_exact(port, &mut len);
            frame.push(len[0]);
            payload_len = len[0] as usize;
        }
        let mut rest = vec![0u8; 2 + payload_len + 1];
        pty_read_exact(port, &mut rest);
        frame.extend_from_slice(&rest);
        frame
    }

    /// Clock whose every sleep advances simulated time by a fixed step that is
    /// deliberately outside the strict 25 ms ± 1 ms fast-init window (30 ms),
    /// modelling real OS sleep/scheduling jitter deterministically.
    #[cfg(unix)]
    struct JitterClock {
        now: Duration,
        step: Duration,
    }

    #[cfg(unix)]
    impl JitterClock {
        fn new(step_ms: u64) -> Self {
            Self {
                now: Duration::ZERO,
                step: Duration::from_millis(step_ms),
            }
        }
    }

    #[cfg(unix)]
    impl KLineClock for JitterClock {
        fn now(&self) -> Duration {
            self.now
        }

        fn sleep(&mut self, _duration: Duration) {
            self.now += self.step;
        }
    }

    #[cfg(unix)]
    #[test]
    fn serial_kwp_link_fast_init_and_services_over_pty() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;

            // StartCommunication arrives after the 25 ms low / 25 ms high
            // fast-init pulse.
            let frame = pty_read_frame(&mut master);
            let (target, source, payload) =
                decode_kwp_frame(&frame).expect("decode StartCommunication");
            assert_eq!(target, DEFAULT_ECU_ADDRESS);
            assert_eq!(source, TESTER_ADDRESS);
            assert_eq!(payload, vec![0x81]);
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0xC1, 0x04, 0x86]).unwrap();
            pty_write_all(&mut master, &response);

            // ReadDTC (0x18).
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode ReadDTC request");
            assert_eq!(payload, vec![0x18]);
            let response = encode_kwp_frame(
                TESTER_ADDRESS,
                DEFAULT_ECU_ADDRESS,
                &[0x58, 0x01, 0x01, 0x23, 0x2F],
            )
            .unwrap();
            pty_write_all(&mut master, &response);

            // ReadDataByLocalIdentifier (0x21 0x2001).
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode ReadData request");
            assert_eq!(payload, vec![0x21, 0x20, 0x01]);
            let response = encode_kwp_frame(
                TESTER_ADDRESS,
                DEFAULT_ECU_ADDRESS,
                &[0x61, 0x20, 0x01, 0x0C, 0x30],
            )
            .unwrap();
            pty_write_all(&mut master, &response);
            // Keep the PTY master open until the client has drained the final
            // response; dropping it early makes slave reads fail with EIO/EPIPE.
            let _ = done_rx.recv();
        });

        let mut link =
            SerialKwpLink::open_with_clock(&path, Duration::from_millis(800), SimClock::new())
                .expect("open serial KWP PTY link");
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let session = client
                .start_communication()
                .expect("StartCommunication over PTY");
            assert_eq!(
                session,
                KwpSession {
                    kb1: 0x04,
                    kb2: 0x86
                }
            );
            let dtcs = client.read_dtcs().expect("ReadDTC over PTY");
            assert_eq!(dtcs.len(), 1);
            assert_eq!(dtcs[0].code, dtc::decode_sae(0x01, 0x23));
            assert_eq!(dtcs[0].status, 0x2F);
            let data = client.read_data(0x2001).expect("ReadData over PTY");
            assert_eq!(data, vec![0x0C, 0x30]);
            // RealReadOnly gate stays enforced over the serial link.
            assert!(matches!(client.clear_dtcs(), Err(Error::Blocked(_))));
        }
        assert!(link.is_pulsed());
        done_tx.send(()).unwrap();
        server.join().expect("KWP PTY server thread");
    }

    #[test]
    fn kwp_real_mode_blocks_clear_but_allows_reads() {
        let brand = by_id("renault").unwrap();
        let mut link = KwpSimLink::new(brand);
        let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
        client.start_communication().unwrap();
        assert_eq!(client.read_dtcs().unwrap().len(), brand.dtcs.len());
        assert!(!client.read_data(0x2001).unwrap().is_empty());
        match client.clear_dtcs() {
            Err(Error::Blocked(_)) => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        // Nothing reached the ECU: DTCs are still there.
        assert_eq!(client.read_dtcs().unwrap().len(), brand.dtcs.len());
    }

    #[cfg(unix)]
    #[test]
    fn serial_kwp_link_strips_half_duplex_echo_over_pty() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP echo PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;

            // StartCommunication: half-duplex peer echoes the complete
            // request frame before the ECU answer.
            let frame = pty_read_frame(&mut master);
            let (target, source, payload) =
                decode_kwp_frame(&frame).expect("decode StartCommunication");
            assert_eq!(target, DEFAULT_ECU_ADDRESS);
            assert_eq!(source, TESTER_ADDRESS);
            assert_eq!(payload, vec![0x81]);
            pty_write_all(&mut master, &frame); // echo
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0xC1, 0x8F, 0x8F]).unwrap();
            pty_write_all(&mut master, &response);

            // ReadDTC (0x18) with echo.
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode ReadDTC");
            assert_eq!(payload, vec![0x18]);
            pty_write_all(&mut master, &frame); // echo
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x58, 0x01, 0x01, 0x23, 0x2F])
                    .unwrap();
            pty_write_all(&mut master, &response);

            // ReadData (0x21 0x2001) with echo.
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode ReadData");
            assert_eq!(payload, vec![0x21, 0x20, 0x01]);
            pty_write_all(&mut master, &frame); // echo
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x61, 0x20, 0x01, 0x0C, 0x30])
                    .unwrap();
            pty_write_all(&mut master, &response);
            let _ = done_rx.recv();
        });

        let mut link =
            SerialKwpLink::open_with_clock(&path, Duration::from_millis(800), SimClock::new())
                .expect("open serial KWP PTY link");
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let session = client
                .start_communication()
                .expect("echoed StartCommunication over PTY");
            assert_eq!(
                session,
                KwpSession {
                    kb1: 0x8F,
                    kb2: 0x8F
                }
            );
            let dtcs = client.read_dtcs().expect("echoed ReadDTC over PTY");
            assert_eq!(dtcs.len(), 1);
            assert_eq!(dtcs[0].code, dtc::decode_sae(0x01, 0x23));
            assert_eq!(dtcs[0].status, 0x2F);
            let data = client.read_data(0x2001).expect("echoed ReadData over PTY");
            assert_eq!(data, vec![0x0C, 0x30]);
            assert!(matches!(client.clear_dtcs(), Err(Error::Blocked(_))));
        }
        assert!(link.is_pulsed());
        done_tx.send(()).unwrap();
        server.join().expect("KWP echo PTY server thread");
    }

    #[cfg(unix)]
    #[test]
    fn serial_kwp_link_negative_echo_no_echo_and_checksum_corrupt_over_pty() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP failure PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;

            // Echoed negative StartCommunication response (NRC 0x11).
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode StartCommunication");
            assert_eq!(payload, vec![0x81]);
            pty_write_all(&mut master, &frame); // echo
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x7F, 0x81, 0x11]).unwrap();
            pty_write_all(&mut master, &response);

            // No-echo TesterPresent answered with a checksum-corrupt frame.
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode TesterPresent");
            assert_eq!(payload, vec![0x3E]);
            let mut response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x7E, 0x00]).unwrap();
            let last = response.len() - 1;
            response[last] ^= 0xFF;
            pty_write_all(&mut master, &response);

            // No-echo valid TesterPresent still works afterwards.
            let frame = pty_read_frame(&mut master);
            let (_, _, payload) = decode_kwp_frame(&frame).expect("decode TesterPresent");
            assert_eq!(payload, vec![0x3E]);
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0x7E, 0x00]).unwrap();
            pty_write_all(&mut master, &response);
            let _ = done_rx.recv();
        });

        let mut link =
            SerialKwpLink::open_with_clock(&path, Duration::from_millis(800), SimClock::new())
                .expect("open serial KWP PTY link");
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let err = client.start_communication().unwrap_err();
            assert_eq!(err, Error::Nrc { service: 0x81, code: 0x11 });
            let err = client.tester_present().unwrap_err();
            assert!(
                matches!(err, Error::Protocol(ref msg) if msg.contains("checksum")),
                "expected checksum protocol error, got {err:?}"
            );
            // No-echo path still succeeds after stripping an echoed request
            // and rejecting a corrupt response.
            client.tester_present().expect("no-echo TesterPresent over PTY");
        }
        assert!(link.is_pulsed());
        done_tx.send(()).unwrap();
        server.join().expect("KWP failure PTY server thread");
    }

    #[cfg(unix)]
    #[test]
    fn serial_kwp_default_non_strict_tolerates_jittered_clock_over_pty() {
        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP jitter PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;
            // StartCommunication still arrives after the jittered pulse and
            // the default (non-strict) link proceeds to write the request.
            let frame = pty_read_frame(&mut master);
            let (target, source, payload) =
                decode_kwp_frame(&frame).expect("decode StartCommunication");
            assert_eq!(target, DEFAULT_ECU_ADDRESS);
            assert_eq!(source, TESTER_ADDRESS);
            assert_eq!(payload, vec![0x81]);
            let response =
                encode_kwp_frame(TESTER_ADDRESS, DEFAULT_ECU_ADDRESS, &[0xC1, 0x04, 0x86]).unwrap();
            pty_write_all(&mut master, &response);
            let _ = done_rx.recv();
        });

        // 30 ms per sleep: measured low/high phases fail strict 25 ms ± 1 ms
        // validation, proving the default link does not enforce it.
        let mut link =
            SerialKwpLink::open_with_clock(&path, Duration::from_millis(800), JitterClock::new(30))
                .expect("open serial KWP PTY link");
        assert!(
            !link.strict_timing(),
            "default SerialKwpLink must be non-strict"
        );
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let session = client
                .start_communication()
                .expect("StartCommunication with default non-strict timing over PTY");
            assert_eq!(
                session,
                KwpSession {
                    kb1: 0x04,
                    kb2: 0x86
                }
            );
        }
        assert!(link.is_pulsed());
        done_tx.send(()).unwrap();
        server.join().expect("KWP jitter PTY server thread");
    }

    #[cfg(unix)]
    #[test]
    fn serial_kwp_strict_timing_opt_in_rejects_jittered_pulse_before_write() {
        use serialport::SerialPort as _;
        use std::io::Read as _;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP strict-timing PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            mut master,
            _slave,
            path,
        } = pty;
        let mut link =
            SerialKwpLink::open_with_clock(&path, Duration::from_millis(800), JitterClock::new(30))
                .expect("open serial KWP PTY link");
        link.set_strict_timing(true);
        assert!(link.strict_timing());

        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let err = client.start_communication().unwrap_err();
            assert!(
                matches!(err, Error::Protocol(ref msg) if msg.contains("fast-init timing")),
                "expected strict fast-init timing protocol error, got {err:?}"
            );
        }
        assert!(
            !link.is_pulsed(),
            "strict timing failure must not mark the link pulsed"
        );

        // The strict gate aborts inside fast_init_pulse, before any request
        // byte is written: the PTY peer must observe no StartCommunication
        // frame (only, at most, break/signal artifacts from the pulse itself).
        master.set_timeout(Duration::from_millis(250)).unwrap();
        let mut received = Vec::new();
        let mut buf = [0u8; 16];
        loop {
            match master.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => received.extend_from_slice(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    break
                }
                Err(e) => panic!("PTY master read after strict timing failure: {e}"),
            }
        }
        let request = encode_kwp_frame(DEFAULT_ECU_ADDRESS, TESTER_ADDRESS, &[0x81]).unwrap();
        assert!(
            !received.windows(request.len()).any(|w| w == request.as_slice()),
            "StartCommunication frame must not be written after strict timing rejection: {received:02X?}"
        );
    }
}
