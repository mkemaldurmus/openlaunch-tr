use crate::transport::{Error, Result};

const MAX_SINGLE: usize = 7;

/// Encode a payload as an ISO-TP (ISO 15765-2) single frame, classical CAN.
pub fn encode_single_frame(data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty() {
        return Err(Error::Protocol("empty payload".into()));
    }
    if data.len() > MAX_SINGLE {
        return Err(Error::Protocol(format!(
            "payload {} bytes exceeds single-frame max {MAX_SINGLE}",
            data.len()
        )));
    }
    let mut out = Vec::with_capacity(data.len() + 1);
    out.push(data.len() as u8);
    out.extend_from_slice(data);
    Ok(out)
}

/// Segment a payload into ISO-TP frames (SF, or FF + CFs), classical CAN.
pub fn encode_frames(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    if data.len() <= MAX_SINGLE {
        return Ok(vec![encode_single_frame(data)?]);
    }
    if data.len() > 0xFFF {
        return Err(Error::Protocol(format!(
            "payload {} bytes exceeds multi-frame max 4095",
            data.len()
        )));
    }
    let len = data.len();
    let mut frames = Vec::new();
    let mut first = vec![0x10 | ((len >> 8) as u8 & 0x0F), (len & 0xFF) as u8];
    first.extend_from_slice(&data[..6]);
    frames.push(first);
    let mut seq: u8 = 1;
    for chunk in data[6..].chunks(7) {
        let mut cf = vec![0x20 | (seq & 0x0F)];
        cf.extend_from_slice(chunk);
        frames.push(cf);
        seq = (seq + 1) & 0x0F;
    }
    Ok(frames)
}

/// Segment a payload into ISO-TP frames for CAN FD (64-byte frames):
/// single frames use the escape form `[0x00][len][data]` (len <= 62),
/// multi-frame uses 62/63-byte first/consecutive frames and the 32-bit
/// length escape for payloads over 4095 bytes.
pub fn encode_frames_fd(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    if data.is_empty() {
        return Err(Error::Protocol("empty payload".into()));
    }
    if data.len() <= 62 {
        let mut out = Vec::with_capacity(data.len() + 2);
        out.push(0x00);
        out.push(data.len() as u8);
        out.extend_from_slice(data);
        return Ok(vec![out]);
    }
    let mut frames = Vec::new();
    let mut seq: u8 = 1;
    let rest_start;
    if data.len() <= 0xFFF {
        let len = data.len();
        let mut first = vec![0x10 | ((len >> 8) as u8 & 0x0F), (len & 0xFF) as u8];
        first.extend_from_slice(&data[..62]);
        frames.push(first);
        rest_start = 62;
    } else {
        let mut first = vec![0x10, 0x00];
        first.extend_from_slice(&(data.len() as u32).to_be_bytes());
        first.extend_from_slice(&data[..58]);
        frames.push(first);
        rest_start = 58;
    }
    for chunk in data[rest_start..].chunks(63) {
        let mut cf = vec![0x20 | (seq & 0x0F)];
        cf.extend_from_slice(chunk);
        frames.push(cf);
        seq = (seq + 1) & 0x0F;
    }
    Ok(frames)
}

/// Decode an ISO-TP single frame back to its payload (classical or the
/// CAN FD escape form `[0x00][len][data]`).
pub fn decode_single_frame(payload: &[u8]) -> Result<Vec<u8>> {
    if payload.is_empty() {
        return Err(Error::Protocol("empty frame".into()));
    }
    if payload[0] >> 4 != 0 {
        return Err(Error::Protocol("not a single frame".into()));
    }
    if payload[0] == 0x00 {
        // CAN FD escape: length byte follows.
        if payload.len() < 2 {
            return Err(Error::Protocol("truncated FD single frame".into()));
        }
        let len = payload[1] as usize;
        if len == 0 || len > payload.len() - 2 {
            return Err(Error::Protocol("truncated FD single frame".into()));
        }
        return Ok(payload[2..2 + len].to_vec());
    }
    let len = (payload[0] & 0x0F) as usize;
    if len == 0 || len > payload.len() - 1 {
        return Err(Error::Protocol("truncated single frame".into()));
    }
    Ok(payload[1..1 + len].to_vec())
}

