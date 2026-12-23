//! In-memory virtual vehicle for simulator-first development.
//! Answers UDS over ISO-TP on the brand's ECU IDs, including sessions,
//! SecurityAccess seed/key, writable coding DID and RoutineControl.
//! Multi-frame requests and real timing arrive with SocketCAN (Faz 2).

use crate::brands::{BrandProfile, EcuProfile};
use crate::isotp::{decode_single_frame, encode_flow_control, encode_frames, Reassembler};
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;

pub const SESSION_DEFAULT: u8 = 0x01;
pub const SESSION_EXTENDED: u8 = 0x03;

/// Simulated writable DID ("coding" block). Read via 0x22, written via 0x2E.
pub const WRITABLE_CODING_DID: u16 = 0xF199;
pub const DEFAULT_CODING: [u8; 4] = [0x00, 0x00, 0x00, 0x00];

/// Fixed seed used by the simulator's SecurityAccess level 1.
pub const SIM_SEED: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

pub const ROUTINE_OIL_RESET: u16 = 0xFF00;
pub const ROUTINE_DPF_REGEN: u16 = 0xFF01;
pub const ROUTINE_EPB_RETRACT: u16 = 0xFF02;

pub static ROUTINES: &[(u16, &str)] = &[
    (ROUTINE_OIL_RESET, "Oil service reset"),
    (ROUTINE_DPF_REGEN, "DPF regeneration"),
    (ROUTINE_EPB_RETRACT, "EPB retract"),
];

pub fn routine_name(id: u16) -> Option<&'static str> {
    ROUTINES.iter().find(|(rid, _)| *rid == id).map(|(_, name)| *name)
}

/// Simulator key derivation for SecurityAccess level 1 (seed -> key).
pub fn sim_key_for_seed(seed: &[u8]) -> Vec<u8> {
    const MASK: [u8; 4] = [0xA5, 0x5A, 0xA5, 0x5A];
    seed.iter().enumerate().map(|(i, b)| b ^ MASK[i % 4]).collect()
}

fn nrc(sid: u8, code: u8) -> Vec<u8> {
    vec![0x7F, sid, code]
}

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
        other => {
            return Err(Error::Protocol(format!(
                "bad DTC prefix {}",
                other as char
            )))
        }
    };
    let digit = |c: u8| -> Result<u8> {
        c.checked_sub(b'0')
            .filter(|d| *d <= 9)
            .ok_or_else(|| {
                Error::Protocol(format!("bad DTC digit {}", c as char))
            })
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
    pub session: u8,
    pub unlocked: bool,
    pub seed_outstanding: bool,
    /// Current value of [`WRITABLE_CODING_DID`].
    pub coding: Vec<u8>,
    /// Routine id -> status (0 idle, 1 running, 2 completed).
    pub routines: Vec<(u16, u8)>,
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
        }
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

fn handle_uds(ecu: &mut SimEcu, brand: &BrandProfile, payload: &[u8]) -> Result<Vec<u8>> {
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
        0x22 => {
            if payload.len() < 3 {
                nrc(0x22, 0x13)
            } else {
                let did = u16::from_be_bytes([payload[1], payload[2]]);
                match did {
                    0xF190 => {
                        let mut r = vec![0x62, 0xF1, 0x90];
                        r.extend_from_slice(brand.vin.as_bytes());
                        r
                    }
                    WRITABLE_CODING_DID => {
                        let mut r = vec![0x62, payload[1], payload[2]];
                        r.extend_from_slice(&ecu.coding);
                        r
                    }
                    _ => nrc(0x22, 0x31),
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
                    nrc(0x31, 0x31)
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
            let mut r = vec![0x59, 0x02, 0xFF];
            if !ecu.dtcs_cleared {
                for (code, _) in brand.dtcs {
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
        _ => nrc(sid, 0x11), // serviceNotSupported
    };
    Ok(resp)
}

pub struct MockTransport {
    brand: &'static BrandProfile,
    ecus: Vec<SimEcu>,
    inbox: VecDeque<Frame>,
    /// In-progress multi-frame request: (ECU index, reassembler).
    rx_request: Option<(usize, Reassembler)>,
}

impl MockTransport {
    pub fn new(brand: &'static BrandProfile) -> Self {
        MockTransport {
            brand,
            ecus: brand.ecus.iter().map(SimEcu::new).collect(),
            inbox: VecDeque::new(),
            rx_request: None,
        }
    }

    pub fn brand(&self) -> &'static BrandProfile {
        self.brand
    }

    fn respond(&mut self, idx: usize, payload: &[u8]) -> Result<Vec<Frame>> {
        let (response_id, response) = {
            let ecu = &mut self.ecus[idx];
            (ecu.profile.response_id, handle_uds(ecu, self.brand, payload)?)
        };
        Ok(encode_frames(&response)?
            .into_iter()
            .map(|data| Frame::standard(response_id, data))
            .collect())
    }

    fn handle(&mut self, frame: &Frame) -> Result<Vec<Frame>> {
        let Some(idx) = self.ecus.iter().position(|e| e.profile.request_id == frame.id) else {
            return Ok(Vec::new());
        };
        let Some(first) = frame.data.first().copied() else {
            return Ok(Vec::new());
        };
        match first >> 4 {
            // Single frame request.
            0 => {
                let payload = decode_single_frame(&frame.data)?;
                if payload.is_empty() {
                    return Ok(Vec::new());
                }
                self.respond(idx, &payload)
            }
            // First frame of a multi-frame request: reply with Flow Control (CTS).
            1 => {
                let mut reassembler = Reassembler::new();
                match reassembler.push(&frame.data)? {
                    Some(payload) => {
                        self.rx_request = None;
                        self.respond(idx, &payload)
                    }
                    None => {
                        self.rx_request = Some((idx, reassembler));
                        let response_id = self.ecus[idx].profile.response_id;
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
                    Some(payload) => self.respond(idx, &payload),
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
