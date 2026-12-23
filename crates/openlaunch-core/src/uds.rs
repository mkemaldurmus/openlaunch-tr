//! Synchronous UDS client over ISO-TP single frames (base skeleton).
//! The SafetyMode gate runs before anything is put on the bus, so
//! real-vehicle read-only is enforced even if a caller asks for a write.

use crate::brands::BrandProfile;
use crate::isotp::{encode_single_frame, Reassembler};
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

impl<'a, T: Transport> UdsClient<'a, T> {
    pub fn new(transport: &'a mut T, mode: SafetyMode) -> Self {
        UdsClient { transport, mode }
    }

    pub fn mode(&self) -> SafetyMode {
        self.mode
    }

    /// Send one UDS request (single-frame ISO-TP) and return the response
    /// payload. NRCs (0x7F) become Protocol errors carrying the NRC code.
    pub fn request(&mut self, request_id: u32, payload: &[u8]) -> Result<Vec<u8>> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty UDS request".into()));
        }
        let sid = payload[0];
        if !self.mode.allows(sid) {
            return Err(Error::Blocked(format!(
                "service 0x{sid:02X} is write-class and blocked in {:?} mode",
                self.mode
            )));
        }
        let frame = Frame::standard(request_id, encode_single_frame(payload)?);
        self.transport.send(&frame)?;
        // Reassemble SF/FF/CF until one full message arrives.
        let mut reassembler = Reassembler::new();
        for _ in 0..64 {
            let resp = self.transport.recv()?.ok_or(Error::Timeout)?;
            if let Some(data) = reassembler.push(&resp.data)? {
                if data.first() == Some(&0x7F) {
                    let nrc = data.get(2).copied().unwrap_or(0);
                    return Err(Error::Protocol(format!(
                        "NRC 0x{nrc:02X} for service 0x{sid:02X}"
                    )));
                }
                return Ok(data);
            }
        }
        Err(Error::Timeout)
    }

    /// Read VIN (DID 0xF190).
    pub fn read_vin(&mut self, request_id: u32) -> Result<String> {
        let data = self.request(request_id, &[0x22, 0xF1, 0x90])?;
        if data.len() < 3 || data[0] != 0x62 || data[1] != 0xF1 || data[2] != 0x90 {
            return Err(Error::Protocol("unexpected VIN response".into()));
        }
        let vin = String::from_utf8_lossy(&data[3..]).trim_matches('\0').to_string();
        Ok(vin)
    }

    /// Read DTCs (0x19 0x02). Returns 5-char codes like "P0301".
    /// Sim-only DTC byte layout; real encoding lands with SocketCAN work.
    pub fn read_dtcs(&mut self, request_id: u32) -> Result<Vec<String>> {
        let data = self.request(request_id, &[0x19, 0x02, 0xFF])?;
        if data.len() < 3 || data[0] != 0x59 || data[1] != 0x02 {
            return Err(Error::Protocol("unexpected DTC response".into()));
        }
        let mut out = Vec::new();
        for chunk in data[3..].chunks_exact(4) {
            out.push(decode_dtc(&chunk[..3])?);
        }
        Ok(out)
    }

    /// Clear DTCs (0x14). Blocked in RealReadOnly mode by the core gate.
    pub fn clear_dtcs(&mut self, request_id: u32) -> Result<()> {
        self.request(request_id, &[0x14, 0xFF, 0xFF, 0xFF])?;
        Ok(())
    }
}

fn decode_dtc(b: &[u8]) -> Result<String> {
    if b.len() != 3 {
        return Err(Error::Protocol("bad DTC record length".into()));
    }
    let prefix = match b[0] >> 6 {
        0 => 'P',
        1 => 'C',
        2 => 'B',
        _ => 'U',
    };
    Ok(format!(
        "{prefix}{}{}{}{}",
        b[0] & 0x3F,
        b[1] >> 4,
        b[1] & 0x0F,
        b[2] >> 4
    ))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;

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
}