/// ISO-TP Flow Control frame fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowControl {
    /// 0 = continue to send (CTS), 1 = wait, 2 = overflow.
    pub status: u8,
    /// Block size: 0 = send all remaining CFs without another FC.
    pub block_size: u8,
    /// Separation time minimum (ignored by the in-memory simulator).
    pub st_min: u8,
}

/// Encode a Flow Control frame payload (`30 | status`, block size, STmin).
pub fn encode_flow_control(status: u8, block_size: u8, st_min: u8) -> Vec<u8> {
    vec![0x30 | (status & 0x0F), block_size, st_min]
}

/// Decode a Flow Control frame payload.
pub fn decode_flow_control(payload: &[u8]) -> Result<FlowControl> {
    if payload.len() < 3 || payload[0] >> 4 != 3 {
        return Err(Error::Protocol("not a flow control frame".into()));
    }
    Ok(FlowControl {
        status: payload[0] & 0x0F,
        block_size: payload[1],
        st_min: payload[2],
    })
}

/// Minimal ISO-TP reassembler for SF/FF/CF (receiver side).
/// Flow-control frames are not produced here; they belong to transports.
#[derive(Default)]
pub struct Reassembler {
    total: Option<usize>,
    buf: Vec<u8>,
    next_seq: u8,
}

impl Reassembler {
    pub fn new() -> Self {
        Self::default()
    }

    fn reset(&mut self) {
        self.total = None;
        self.buf.clear();
        self.next_seq = 0;
    }

    /// Feed one CAN payload; returns the assembled message when complete.
    pub fn push(&mut self, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        if payload.is_empty() {
            return Err(Error::Protocol("empty frame".into()));
        }
        match payload[0] >> 4 {
            0 => {
                let msg = decode_single_frame(payload)?;
                self.reset();
                Ok(Some(msg))
            }
            1 => {
                if payload.len() < 2 {
                    return Err(Error::Protocol("truncated first frame".into()));
                }
                let total16 = (((payload[0] & 0x0F) as usize) << 8) | payload[1] as usize;
                let (total, data_start) = if total16 == 0 {
                    // CAN FD escape: 32-bit length follows the header.
                    if payload.len() < 6 {
                        return Err(Error::Protocol(
                            "truncated FD first frame length escape".into(),
                        ));
                    }
                    let total =
                        u32::from_be_bytes([payload[2], payload[3], payload[4], payload[5]])
                            as usize;
                    (total, 6)
                } else {
                    (total16, 2)
                };
                if total == 0 {
                    return Err(Error::Protocol("zero-length multi-frame".into()));
                }
                self.total = Some(total);
                self.buf = payload[data_start..].to_vec();
                self.next_seq = 1;
                Ok(self.finish_if_complete())
            }
            2 => {
                let seq = payload[0] & 0x0F;
                if self.total.is_none() {
                    return Err(Error::Protocol("consecutive frame without first frame".into()));
                }
                if seq != self.next_seq {
                    return Err(Error::Protocol(format!(
                        "sequence mismatch: got {seq}, expected {}",
                        self.next_seq
                    )));
                }
                self.buf.extend_from_slice(&payload[1..]);
                self.next_seq = (self.next_seq + 1) & 0x0F;
                Ok(self.finish_if_complete())
            }
            other => Err(Error::Protocol(format!(
                "unsupported PCI type {other:#x} on receive path"
            ))),
        }
    }

