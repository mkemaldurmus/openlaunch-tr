//! Synchronous UDS client over ISO-TP (single- and multi-frame requests,
//! 11-bit and 29-bit CAN ids). The SafetyMode gate runs before anything is
//! put on the bus, so real-vehicle read-only is enforced even if a caller
//! asks for a write.

use crate::brands::BrandProfile;
use crate::dtc;
use crate::isotp::{decode_flow_control, encode_frames, FlowControl, Reassembler};
use crate::transport::{Error, Frame, Result, SafetyMode, Transport};

pub struct UdsClient<'a, T: Transport> {
    transport: &'a mut T,
    mode: SafetyMode,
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
        UdsClient { transport, mode }
    }

    pub fn mode(&self) -> SafetyMode {
        self.mode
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
    pub fn request_with_id(&mut self, request_id: u32, payload: &[u8]) -> Result<(u32, Vec<u8>)> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty UDS request".into()));
        }
        if request_id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "CAN id 0x{request_id:X} out of range"
            )));
        }
        let sid = payload[0];
        if !self.mode.allows(sid) {
            return Err(Error::Blocked(format!(
                "service 0x{sid:02X} is blocked in {:?} mode (read-only: UDS 0x19/0x22/0x3E and OBD modes 01/02/03/06/07/09/0A allowed)",
                self.mode
            )));
        }
        let frames = encode_frames(payload)?;
        if frames.len() == 1 {
            self.transport.send(&Frame::for_id(request_id, frames[0].clone()))?;
        } else {
            // First frame, then wait for Flow Control before sending CFs.
            self.transport.send(&Frame::for_id(request_id, frames[0].clone()))?;
            let mut fc = self.wait_flow_control()?;
            let mut sent_in_block: u16 = 0;
            for cf in &frames[1..] {
                if fc.block_size > 0 && sent_in_block == fc.block_size as u16 {
                    fc = self.wait_flow_control()?;
                    sent_in_block = 0;
                }
                self.transport.send(&Frame::for_id(request_id, cf.clone()))?;
                sent_in_block += 1;
            }
        }
        // Reassemble SF/FF/CF until one full message arrives.
        let mut reassembler = Reassembler::new();
        for _ in 0..1024 {
            let resp = self.transport.recv()?.ok_or(Error::Timeout)?;
            if let Some(data) = reassembler.push(&resp.data)? {
                if data.first() == Some(&0x7F) {
                    let nrc = data.get(2).copied().unwrap_or(0);
                    return Err(Error::Nrc { service: sid, code: nrc });
                }
                return Ok((resp.id, data));
            }
        }
        Err(Error::Timeout)
    }

    /// Wait for a Flow Control frame with CTS status; WAIT loops, OVERFLOW
    /// is an error.
    fn wait_flow_control(&mut self) -> Result<FlowControl> {
        for _ in 0..16 {
            let frame = self.transport.recv()?.ok_or(Error::Timeout)?;
            let fc = decode_flow_control(&frame.data)?;
            match fc.status {
                0 => return Ok(fc),
                1 => continue,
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

    /// ReadDataByIdentifier (0x22). Returns the raw data record.
    pub fn read_did(&mut self, request_id: u32, did: u16) -> Result<Vec<u8>> {
        let [hi, lo] = did.to_be_bytes();
        let data = self.request(request_id, &[0x22, hi, lo])?;
        if data.len() < 3 || data[0] != 0x62 || data[1] != hi || data[2] != lo {
            return Err(Error::Protocol(format!(
                "unexpected read DID response for 0x{did:04X}"
            )));
        }
        Ok(data[3..].to_vec())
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
        let data = self.request(request_id, &[0x27, level])?;
        if data.len() < 2 || data[0] != 0x67 || data[1] != level {
            return Err(Error::Protocol("unexpected seed response".into()));
        }
        let key = derive_key(&data[2..]);
        let mut payload = vec![0x27, level + 1];
        payload.extend_from_slice(&key);
        let data = self.request(request_id, &payload)?;
        if data.len() < 2 || data[0] != 0x67 || data[1] != level + 1 {
            return Err(Error::Protocol("unexpected security access response".into()));
        }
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

    /// Read DTCs (0x19 0x02) with their status bytes (ISO 14229 layout:
    /// 4 bytes per DTC = 3-byte DTC + status byte).
    pub fn read_dtc_records(&mut self, request_id: u32) -> Result<Vec<DtcRecord>> {
        let data = self.request(request_id, &[0x19, 0x02, 0xFF])?;
        if data.len() < 3 || data[0] != 0x59 || data[1] != 0x02 {
            return Err(Error::Protocol("unexpected DTC response".into()));
        }
        let mut out = Vec::new();
        for chunk in data[3..].chunks_exact(4) {
            let code = dtc::decode_uds(&chunk[..3])?;
            out.push(DtcRecord {
                code,
                status: chunk[3],
                failure_type: chunk[2],
            });
        }
        Ok(out)
    }

    /// Read DTCs (0x19 0x02). Returns 5-char codes like "P0301".
    pub fn read_dtcs(&mut self, request_id: u32) -> Result<Vec<String>> {
        Ok(self
            .read_dtc_records(request_id)?
            .into_iter()
            .map(|r| r.code)
            .collect())
    }

    /// Clear DTCs (0x14). Blocked in RealReadOnly mode by the core gate.
    pub fn clear_dtcs(&mut self, request_id: u32) -> Result<()> {
        self.request(request_id, &[0x14, 0xFF, 0xFF, 0xFF])?;
        Ok(())
    }
}

/// One UDS DTC record returned by ReadDTCInformation (0x19 0x02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcRecord {
    pub code: String,
    pub status: u8,
    pub failure_type: u8,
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
            .security_access(req, 0x01, |seed| sim_key_for_seed(seed))
            .unwrap();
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
        assert_eq!(found, vec![SweptEcu { request_id: 0x7E0, response_id: 0x7E8 }]);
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
            .security_access(req, 0x01, |seed| sim_key_for_seed(seed))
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
        assert_eq!(ids, vec![(0x720, 0x728), (0x760, 0x768), (0x7E0, 0x7E8)]);
    }

    #[test]
    fn sim_sweep_finds_300_range_brand_ecus() {
        let brand = by_id("bmw").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let found = sweep(&mut client, STANDARD_SWEEP_RANGES).unwrap();
        let ids: Vec<(u32, u32)> = found.iter().map(|e| (e.request_id, e.response_id)).collect();
        assert_eq!(ids, vec![(0x300, 0x308), (0x330, 0x338), (0x360, 0x368)]);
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
            assert_eq!(dids, vec![0xF190, WRITABLE_CODING_DID]);
            assert_eq!(found[0].1, brand.vin.as_bytes());
            assert_eq!(found[1].1, vec![0x00, 0x00, 0x00, 0x00]);
        }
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
}
