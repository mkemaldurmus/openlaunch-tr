//! In-memory virtual vehicle for simulator-first development.
//! Answers UDS over ISO-TP single frames on the brand's ECU IDs.
//! Multi-frame requests and real timing arrive with SocketCAN (Faz 2).

use crate::brands::{BrandProfile, EcuProfile};
use crate::isotp::{decode_single_frame, encode_frames};
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;

fn encode_dtc(code: &str) -> Result<[u8; 3]> {
    let b = code.as_bytes();
    if b.len() != 5 {
        return Err(Error::Protocol(format!("bad DTC code {code}")));
    }
    let kind: u8 = match b[0] {
        b'P' => 0,
        b'C' => 1,
        b'B' => 2,
        b'U' => 3,
        other => return Err(Error::Protocol(format!("bad DTC prefix {}", other as char))),
    };
    let digit = |c: u8| -> Result<u8> {
        c.checked_sub(b'0')
            .filter(|d| *d <= 9)
            .ok_or_else(|| Error::Protocol(format!("bad DTC digit {}", c as char)))
    };
    let d0 = digit(b[1])?;
    let d1 = digit(b[2])?;
    let d2 = digit(b[3])?;
    let d3 = digit(b[4])?;
    Ok([(kind << 6) | d0, (d1 << 4) | d2, d3 << 4])
}

pub struct SimEcu {
    pub profile: &'static EcuProfile,
    pub dtcs_cleared: bool,
}

pub struct MockTransport {
    brand: &'static BrandProfile,
    ecus: Vec<SimEcu>,
    inbox: VecDeque<Frame>,
}

impl MockTransport {
    pub fn new(brand: &'static BrandProfile) -> Self {
        MockTransport {
            brand,
            ecus: brand
                .ecus
                .iter()
                .map(|profile| SimEcu { profile, dtcs_cleared: false })
                .collect(),
            inbox: VecDeque::new(),
        }
    }

    pub fn brand(&self) -> &'static BrandProfile {
        self.brand
    }

    fn handle(&mut self, frame: &Frame) -> Result<Vec<Frame>> {
        let Some(idx) = self.ecus.iter().position(|e| e.profile.request_id == frame.id) else {
            return Ok(Vec::new());
        };
        let payload = decode_single_frame(&frame.data)?;
        if payload.is_empty() {
            return Ok(Vec::new());
        }
        let (response_id, response) = {
            let ecu = &mut self.ecus[idx];
            let resp: Vec<u8> = match payload[0] {
                0x10 if payload.len() >= 2 => vec![0x50, payload[1]],
                0x22 if payload.len() >= 3 && payload[1] == 0xF1 && payload[2] == 0x90 => {
                    let mut r = vec![0x62, 0xF1, 0x90];
                    r.extend_from_slice(self.brand.vin.as_bytes());
                    r
                }
                0x22 => vec![0x7F, 0x22, 0x31], // requestOutOfRange
                0x19 => {
                    let mut r = vec![0x59, 0x02, 0xFF];
                    if !ecu.dtcs_cleared {
                        for (code, _) in self.brand.dtcs {
                            r.extend_from_slice(&encode_dtc(code)?);
                            r.push(0x08); // stored DTC status
                        }
                    }
                    r
                }
                0x14 => {
                    ecu.dtcs_cleared = true;
                    vec![0x54]
                }
                sid => vec![0x7F, sid, 0x11], // serviceNotSupported
            };
            (ecu.profile.response_id, resp)
        };
        Ok(encode_frames(&response)?
            .into_iter()
            .map(|data| Frame::standard(response_id, data))
            .collect())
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