    fn finish_if_complete(&mut self) -> Option<Vec<u8>> {
        let total = self.total?;
        if self.buf.len() >= total {
            let mut out = std::mem::take(&mut self.buf);
            out.truncate(total);
            self.reset();
            Some(out)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_frame_roundtrip() {
        let frame = encode_single_frame(&[0x22, 0xF1, 0x90]).unwrap();
        assert_eq!(frame, vec![0x03, 0x22, 0xF1, 0x90]);
        assert_eq!(decode_single_frame(&frame).unwrap(), vec![0x22, 0xF1, 0x90]);
    }

    #[test]
    fn single_frame_rejects_oversize() {
        assert!(encode_single_frame(&[0u8; 8]).is_err());
    }

    #[test]
    fn multi_frame_reassembly() {
        let mut r = Reassembler::new();
        // 10-byte payload: FF(6) + CF(4)
        assert_eq!(r.push(&[0x10, 0x0A, 1, 2, 3, 4, 5, 6]).unwrap(), None);
        let done = r.push(&[0x21, 7, 8, 9, 10]).unwrap().unwrap();
        assert_eq!(done, (1..=10).collect::<Vec<u8>>());
    }

    #[test]
    fn multi_frame_rejects_bad_sequence() {
        let mut r = Reassembler::new();
        r.push(&[0x10, 0x0A, 1, 2, 3, 4, 5, 6]).unwrap();
        assert!(r.push(&[0x22, 7]).is_err());
    }

    #[test]
    fn fd_single_frame_escape_roundtrip() {
        let data = vec![0x55u8; 62];
        let frames = encode_frames_fd(&data).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0][0], 0x00);
        assert_eq!(frames[0][1], 62);
        assert_eq!(frames[0].len(), 64);
        let mut r = Reassembler::new();
        assert_eq!(r.push(&frames[0]).unwrap().unwrap(), data);
        // Small payloads also use the FD escape form.
        let frames = encode_frames_fd(&[0x10, 0x03]).unwrap();
        assert_eq!(frames[0], vec![0x00, 0x02, 0x10, 0x03]);
        let mut r = Reassembler::new();
        assert_eq!(r.push(&frames[0]).unwrap().unwrap(), vec![0x10, 0x03]);
    }

    #[test]
    fn fd_multiframe_and_escape_length_roundtrip() {
        let data: Vec<u8> = (0..100u32).map(|i| (i % 251) as u8).collect();
        let frames = encode_frames_fd(&data).unwrap();
        assert_eq!(frames[0].len(), 64);
        assert_eq!(frames[0][0], 0x10);
        assert!(frames[1..].iter().all(|f| f.len() <= 64 && f.len() > 1));
        let mut r = Reassembler::new();
        let mut out = None;
        for f in &frames {
            out = r.push(f).unwrap().or(out);
        }
        assert_eq!(out.unwrap(), data);

        // >4095 bytes: escape FF with 32-bit length (58 data bytes in FF).
        let big = vec![0xABu8; 5000];
        let frames = encode_frames_fd(&big).unwrap();
        assert_eq!(frames[0][0], 0x10);
        assert_eq!(frames[0][1], 0x00);
        assert_eq!(
            u32::from_be_bytes([frames[0][2], frames[0][3], frames[0][4], frames[0][5]]),
            5000
        );
        assert_eq!(frames[0].len(), 64);
        let mut r = Reassembler::new();
        let mut out = None;
        for f in &frames {
            out = r.push(f).unwrap().or(out);
        }
        assert_eq!(out.unwrap(), big);
        assert!(encode_frames_fd(&[]).is_err());
    }

    #[test]
    fn flow_control_roundtrip() {
        let raw = encode_flow_control(0, 4, 0);
        assert_eq!(raw, vec![0x30, 4, 0]);
        let fc = decode_flow_control(&raw).unwrap();
        assert_eq!(fc, FlowControl { status: 0, block_size: 4, st_min: 0 });
        assert!(decode_flow_control(&[0x21, 0, 0]).is_err());
        assert!(decode_flow_control(&[0x30, 0]).is_err());
    }
}
