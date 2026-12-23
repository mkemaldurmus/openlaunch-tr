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
//! The client talks to a byte-oriented [`KwpLink`] (simulator-first; a
//! real K-line/ELM adapter plugs in behind the same trait later). The
//! [`SafetyMode`] gate is KWP-specific: real mode allows
//! StartCommunication/ReadDTC/ReadData/TesterPresent and blocks writes.

use crate::brands::BrandProfile;
use crate::dtc;
use crate::sim::sim_signal_raw;
use crate::transport::{Error, Result, SafetyMode};
use std::collections::VecDeque;

/// Tester (client) logical address, conventional KWP tester address.
pub const TESTER_ADDRESS: u8 = 0xF1;
/// Default ECU logical address used by the simulator.
pub const DEFAULT_ECU_ADDRESS: u8 = 0x33;

/// Whether a KWP service may run under `mode`
/// (read-class services stay available in real-vehicle read-only mode).
pub fn kwp_allows(mode: SafetyMode, sid: u8) -> bool {
    match mode {
        SafetyMode::Simulation => true,
        SafetyMode::RealReadOnly => matches!(sid, 0x10 | 0x18 | 0x21 | 0x3E),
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

/// Byte-stream link underneath the KWP client (K-line, ELM, simulator...).
pub trait KwpLink {
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<()>;
    fn recv_bytes(&mut self) -> Result<Vec<u8>>;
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
        }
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
                "KWP service 0x{sid:02X} is blocked in {:?} mode (read-only: 0x10/0x18/0x21/0x3E allowed)",
                self.mode
            )));
        }
        let frame = encode_kwp_frame(self.ecu, self.tester, payload)?;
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

    /// StartCommunication (`0x10 0x81`): returns the ECU keyword bytes.
    pub fn start_communication(&mut self) -> Result<KwpSession> {
        let response = self.request(&[0x10, 0x81])?;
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
        for record in response[2..].chunks_exact(3) {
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

    /// Clear DTCs (`0x14`). Blocked in RealReadOnly mode by the KWP gate.
    pub fn clear_dtcs(&mut self) -> Result<()> {
        self.request(&[0x14, 0xFF, 0xFF, 0xFF])?;
        Ok(())
    }

    /// TesterPresent (`0x3E 0x00`).
    pub fn tester_present(&mut self) -> Result<()> {
        self.request(&[0x3E, 0x00])?;
        Ok(())
    }
}

/// In-memory KWP2000 ECU simulator (single ECU at [`DEFAULT_ECU_ADDRESS`]).
pub struct KwpSimLink {
    brand: &'static BrandProfile,
    started: bool,
    dtcs_cleared: bool,
    tick: u32,
    inbox: VecDeque<Vec<u8>>,
}

impl KwpSimLink {
    pub fn new(brand: &'static BrandProfile) -> Self {
        KwpSimLink {
            brand,
            started: false,
            dtcs_cleared: false,
            tick: 0,
            inbox: VecDeque::new(),
        }
    }

    pub fn brand(&self) -> &'static BrandProfile {
        self.brand
    }
}

impl KwpSimLink {
    fn handle(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let sid = payload[0];
        if sid != 0x10 && !self.started {
            return Ok(vec![0x7F, sid, 0x7F]);
        }
        Ok(match sid {
            0x10 => {
                self.started = true;
                vec![0x50, 0x81, 0x8F, 0x00, 0x00]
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
                self.dtcs_cleared = true;
                vec![0x54]
            }
            0x3E => vec![0x7E, payload.get(1).copied().unwrap_or(0)],
            _ => vec![0x7F, sid, 0x11],
        })
    }
}

impl KwpLink for KwpSimLink {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;

    #[test]
    fn frame_roundtrip_short_long_and_checksum() {
        let frame = encode_kwp_frame(0x33, 0xF1, &[0x10, 0x81]).unwrap();
        // Fmt=0x82 (len 2), target, source, payload, checksum.
        assert_eq!(frame[0], 0x82);
        assert_eq!(frame[1], 0x33);
        assert_eq!(frame[2], 0xF1);
        let expect_cs: u8 = frame[..frame.len() - 1].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        assert_eq!(*frame.last().unwrap(), expect_cs);
        let (tgt, src, payload) = decode_kwp_frame(&frame).unwrap();
        assert_eq!((tgt, src), (0x33, 0xF1));
        assert_eq!(payload, vec![0x10, 0x81]);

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
        for sid in [0x10, 0x18, 0x21, 0x3E] {
            assert!(kwp_allows(SafetyMode::RealReadOnly, sid), "0x{sid:02X}");
        }
        for sid in [0x14, 0x2E, 0x31, 0x27] {
            assert!(!kwp_allows(SafetyMode::RealReadOnly, sid), "0x{sid:02X}");
            assert!(kwp_allows(SafetyMode::Simulation, sid));
        }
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
        assert_eq!(session.kb1, 0x81);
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
}
