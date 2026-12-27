//! Fault-injection transport/simulator layer for WP11 negative testing.
//!
//! This module deliberately stays dependency-free (`std` only) and offline.
//! It provides:
//!
//! * [`FaultTransport`] — wraps any [`Transport`], records every attempted
//!   send and every frame that actually reached the inner wire transport, and
//!   injects dropped/truncated sends, disconnects and scripted RX frames.
//! * [`ScriptedTransport`] — a tiny in-memory wire sink/source.
//! * [`classify_isotp_pdu`] — strict ISO 15765-2 PCI/length validation used to
//!   classify malformed frames (bad PCI, zero/overflow length, too-short CF,
//!   truncated/oversized FlowControl, ...).
//! * [`MultiEcuResponseCollector`] — reassembles ISO-TP per CAN id so
//!   functional `0x7DF` responses from several ECUs are never merged into one
//!   buffer.
//! * Grounded 29-bit normal-fixed helpers for Fiat TR (`0x18DA10F1` tester →
//!   ECU, `0x18DAF110` ECU → tester).
//!
//! The test suite below exercises existing `uds`, `kwp`, `kwp1281`,
//! `macro_runner`, `obd`, `doip` and `actuation` APIs directly against
//! malicious/faulty ECUs and exhaustively checks `SafetyMode::RealReadOnly`
//! write blocking. These tests are software-only evidence (no real ECU or
//! vehicle is involved; `vehicle_verified` remains `false`).

use crate::isotp::{encode_frames, Reassembler};
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::{BTreeMap, VecDeque};

/// Functional OBD-II request id broadcast to all emission ECUs.
pub const OBD_FUNCTIONAL_ID: u32 = 0x7DF;

/// Grounded ISO 15765-4 29-bit normal-fixed CAN id: `0x18DA<TA><SA>`.
///
/// `target` is the destination logical address and `source` the sender's
/// logical address (e.g. `normal_fixed_29bit(0x10, 0xF1) == 0x18DA10F1`).
pub const fn normal_fixed_29bit(target: u8, source: u8) -> u32 {
    0x18DA_0000 | ((target as u32) << 8) | source as u32
}

/// Fiat TR 29-bit physical request id: tester `0xF1` → ECU `0x10`.
pub const FIAT_TESTER_TO_ECU_ID: u32 = normal_fixed_29bit(0x10, 0xF1);

/// Fiat TR 29-bit physical response id: ECU `0x10` → tester `0xF1`.
pub const FIAT_ECU_RESPONSE_ID: u32 = normal_fixed_29bit(0xF1, 0x10);

/// UDS NRC 0x78 (ResponsePending).
pub const NRC_RESPONSE_PENDING: u8 = 0x78;

/// Upper bound accepted by [`classify_isotp_pdu`] for declared multi-frame
/// lengths (1 MiB, matching the DoIP payload cap). Larger lengths are treated
/// as malformed/DoS-sized input instead of being trusted.
pub const MAX_ISOTP_PAYLOAD: usize = 1_048_576;

/// Decoded/strictly validated ISO-TP frame shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsoTpPdu {
    /// Single frame; `len` is the declared payload length.
    Single { len: usize },
    /// First frame; `len` is the total message length and `data_offset` is
    /// where payload bytes begin (2 for 12-bit length, 6 for CAN FD 32-bit
    /// length escape).
    First { len: usize, data_offset: usize },
    /// Consecutive frame; `sequence` is the 4-bit sequence number.
    Consecutive { sequence: u8, data_len: usize },
    /// Flow control frame (classical CAN payload, at most 8 bytes incl. pad).
    FlowControl {
        status: u8,
        block_size: u8,
        st_min: u8,
    },
}

/// Strictly classify one ISO-TP payload and reject malformed headers.
///
/// This is stricter than the minimal runtime decoder in `isotp.rs` on
/// purpose: it is a validator for fault injection and adversarial frames.
pub fn classify_isotp_pdu(payload: &[u8]) -> Result<IsoTpPdu> {
    let Some(&pci) = payload.first() else {
        return Err(Error::Protocol("ISO-TP: empty frame".into()));
    };
    match pci >> 4 {
        0 => {
            if pci == 0 {
                // CAN FD escape single frame: [0x00][len][data...]
                if payload.len() < 2 {
                    return Err(Error::Protocol(
                        "ISO-TP: truncated FD single-frame escape".into(),
                    ));
                }
                let len = payload[1] as usize;
                if len == 0 {
                    return Err(Error::Protocol(
                        "ISO-TP: zero-length FD single frame".into(),
                    ));
                }
                if payload.len() < 2 + len {
                    return Err(Error::Protocol(format!(
                        "ISO-TP: FD single-frame length overflow (declared {len}, available {})",
                        payload.len() - 2
                    )));
                }
                Ok(IsoTpPdu::Single { len })
            } else {
                let len = (pci & 0x0F) as usize;
                if len == 0 {
                    return Err(Error::Protocol("ISO-TP: zero-length single frame".into()));
                }
                if len > 7 {
                    return Err(Error::Protocol(format!(
                        "ISO-TP: single-frame length {len} exceeds classical max 7"
                    )));
                }
                if payload.len() < 1 + len {
                    return Err(Error::Protocol(format!(
                        "ISO-TP: single-frame length overflow (declared {len}, available {})",
                        payload.len() - 1
                    )));
                }
                Ok(IsoTpPdu::Single { len })
            }
        }
        1 => {
            if payload.len() < 2 {
                return Err(Error::Protocol(
                    "ISO-TP: truncated first-frame header".into(),
                ));
            }
            let total16 = (((pci & 0x0F) as usize) << 8) | payload[1] as usize;
            let (total, data_offset) = if total16 == 0 {
                if payload.len() < 6 {
                    return Err(Error::Protocol(
                        "ISO-TP: truncated FD first-frame length escape".into(),
                    ));
                }
                let total = u32::from_be_bytes([
                    payload[2],
                    payload[3],
                    payload[4],
                    payload[5],
                ]) as usize;
                (total, 6usize)
            } else {
                (total16, 2usize)
            };
            if total == 0 {
                return Err(Error::Protocol(
                    "ISO-TP: zero-length first frame".into(),
                ));
            }
            if total <= 7 {
                return Err(Error::Protocol(format!(
                    "ISO-TP: first-frame length {total} must exceed single-frame max 7"
                )));
            }
            if total > MAX_ISOTP_PAYLOAD {
                return Err(Error::Protocol(format!(
                    "ISO-TP: first-frame length {total} exceeds safety cap {MAX_ISOTP_PAYLOAD}"
                )));
            }
            if payload.len() <= data_offset {
                return Err(Error::Protocol(
                    "ISO-TP: first frame carries no payload bytes".into(),
                ));
            }
            Ok(IsoTpPdu::First {
                len: total,
                data_offset,
            })
        }
        2 => {
            if payload.len() < 2 {
                return Err(Error::Protocol(
                    "ISO-TP: too-short consecutive frame".into(),
                ));
            }
            Ok(IsoTpPdu::Consecutive {
                sequence: pci & 0x0F,
                data_len: payload.len() - 1,
            })
        }
        3 => {
            if payload.len() < 3 {
                return Err(Error::Protocol(
                    "ISO-TP: truncated flow-control frame".into(),
                ));
            }
            if payload.len() > 8 {
                return Err(Error::Protocol(format!(
                    "ISO-TP: oversized flow-control frame ({} bytes, max 8)",
                    payload.len()
                )));
            }
            let status = pci & 0x0F;
            if status > 2 {
                return Err(Error::Protocol(format!(
                    "ISO-TP: invalid flow-control status {status}"
                )));
            }
            Ok(IsoTpPdu::FlowControl {
                status,
                block_size: payload[1],
                st_min: payload[2],
            })
        }
        other => Err(Error::Protocol(format!(
            "ISO-TP: invalid PCI type {other:#x}"
        ))),
    }
}

/// Fault to inject on the next `Transport::send` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendFault {
    /// Pretend the frame was sent (`Ok(())`) but never forward it.
    Drop,
    /// Fail before the inner transport sees the frame.
    Disconnect,
    /// Forward the frame to the inner transport, then report an I/O error
    /// (lost acknowledgement / connection drop right after the wire frame).
    DisconnectAfterSend,
    /// Forward only the first `bytes` payload bytes of the frame.
    Truncate(usize),
}

/// Fault to inject on the next `Transport::recv` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecvFault {
    /// Return `Error::Io("fault_sim: injected recv disconnect")`.
    Disconnect,
    /// Return `Ok(None)` (silent bus / timeout).
    Timeout,
}

/// Minimal in-memory wire transport.
#[derive(Clone, Debug, Default)]
pub struct ScriptedTransport {
    sent: Vec<Frame>,
    inbox: VecDeque<Frame>,
}

impl ScriptedTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Frames accepted by `send` (the simulated wire TX log).
    pub fn sent(&self) -> &[Frame] {
        &self.sent
    }

    /// Queue one raw frame to be returned by the next `recv`.
    pub fn queue(&mut self, frame: Frame) {
        self.inbox.push_back(frame);
    }

    /// Queue an ISO-TP encoded payload on `id`.
    pub fn queue_iso_tp(&mut self, id: u32, payload: &[u8]) -> Result<()> {
        for data in encode_frames(payload)? {
            self.inbox.push_back(Frame::for_id(id, data));
        }
        Ok(())
    }

    /// Number of queued frames not yet received.
    pub fn queued(&self) -> usize {
        self.inbox.len()
    }
}

impl Transport for ScriptedTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        self.sent.push(frame.clone());
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inbox.pop_front())
    }
}

/// Fault-injecting, frame-logging wrapper around any [`Transport`].
///
/// `attempted` records every frame the client tried to send; `wire` records
/// what actually reached the inner transport. Read-only bypass tests assert
/// both are empty for blocked write/control services, and fault tests assert
/// partial multi-frame writes stop on the faulting frame.
pub struct FaultTransport<T: Transport> {
    inner: T,
    send_faults: VecDeque<Option<SendFault>>,
    recv_faults: VecDeque<RecvFault>,
    rx_script: VecDeque<Result<Option<Frame>>>,
    attempted: Vec<Frame>,
    wire: Vec<Frame>,
    recv_calls: usize,
}

impl<T: Transport> FaultTransport<T> {
    pub fn new(inner: T) -> Self {
        FaultTransport {
            inner,
            send_faults: VecDeque::new(),
            recv_faults: VecDeque::new(),
            rx_script: VecDeque::new(),
            attempted: Vec::new(),
            wire: Vec::new(),
            recv_calls: 0,
        }
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    pub fn into_inner(self) -> T {
        self.inner
    }

    /// Every frame passed to `send`, including dropped/failed sends.
    pub fn attempted(&self) -> &[Frame] {
        &self.attempted
    }

    /// Frames that actually reached the inner transport.
    pub fn wire(&self) -> &[Frame] {
        &self.wire
    }

    /// Total `recv` calls observed by the wrapper.
    pub fn recv_calls(&self) -> usize {
        self.recv_calls
    }

    /// Scripted RX frames not consumed yet.
    pub fn queued_rx(&self) -> usize {
        self.rx_script.len()
    }

    pub fn clear_logs(&mut self) {
        self.attempted.clear();
        self.wire.clear();
    }

    /// Schedule a send fault for the next send call.
    pub fn push_send_fault(&mut self, fault: SendFault) {
        self.send_faults.push_back(Some(fault));
    }

    /// Let the next send pass through even if later faults are queued.
    pub fn skip_send_fault(&mut self) {
        self.send_faults.push_back(None);
    }

    /// Schedule a receive fault for the next recv call.
    pub fn push_recv_fault(&mut self, fault: RecvFault) {
        self.recv_faults.push_back(fault);
    }

    /// Inject one raw frame to be returned by the next recv call.
    pub fn inject_frame(&mut self, frame: Frame) {
        self.rx_script.push_back(Ok(Some(frame)));
    }

    /// Inject one raw frame payload on a standard or extended id.
    pub fn inject_raw(&mut self, id: u32, extended: bool, data: Vec<u8>) {
        self.rx_script.push_back(Ok(Some(Frame {
            id,
            extended,
            data,
        })));
    }

    /// Inject a complete ISO-TP encoded response payload on `id`.
    pub fn inject_iso_tp_response(&mut self, id: u32, payload: &[u8]) -> Result<()> {
        for data in encode_frames(payload)? {
            self.rx_script.push_back(Ok(Some(Frame::for_id(id, data))));
        }
        Ok(())
    }

    /// Inject `Ok(None)` (no frame / timeout) for the next recv call.
    pub fn inject_timeout(&mut self) {
        self.rx_script.push_back(Ok(None));
    }

    /// Inject a recv I/O error for the next recv call.
    pub fn inject_recv_disconnect(&mut self) {
        self.rx_script
            .push_back(Err(Error::Io("fault_sim: injected recv disconnect".into())));
    }
}

impl<T: Transport> Transport for FaultTransport<T> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        self.attempted.push(frame.clone());
        let fault = self.send_faults.pop_front().flatten();
        match fault {
            None => {
                self.inner.send(frame)?;
                self.wire.push(frame.clone());
                Ok(())
            }
            Some(SendFault::Drop) => Ok(()),
            Some(SendFault::Disconnect) => Err(Error::Io(
                "fault_sim: injected send disconnect".into(),
            )),
            Some(SendFault::DisconnectAfterSend) => {
                self.inner.send(frame)?;
                self.wire.push(frame.clone());
                Err(Error::Io(
                    "fault_sim: injected disconnect after wire frame".into(),
                ))
            }
            Some(SendFault::Truncate(bytes)) => {
                let mut truncated = frame.clone();
                truncated.data.truncate(bytes);
                self.inner.send(&truncated)?;
                self.wire.push(truncated);
                Ok(())
            }
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        self.recv_calls += 1;
        if let Some(fault) = self.recv_faults.pop_front() {
            return match fault {
                RecvFault::Disconnect => Err(Error::Io(
                    "fault_sim: injected recv disconnect".into(),
                )),
                RecvFault::Timeout => Ok(None),
            };
        }
        if let Some(scripted) = self.rx_script.pop_front() {
            return scripted;
        }
        self.inner.recv()
    }
}

/// Per-CAN-id ISO-TP reassembler for functional (`0x7DF`) multi-ECU replies.
///
/// Every response id gets its own [`Reassembler`]. Frames from one ECU can
/// never be appended to another ECU's in-flight message.
#[derive(Default)]
pub struct MultiEcuResponseCollector {
    pending: BTreeMap<u32, (bool, Reassembler)>,
}

impl MultiEcuResponseCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of ECUs with an incomplete multi-frame response in flight.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Push one response frame; returns a completed `(response_id, payload)`
    /// for that frame's id when the message is complete.
    pub fn push(&mut self, frame: &Frame) -> Result<Option<(u32, Vec<u8>)>> {
        let entry = self
            .pending
            .entry(frame.id)
            .or_insert_with(|| (frame.extended, Reassembler::new()));
        if entry.0 != frame.extended {
            self.pending.remove(&frame.id);
            return Err(Error::Protocol(format!(
                "ISO-TP response id 0x{:X} changed frame format mid-message",
                frame.id
            )));
        }
        match entry.1.push(&frame.data) {
            Ok(Some(payload)) => {
                self.pending.remove(&frame.id);
                Ok(Some((frame.id, payload)))
            }
            Ok(None) => Ok(None),
            Err(e) => {
                // Drop the poisoned per-id state; never let a bad message
                // contaminate the next frame (or another ECU's reassembly).
                self.pending.remove(&frame.id);
                Err(e)
            }
        }
    }

    /// Feed a full frame list and collect all completed responses. Returns
    /// `Err` if any id has an incomplete message at the end.
    pub fn collect_all(frames: &[Frame]) -> Result<Vec<(u32, Vec<u8>)>> {
        let mut collector = Self::new();
        let mut out = Vec::new();
        for frame in frames {
            if let Some(done) = collector.push(frame)? {
                out.push(done);
            }
        }
        if !collector.is_empty() {
            return Err(Error::Protocol(format!(
                "ISO-TP: {} incomplete multi-ECU response(s)",
                collector.pending_count()
            )));
        }
        Ok(out)
    }
}

/// Collect per-ECU responses from a frame stream without merging ids.
pub fn separate_functional_responses(frames: &[Frame]) -> Result<Vec<(u32, Vec<u8>)>> {
    MultiEcuResponseCollector::collect_all(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actuation::{by_id as actuator_by_id, for_brand as actuators_for_brand, run_actuation};
    use crate::brands::{by_id as brand_by_id, BrandProfile, BRANDS};
    use crate::doip::{serve_doip_one, DoipTransport};
    use crate::isotp;
    use crate::kwp::{self, KwpClient, KwpLink};
    use crate::kwp1281::{self, Kwp1281Client, Kwp1281Line, TITLE_FAULT_CODES_DELETE};
    use crate::macro_runner::{self, run_macro, Macro};
    use crate::obd::ObdClient;
    use crate::sim::{sim_key_for_seed, SESSION_EXTENDED};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::io::Write;
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    type FaultSim = FaultTransport<ScriptedTransport>;

    fn fault_sim() -> FaultSim {
        FaultTransport::new(ScriptedTransport::new())
    }

    fn response_sf(payload: &[u8]) -> Vec<u8> {
        isotp::encode_single_frame(payload).unwrap()
    }

    fn multi_did_request(did_count: u16) -> Vec<u8> {
        let mut payload = vec![0x22];
        for i in 0..did_count {
            let did = 0xF190u16.wrapping_add(i);
            payload.extend_from_slice(&did.to_be_bytes());
        }
        payload
    }

    type UdsReadProbe = (Result<(u32, Vec<u8>)>, Vec<Frame>, usize);

    fn uds_read_with_frames(frames: Vec<Vec<u8>>) -> UdsReadProbe {
        let mut sim = fault_sim();
        for data in frames {
            sim.inject_raw(0x7E8, false, data);
        }
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let result = client.request_with_id(0x7E0, &[0x22, 0xF1, 0x90]);
        drop(client);
        (
            result,
            sim.attempted().to_vec(),
            sim.recv_calls(),
        )
    }

    // ------------------------------------------------------------------
    // Public fault layer
    // ------------------------------------------------------------------

    #[test]
    fn scripted_transport_and_fault_transport_logging_and_faults() {
        let mut inner = ScriptedTransport::new();
        inner.queue_iso_tp(0x7E8, &[0x62, 0xF1, 0x90]).unwrap();
        assert_eq!(inner.queued(), 1);
        let mut sim = FaultTransport::new(inner);

        let frame = Frame::standard(0x7E0, vec![0x02, 0x10, 0x03]);
        sim.send(&frame).unwrap();
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.wire().len(), 1);
        assert_eq!(sim.recv().unwrap().unwrap().id, 0x7E8);

        // Drop: client sees Ok, wire untouched.
        sim.push_send_fault(SendFault::Drop);
        sim.send(&frame).unwrap();
        assert_eq!(sim.attempted().len(), 2);
        assert_eq!(sim.wire().len(), 1);

        // Disconnect before wire.
        sim.push_send_fault(SendFault::Disconnect);
        assert!(matches!(sim.send(&frame), Err(Error::Io(_))));
        assert_eq!(sim.attempted().len(), 3);
        assert_eq!(sim.wire().len(), 1);

        // Disconnect after wire: frame is visible on the wire, call errors.
        sim.push_send_fault(SendFault::DisconnectAfterSend);
        assert!(matches!(sim.send(&frame), Err(Error::Io(_))));
        assert_eq!(sim.attempted().len(), 4);
        assert_eq!(sim.wire().len(), 2);

        // Truncated send reaches inner with shortened payload.
        sim.push_send_fault(SendFault::Truncate(2));
        let big = Frame::standard(0x7E0, vec![0x10, 0x10, 1, 2, 3, 4, 5, 6]);
        sim.send(&big).unwrap();
        assert_eq!(sim.wire().last().unwrap().data, vec![0x10, 0x10]);

        // Recv faults and scripted responses.
        sim.push_recv_fault(RecvFault::Timeout);
        assert_eq!(sim.recv().unwrap(), None);
        sim.push_recv_fault(RecvFault::Disconnect);
        assert!(matches!(sim.recv(), Err(Error::Io(_))));
        sim.inject_timeout();
        assert_eq!(sim.recv().unwrap(), None);
        sim.inject_recv_disconnect();
        assert!(matches!(sim.recv(), Err(Error::Io(_))));
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0xF1, 0x90]).unwrap();
        let got = sim.recv().unwrap().unwrap();
        assert_eq!(got.id, 0x7E8);
        assert_eq!(got.data, response_sf(&[0x62, 0xF1, 0x90]));
        assert_eq!(sim.queued_rx(), 0);

        sim.clear_logs();
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        let inner = sim.into_inner();
        assert!(!inner.sent().is_empty());
    }

    #[test]
    fn fault_transport_wraps_existing_mock_transport() {
        let brand = brand_by_id("renault").unwrap();
        let mut sim = FaultTransport::new(crate::sim::MockTransport::new(brand));
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        }
        assert!(!sim.attempted().is_empty());
        assert!(!sim.wire().is_empty());
    }

    // ------------------------------------------------------------------
    // Malformed ISO-TP frames (PCI/length/overflow/too-short CF)
    // ------------------------------------------------------------------

    #[test]
    fn isotp_classifier_accepts_valid_shapes_only() {
        assert_eq!(
            classify_isotp_pdu(&[0x03, 0x22, 0xF1, 0x90]).unwrap(),
            IsoTpPdu::Single { len: 3 }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x00, 0x03, 0x22, 0xF1, 0x90]).unwrap(),
            IsoTpPdu::Single { len: 3 }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x10, 0x0A, 1, 2, 3, 4, 5, 6]).unwrap(),
            IsoTpPdu::First {
                len: 10,
                data_offset: 2
            }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x10, 0x00, 0, 0, 0x20, 0, 1, 2]).unwrap(),
            IsoTpPdu::First {
                len: 0x2000,
                data_offset: 6
            }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x21, 7, 8]).unwrap(),
            IsoTpPdu::Consecutive {
                sequence: 1,
                data_len: 2
            }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x30, 4, 0]).unwrap(),
            IsoTpPdu::FlowControl {
                status: 0,
                block_size: 4,
                st_min: 0
            }
        );
        assert_eq!(
            classify_isotp_pdu(&[0x32, 0, 0, 0, 0, 0, 0, 0]).unwrap(),
            IsoTpPdu::FlowControl {
                status: 2,
                block_size: 0,
                st_min: 0
            }
        );
        // Padding up to 8 bytes is tolerated for classical flow control.
        assert!(classify_isotp_pdu(&[0x30, 0, 0, 0, 0, 0, 0, 0]).is_ok());
    }

    #[test]
    fn isotp_classifier_rejects_malformed_pci_and_lengths() {
        let malformed: &[(&str, &[u8])] = &[
            ("empty", &[]),
            ("reserved pci 4", &[0x40, 0, 0]),
            ("reserved pci F", &[0xF0, 0, 0]),
            ("zero-length classic SF", &[0x00, 0x00]),
            ("truncated FD SF escape", &[0x00]),
            ("zero-length FD SF", &[0x00, 0x00, 0x62]),
            ("SF len nibble 8", &[0x08, 1, 2, 3, 4, 5, 6, 7, 8]),
            ("classic SF length overflow", &[0x05, 0x62, 0xF1]),
            ("FD SF length overflow", &[0x00, 0x08, 0x62, 0xF1]),
            ("FF header truncated", &[0x10]),
            ("FF length 7", &[0x10, 0x07, 1, 2, 3, 4, 5, 6]),
            ("FF length zero escape", &[0x10, 0x00, 0, 0, 0, 0, 1, 2]),
            ("FF escape truncated", &[0x10, 0x00, 0, 0]),
            ("FF oversized length", &[0x10, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 1]),
            ("FF no payload bytes", &[0x10, 0x0A]),
            ("CF too short", &[0x21]),
            ("FC truncated", &[0x30, 0]),
            ("FC oversized", &[0x30, 0, 0, 0, 0, 0, 0, 0, 0]),
            ("FC unknown status", &[0x35, 0, 0]),
        ];
        for (name, data) in malformed {
            assert!(
                classify_isotp_pdu(data).is_err(),
                "expected malformed classification for {name}: {data:02X?}"
            );
        }
    }

    #[test]
    fn reassembler_rejects_malformed_frames_without_panicking() {
        let cases: &[(&str, Vec<&[u8]>)] = &[
            ("empty", vec![&[]]),
            ("bad pci", vec![&[0x40, 1, 2]]),
            ("flow control on rx", vec![&[0x30, 0, 0]]),
            ("truncated SF", vec![&[0x04, 0x62, 0xF1]]),
            ("FD SF truncated", vec![&[0x00, 0x05, 1, 2]]),
            ("FD SF zero len", vec![&[0x00, 0x00, 1]]),
            ("FF truncated", vec![&[0x10]]),
            ("FF escape truncated", vec![&[0x10, 0x00, 0, 0, 0]]),
            ("FF zero len", vec![&[0x10, 0x00, 0, 0, 0, 0]]),
            ("CF without FF", vec![&[0x21, 1, 2]]),
            (
                "sequence mismatch",
                vec![&[0x10, 0x0A, 1, 2, 3, 4, 5, 6], &[0x22, 7]],
            ),
        ];
        for (name, frames) in cases {
            let mut r = Reassembler::new();
            let mut last = Ok(None);
            for frame in frames {
                last = r.push(frame);
            }
            assert!(last.is_err(), "expected error for {name}, got {last:?}");
        }

        // Too-short CF: no panic; without more frames it never completes.
        let mut r = Reassembler::new();
        assert_eq!(
            r.push(&[0x10, 0x0A, 1, 2, 3, 4, 5, 6]).unwrap(),
            None
        );
        assert_eq!(r.push(&[0x21]).unwrap(), None);
        // A following CF with the wrong sequence is still caught cleanly.
        assert!(r.push(&[0x23, 9]).is_err());
        assert!(classify_isotp_pdu(&[0x21]).is_err());
    }

    #[test]
    fn uds_client_survives_malformed_isotp_frames() {
        // (name, injected frames on 0x7E8, expect Protocol error, expected frames sent)
        let cases: Vec<(&str, Vec<Vec<u8>>, bool, usize)> = vec![
            ("empty frame", vec![vec![]], true, 1),
            ("reserved pci", vec![vec![0x40, 0, 0]], true, 1),
            ("SF truncated", vec![vec![0x05, 0x62, 0xF1]], true, 1),
            ("SF zero len", vec![vec![0x00, 0x00]], true, 1),
            ("FD SF truncated", vec![vec![0x00, 0x06, 1]], true, 1),
            ("FF truncated", vec![vec![0x10]], true, 1),
            ("FF escape truncated", vec![vec![0x10, 0x00, 0, 0]], true, 1),
            ("FF zero total", vec![vec![0x10, 0x00, 0, 0, 0, 0]], true, 1),
            ("CF without FF", vec![vec![0x21, 1, 2]], true, 1),
            (
                "CF sequence mismatch",
                vec![vec![0x10, 0x0A, 1, 2, 3, 4, 5, 6], vec![0x22, 7]],
                true,
                2,
            ),
            (
                "short CF then silence",
                vec![vec![0x10, 0x0A, 1, 2, 3, 4, 5, 6], vec![0x21]],
                false,
                2,
            ),
            (
                "FF without CF then silence",
                vec![vec![0x10, 0x14, 1, 2, 3, 4, 5, 6]],
                false,
                2,
            ),
            (
                "huge FF escape then silence",
                vec![vec![0x10, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 1, 2]],
                false,
                2,
            ),
        ];
        for (name, frames, expect_protocol, expected_sent) in cases {
            let (result, sent, _) = uds_read_with_frames(frames);
            // A pending First Frame triggers one tester Flow Control CTS
            // after the original request.
            assert_eq!(
                sent.len(),
                expected_sent,
                "{name}: unexpected sent frame count: {sent:?}"
            );
            if expected_sent == 2 {
                assert_eq!(sent[1].id, 0x7E0);
                assert_eq!(sent[1].data, vec![0x30, 0x00, 0x00]);
            }
            if expect_protocol {
                assert!(
                    matches!(result, Err(Error::Protocol(_))),
                    "{name}: expected Protocol error, got {result:?}"
                );
            } else {
                assert!(
                    matches!(result, Err(Error::Timeout)),
                    "{name}: expected Timeout, got {result:?}"
                );
            }
        }
    }

    // ------------------------------------------------------------------
    // Flow control faults
    // ------------------------------------------------------------------

    #[test]
    fn dropped_or_bad_flow_control_never_sends_consecutive_frames() {
        let request = multi_did_request(3); // 7 bytes -> SF, use 8 for MF below
        assert_eq!(request.len(), 7);
        let request = multi_did_request(8); // 17 bytes -> FF + 2 CFs
        assert_eq!(request.len(), 17);

        // Dropped FC: recv returns None immediately.
        let mut sim = fault_sim();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client.request_with_id(0x7E0, &request).unwrap_err();
        assert_eq!(err, Error::Timeout);
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.attempted()[0].data[0] >> 4, 1);
        assert_eq!(sim.wire().len(), 1);

        let bad_fc_cases: &[(&str, Vec<u8>, &str)] = &[
            ("wrong pci", vec![0x21, 0, 0], "not a flow control"),
            ("truncated FC", vec![0x30, 0], "not a flow control"),
            ("overflow status", vec![0x32, 0, 0], "overflow"),
            ("unknown status", vec![0x35, 0, 0], "unknown ISO-TP flow control"),
        ];
        for (name, fc, needle) in bad_fc_cases {
            let mut sim = fault_sim();
            sim.inject_raw(0x7E8, false, fc.clone());
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let err = client.request_with_id(0x7E0, &request).unwrap_err();
            match err {
                Error::Protocol(msg) => {
                    assert!(msg.contains(needle), "{name}: unexpected message {msg}");
                }
                other => panic!("{name}: expected Protocol error, got {other:?}"),
            }
            drop(client);
            assert_eq!(sim.attempted().len(), 1, "{name}: no CF may be sent");
        }
    }

    #[test]
    fn oversized_flow_control_is_flagged_and_does_not_panic_in_uds() {
        let request = multi_did_request(8);
        let oversized = vec![0x30, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(classify_isotp_pdu(&oversized).is_err());

        // UdsClient's minimal FC decoder tolerates trailing bytes, so the
        // request proceeds to CFs and safely ends in timeout without a reply.
        let mut sim = fault_sim();
        sim.inject_raw(0x7E8, false, oversized);
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client.request_with_id(0x7E0, &request).unwrap_err();
        assert_eq!(err, Error::Timeout);
        drop(client);
        assert_eq!(sim.attempted().len(), 3);
        assert_eq!(sim.attempted()[0].data[0] >> 4, 1);
        assert_eq!(sim.attempted()[1].data[0] >> 4, 2);
        assert_eq!(sim.attempted()[2].data[0] >> 4, 2);
    }

    #[test]
    fn flow_control_wait_loops_then_times_out_or_continues() {
        let request = multi_did_request(8);

        // 16 WAIT frames exhaust the bounded wait loop.
        let mut sim = fault_sim();
        for _ in 0..16 {
            sim.inject_raw(0x7E8, false, vec![0x31, 0, 0]);
        }
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        assert_eq!(
            client.request_with_id(0x7E0, &request).unwrap_err(),
            Error::Timeout
        );
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.recv_calls(), 16);

        // WAIT x3 then CTS works and finishes the multi-frame response.
        let mut sim = fault_sim();
        for _ in 0..3 {
            sim.inject_raw(0x7E8, false, vec![0x31, 0, 0]);
        }
        sim.inject_raw(0x7E8, false, vec![0x30, 0, 0]);
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0x12, 0x34])
            .unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let (id, data) = client.request_with_id(0x7E0, &request).unwrap();
        assert_eq!(id, 0x7E8);
        assert_eq!(data, vec![0x62, 0x12, 0x34]);
        drop(client);
        assert_eq!(sim.attempted().len(), 3);
    }

    #[test]
    fn flow_control_block_size_is_honoured_across_multiple_blocks() {
        // 24 bytes -> FF(6) + 7 + 7 + 4 = FF + 3 CFs.
        let request = multi_did_request(11);
        assert_eq!(request.len(), 23);
        let mut sim = fault_sim();
        // Block size 2: FC after FF, FC after CF1+CF2, then final response.
        sim.inject_raw(0x7E8, false, vec![0x30, 2, 0]);
        sim.inject_raw(0x7E8, false, vec![0x30, 0, 0]);
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0xAA]).unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let (_, data) = client.request_with_id(0x7E0, &request).unwrap();
        assert_eq!(data, vec![0x62, 0xAA]);
        drop(client);
        assert_eq!(sim.attempted().len(), 4);
        let seq: Vec<u8> = sim
            .attempted()
            .iter()
            .map(|f| f.data[0] >> 4)
            .collect();
        assert_eq!(seq, vec![1, 2, 2, 2]);
        assert_eq!(sim.recv_calls(), 3);
    }

    // ------------------------------------------------------------------
    // NRC storm (0x22/0x31/0x33/0x35/0x36/0x37/0x78)
    // ------------------------------------------------------------------

    #[test]
    fn nrc_codes_are_surfaced_exactly_without_panicking() {
        for code in [0x22u8, 0x31, 0x33, 0x35, 0x36, 0x37] {
            let mut sim = fault_sim();
            sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, code])
                .unwrap();
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let err = client
                .request_with_id(0x7E0, &[0x22, 0xF1, 0x90])
                .unwrap_err();
            assert_eq!(
                err,
                Error::Nrc {
                    service: 0x22,
                    code
                }
            );
            drop(client);
            assert_eq!(sim.attempted().len(), 1);
            assert_eq!(sim.recv_calls(), 1);
        }
    }

    #[test]
    fn malformed_negative_response_without_nrc_byte_does_not_panic() {
        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22]).unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        assert_eq!(
            client.request(0x7E0, &[0x22, 0xF1, 0x90]),
            Err(Error::Nrc {
                service: 0x22,
                code: 0
            })
        );

        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x7F]).unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        assert_eq!(
            client.request(0x7E0, &[0x22, 0xF1, 0x90]),
            Err(Error::Nrc {
                service: 0x22,
                code: 0
            })
        );
    }

    #[test]
    fn response_pending_cap_allows_64_then_succeeds_on_final_reply() {
        let mut sim = fault_sim();
        for _ in 0..crate::uds::MAX_RESPONSE_PENDING {
            sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, NRC_RESPONSE_PENDING])
                .unwrap();
        }
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0xF1, 0x90, 0xAA])
            .unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let data = client
            .request(0x7E0, &[0x22, 0xF1, 0x90])
            .unwrap();
        assert_eq!(data, vec![0x62, 0xF1, 0x90, 0xAA]);
        drop(client);
        assert_eq!(sim.recv_calls(), crate::uds::MAX_RESPONSE_PENDING + 1);
        assert_eq!(sim.queued_rx(), 0);
        assert_eq!(sim.attempted().len(), 1);
    }

    #[test]
    fn response_pending_stream_is_capped_at_65_and_stops_reading() {
        let mut sim = fault_sim();
        for _ in 0..200 {
            sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, NRC_RESPONSE_PENDING])
                .unwrap();
        }
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client
            .request_with_id(0x7E0, &[0x22, 0xF1, 0x90])
            .unwrap_err();
        match err {
            Error::Protocol(msg) => {
                assert!(msg.contains("too many NRC 0x78"), "{msg}");
            }
            other => panic!("expected Protocol pending-cap error, got {other:?}"),
        }
        drop(client);
        assert_eq!(sim.recv_calls(), crate::uds::MAX_RESPONSE_PENDING + 1);
        assert_eq!(sim.queued_rx(), 200 - (crate::uds::MAX_RESPONSE_PENDING + 1));
        assert_eq!(sim.attempted().len(), 1);
    }

    #[test]
    fn nrc_storm_across_requests_resets_pending_state_each_request() {
        let codes = [0x22u8, 0x31, 0x33, 0x35, 0x36, 0x37];
        let mut sim = fault_sim();
        for i in 0..120usize {
            if i % 7 == 0 {
                for _ in 0..5 {
                    sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, NRC_RESPONSE_PENDING])
                        .unwrap();
                }
            }
            sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, codes[i % codes.len()]])
                .unwrap();
        }
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0xF1, 0x90, 0x01])
            .unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        for i in 0..120usize {
            let err = client
                .request_with_id(0x7E0, &[0x22, 0xF1, 0x90])
                .unwrap_err();
            assert_eq!(
                err,
                Error::Nrc {
                    service: 0x22,
                    code: codes[i % codes.len()]
                }
            );
        }
        assert_eq!(
            client.request(0x7E0, &[0x22, 0xF1, 0x90]).unwrap(),
            vec![0x62, 0xF1, 0x90, 0x01]
        );
        drop(client);
        assert_eq!(sim.attempted().len(), 121);
        assert_eq!(sim.queued_rx(), 0);
    }

    // ------------------------------------------------------------------
    // S3 timeout / session restore safety
    // ------------------------------------------------------------------

    #[test]
    fn s3_session_timeout_restores_extended_session_once_and_retries() {
        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x50, 0x03]).unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, 0x7F])
            .unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x50, 0x03]).unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x62, 0xF1, 0x90, 0xAB, 0xCD])
            .unwrap();

        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        client.diagnostic_session_control(0x7E0, SESSION_EXTENDED).unwrap();
        let data = client.read_did(0x7E0, 0xF190).unwrap();
        assert_eq!(data, vec![0xAB, 0xCD]);
        drop(client);

        let tx: Vec<Vec<u8>> = sim
            .attempted()
            .iter()
            .map(|f| f.data[1..].to_vec())
            .collect();
        assert_eq!(
            tx,
            vec![
                vec![0x10, 0x03],
                vec![0x22, 0xF1, 0x90],
                vec![0x10, 0x03],
                vec![0x22, 0xF1, 0x90],
            ]
        );
    }

    #[test]
    fn s3_restore_failure_is_returned_without_retry_loop() {
        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x50, 0x03]).unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, 0x7F])
            .unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x10, 0x22])
            .unwrap();

        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        client.diagnostic_session_control(0x7E0, SESSION_EXTENDED).unwrap();
        let err = client.read_did(0x7E0, 0xF190).unwrap_err();
        assert_eq!(
            err,
            Error::Nrc {
                service: 0x10,
                code: 0x22
            }
        );
        drop(client);
        assert_eq!(sim.attempted().len(), 3);
        assert_eq!(sim.queued_rx(), 0);
    }

    #[test]
    fn restore_state_redoes_session_and_security_after_relock() {
        let mut sim = fault_sim();
        for response in [
            vec![0x50, 0x03],
            vec![0x67, 0x01, 0x12, 0x34, 0x56, 0x78],
            vec![0x67, 0x02],
            vec![0x7F, 0x22, 0x33],
            vec![0x50, 0x03],
            vec![0x67, 0x01, 0x12, 0x34, 0x56, 0x78],
            vec![0x67, 0x02],
            vec![0x62, 0xF1, 0x90, 0x01],
        ] {
            sim.inject_iso_tp_response(0x7E8, &response).unwrap();
        }
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        client.diagnostic_session_control(0x7E0, SESSION_EXTENDED).unwrap();
        client
            .security_access(0x7E0, 0x01, sim_key_for_seed)
            .unwrap();
        let data = client.read_did(0x7E0, 0xF190).unwrap();
        assert_eq!(data, vec![0x01]);
        drop(client);
        let sids: Vec<u8> = sim
            .attempted()
            .iter()
            .map(|f| f.data[1])
            .collect();
        assert_eq!(sids, vec![0x10, 0x27, 0x27, 0x22, 0x10, 0x27, 0x27, 0x22]);
    }

    #[test]
    fn real_readonly_nrc_7f_or_33_never_triggers_hidden_session_or_seed_restore() {
        for code in [0x7F, 0x33] {
            let mut sim = fault_sim();
            sim.inject_iso_tp_response(0x7E8, &[0x7F, 0x22, code])
                .unwrap();
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let err = client.read_did(0x7E0, 0xF190).unwrap_err();
            assert_eq!(
                err,
                Error::Nrc {
                    service: 0x22,
                    code
                }
            );
            drop(client);
            assert_eq!(sim.attempted().len(), 1);
            assert_eq!(sim.attempted()[0].data, response_sf(&[0x22, 0xF1, 0x90]));
            assert_eq!(sim.recv_calls(), 1);
        }
    }

    // ------------------------------------------------------------------
    // Mid-write disconnect / truncation / dropped frames
    // ------------------------------------------------------------------

    #[test]
    fn mid_write_disconnect_after_ff_stops_before_any_cf() {
        let mut sim = fault_sim();
        sim.push_send_fault(SendFault::Disconnect);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let value = vec![0xAA; 16]; // 19-byte write payload -> FF + CFs
        let err = client
            .write_did(0x7E0, 0x1234, &value)
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
        assert!(sim.wire().is_empty());
    }

    #[test]
    fn mid_write_disconnect_after_ff_or_cf_stops_remaining_frames() {
        // After FF reached the wire.
        let mut sim = fault_sim();
        sim.push_send_fault(SendFault::DisconnectAfterSend);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client
            .write_did(0x7E0, 0x1234, &[0xAA; 16])
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.wire().len(), 1);
        assert_eq!(sim.wire()[0].data[0] >> 4, 1);

        // After CF1 reached the wire (FC was received in between).
        let mut sim = fault_sim();
        sim.skip_send_fault();
        sim.push_send_fault(SendFault::DisconnectAfterSend);
        sim.inject_raw(0x7E8, false, vec![0x30, 0, 0]);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client
            .write_did(0x7E0, 0x1234, &[0xAA; 16])
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        drop(client);
        assert_eq!(sim.attempted().len(), 2);
        assert_eq!(sim.wire().len(), 2);
        assert_eq!(sim.wire()[0].data[0] >> 4, 1);
        assert_eq!(sim.wire()[1].data[0] >> 4, 2);
    }

    #[test]
    fn mid_write_truncated_cf_reaches_wire_short_and_times_out() {
        let mut sim = fault_sim();
        sim.skip_send_fault(); // FF passes untouched
        sim.push_send_fault(SendFault::Truncate(1));
        sim.inject_raw(0x7E8, false, vec![0x30, 0, 0]);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client
            .write_did(0x7E0, 0x1234, &[0xAA; 16])
            .unwrap_err();
        assert_eq!(err, Error::Timeout);
        drop(client);
        assert_eq!(sim.attempted().len(), 3);
        assert_eq!(sim.wire().len(), 3);
        assert_eq!(sim.wire()[1].data, vec![0x21]);
        assert_eq!(sim.wire()[1].data.len(), 1);
    }

    #[test]
    fn dropped_cf_is_missing_from_wire_and_request_fails_safely() {
        let mut sim = fault_sim();
        sim.skip_send_fault(); // FF
        sim.push_send_fault(SendFault::Drop); // CF1 dropped silently
        sim.inject_raw(0x7E8, false, vec![0x30, 0, 0]);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client
            .write_did(0x7E0, 0x1234, &[0xAA; 16])
            .unwrap_err();
        assert_eq!(err, Error::Timeout);
        drop(client);
        assert_eq!(sim.attempted().len(), 3);
        assert_eq!(sim.wire().len(), 2);
        assert_eq!(sim.wire()[0].data[0] >> 4, 1);
        assert_eq!(sim.wire()[1].data[0] >> 4, 2);
        assert_eq!(sim.wire()[1].data[0] & 0x0F, 2);
    }

    #[test]
    fn truncated_or_dropped_multi_frame_response_is_rejected_safely() {
        // Response FF arrives, then recv disconnects before CF.
        let mut sim = fault_sim();
        let response = [0x62, 0xF1, 0x90, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let encoded = isotp::encode_frames(&response).unwrap();
        sim.inject_raw(0x7E8, false, encoded[0].clone());
        sim.inject_recv_disconnect();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client.read_did(0x7E0, 0xF190).unwrap_err();
        assert!(matches!(err, Error::Io(_)));

        // Response FF arrives, then bus goes silent.
        let mut sim = fault_sim();
        sim.inject_raw(0x7E8, false, encoded[0].clone());
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client.read_did(0x7E0, 0xF190).unwrap_err();
        assert_eq!(err, Error::Timeout);

        // Response FF arrives, a too-short CF arrives, then disconnect.
        let mut sim = fault_sim();
        sim.inject_raw(0x7E8, false, encoded[0].clone());
        sim.inject_raw(0x7E8, false, vec![0x21]);
        sim.inject_recv_disconnect();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let err = client.read_did(0x7E0, 0xF190).unwrap_err();
        assert!(matches!(err, Error::Io(_)));
    }

    #[test]
    fn truncated_positive_write_response_is_a_protocol_error() {
        let mut sim = fault_sim();
        sim.inject_raw(0x7E8, false, response_sf(&[0x6E]));
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client.write_did(0x7E0, 0x1234, &[1, 2]).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
    }

    #[test]
    fn mid_write_disconnect_on_29bit_fiat_leaves_no_cf_on_wire() {
        let mut sim = fault_sim();
        sim.push_send_fault(SendFault::DisconnectAfterSend);
        let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
        let err = client
            .write_did(FIAT_TESTER_TO_ECU_ID, 0x1234, &[0x55; 16])
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)));
        drop(client);
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.wire().len(), 1);
        assert!(sim.wire()[0].extended);
        assert_eq!(sim.wire()[0].id, FIAT_TESTER_TO_ECU_ID);
        assert_eq!(sim.wire()[0].data[0] >> 4, 1);
    }

    // ------------------------------------------------------------------
    // 29-bit Fiat TR addressing
    // ------------------------------------------------------------------

    #[test]
    fn fiat_29bit_ids_follow_normal_fixed_direction() {
        assert_eq!(normal_fixed_29bit(0x10, 0xF1), 0x18DA10F1);
        assert_eq!(normal_fixed_29bit(0xF1, 0x10), 0x18DAF110);
        assert_eq!(FIAT_TESTER_TO_ECU_ID, 0x18DA10F1);
        assert_eq!(FIAT_ECU_RESPONSE_ID, 0x18DAF110);
        let req = Frame::for_id(FIAT_TESTER_TO_ECU_ID, vec![0x02, 0x3E, 0x00]);
        let resp = Frame::for_id(FIAT_ECU_RESPONSE_ID, vec![0x02, 0x7E, 0x00]);
        assert!(req.extended && resp.extended);
        assert_eq!(req.id, 0x18DA10F1);
        assert_eq!(resp.id, 0x18DAF110);
    }

    #[test]
    fn fiat_29bit_read_vin_uses_extended_ids_and_multi_frame_response() {
        let vin = b"ZFA35600006000001";
        let mut response = vec![0x62, 0xF1, 0x90];
        response.extend_from_slice(vin);
        assert!(response.len() > 7);

        let mut sim = fault_sim();
        sim.inject_iso_tp_response(FIAT_ECU_RESPONSE_ID, &response)
            .unwrap();
        let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
        let (resp_id, data) = client
            .request_with_id(FIAT_TESTER_TO_ECU_ID, &[0x22, 0xF1, 0x90])
            .unwrap();
        assert_eq!(resp_id, 0x18DAF110);
        assert_eq!(data, response);
        drop(client);
        // Original request + one tester Flow Control CTS for the multi-frame
        // response.
        assert_eq!(sim.attempted().len(), 2);
        assert!(sim.attempted().iter().all(|f| f.extended));
        assert_eq!(sim.attempted()[0].id, 0x18DA10F1);
        assert_eq!(sim.attempted()[0].data, response_sf(&[0x22, 0xF1, 0x90]));
        assert_eq!(sim.attempted()[1].id, 0x18DA10F1);
        assert_eq!(sim.attempted()[1].data, vec![0x30, 0x00, 0x00]);
        assert!(sim.attempted().iter().all(|f| f.id != 0x7E0));
    }

    #[test]
    fn fiat_29bit_reads_full_vin_and_blocks_writes_in_real_mode() {
        // Queue two identical multi-frame answers: one consumed by
        // request_with_id, one by read_vin.
        let vin = b"ZFA35600006000001";
        let mut response = vec![0x62, 0xF1, 0x90];
        response.extend_from_slice(vin);
        let mut sim = fault_sim();
        for _ in 0..2 {
            sim.inject_iso_tp_response(FIAT_ECU_RESPONSE_ID, &response)
                .unwrap();
        }
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let (resp_id, _) = client
                .request_with_id(FIAT_TESTER_TO_ECU_ID, &[0x22, 0xF1, 0x90])
                .unwrap();
            assert_eq!(resp_id, FIAT_ECU_RESPONSE_ID);
            assert_eq!(client.read_vin(FIAT_TESTER_TO_ECU_ID).unwrap(), "ZFA35600006000001");
        }
        sim.clear_logs();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.write_did(FIAT_TESTER_TO_ECU_ID, 0x1234, &[1, 2, 3]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.start_routine(FIAT_TESTER_TO_ECU_ID, 0xFF00),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.clear_dtcs(FIAT_TESTER_TO_ECU_ID),
                Err(Error::Blocked(_))
            ));
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
    }

    // ------------------------------------------------------------------
    // Functional 0x7DF multi-ECU response separation
    // ------------------------------------------------------------------

    #[test]
    fn functional_7df_interleaved_multi_ecu_responses_never_merge() {
        let payload_a: Vec<u8> = (0..20u8).map(|i| 0xA0 + i).collect(); // FF+2 CF
        let payload_b: Vec<u8> = (0..12u8).map(|i| 0xB0 + i).collect(); // FF+1 CF
        let payload_c = vec![0xC1, 0xC2, 0x43];
        assert!(payload_a.len() > 7 && payload_b.len() > 7);

        let frames_a: Vec<Frame> = isotp::encode_frames(&payload_a)
            .unwrap()
            .into_iter()
            .map(|d| Frame::standard(0x7E8, d))
            .collect();
        let frames_b: Vec<Frame> = isotp::encode_frames(&payload_b)
            .unwrap()
            .into_iter()
            .map(|d| Frame::standard(0x7E9, d))
            .collect();
        let frame_c = Frame::standard(0x7EA, response_sf(&payload_c));

        // Interleave FF/CF frames from separate ECUs.
        let stream = vec![
            frames_a[0].clone(),
            frames_b[0].clone(),
            frames_a[1].clone(),
            frame_c.clone(),
            frames_b[1].clone(),
            frames_a[2].clone(),
        ];
        let mut collector = MultiEcuResponseCollector::new();
        let mut completed = Vec::new();
        for frame in &stream {
            if let Some(done) = collector.push(frame).unwrap() {
                completed.push(done);
            }
        }
        assert!(collector.is_empty());
        let by_id: BTreeMap<u32, Vec<u8>> = completed.into_iter().collect();
        assert_eq!(by_id.len(), 3);
        assert_eq!(by_id.get(&0x7E8), Some(&payload_a));
        assert_eq!(by_id.get(&0x7E9), Some(&payload_b));
        assert_eq!(by_id.get(&0x7EA), Some(&payload_c));
        // None of the ECU payloads contain the other ECU's data.
        assert!(by_id[&0x7E8].iter().all(|b| (0xA0..=0xB3).contains(b)));
        assert!(by_id[&0x7E9].iter().all(|b| (0xB0..=0xBB).contains(b)));

        let collected = separate_functional_responses(&stream).unwrap();
        let by_id: BTreeMap<u32, Vec<u8>> = collected.into_iter().collect();
        assert_eq!(by_id[&0x7E8], payload_a);
        assert_eq!(by_id[&0x7E9], payload_b);
        assert_eq!(by_id[&0x7EA], payload_c);
    }

    #[test]
    fn functional_collector_rejects_stray_cf_and_incomplete_stream_without_contamination() {
        let mut collector = MultiEcuResponseCollector::new();
        // A matching FF on 0x7E8, then a stray CF on unknown 0x7EB errors
        // without touching 0x7E8's pending buffer.
        let payload_a: Vec<u8> = (0..10u8).collect();
        let frames_a: Vec<Frame> = isotp::encode_frames(&payload_a)
            .unwrap()
            .into_iter()
            .map(|d| Frame::standard(0x7E8, d))
            .collect();
        assert_eq!(collector.push(&frames_a[0]).unwrap(), None);
        let stray = Frame::standard(0x7EB, vec![0x21, 0xFF, 0xFF]);
        assert!(matches!(collector.push(&stray), Err(Error::Protocol(_))));
        assert_eq!(collector.pending_count(), 1);
        let done = collector.push(&frames_a[1]).unwrap().unwrap();
        assert_eq!(done, (0x7E8, payload_a));

        // Sequence error poisons only that id, and a later SF can restart it.
        let bad = Frame::standard(0x7E8, vec![0x10, 0x14, 1, 2, 3, 4, 5, 6]);
        assert_eq!(collector.push(&bad).unwrap(), None);
        let bad_cf = Frame::standard(0x7E8, vec![0x22, 1]);
        assert!(matches!(collector.push(&bad_cf), Err(Error::Protocol(_))));
        let recovered = Frame::standard(0x7E8, response_sf(&[0x41, 0x0C, 0x01]));
        assert_eq!(
            collector.push(&recovered).unwrap(),
            Some((0x7E8, vec![0x41, 0x0C, 0x01]))
        );

        // Incomplete multi-frame is reported as an error by collect_all.
        let incomplete = vec![Frame::standard(0x7E9, vec![0x10, 0x14, 1, 2, 3, 4, 5, 6])];
        assert!(separate_functional_responses(&incomplete).is_err());
    }

    #[test]
    fn obd_functional_7df_sends_broadcast_and_returns_one_clean_ecu_response() {
        let mut sim = fault_sim();
        // Three ECUs answer the functional Mode 01 PID 0C request with
        // different engine speeds. UdsClient must return one intact message.
        sim.inject_raw(0x7E8, false, response_sf(&[0x41, 0x0C, 0x1A, 0xF8]));
        sim.inject_raw(0x7E9, false, response_sf(&[0x41, 0x0C, 0x0B, 0xB8]));
        sim.inject_raw(0x7EA, false, response_sf(&[0x41, 0x0C, 0x00, 0x00]));
        let mut obd = ObdClient::new(&mut sim, SafetyMode::RealReadOnly);
        assert_eq!(obd.request_id(), OBD_FUNCTIONAL_ID);
        let raw = obd.read_pid_raw(0x0C).unwrap();
        assert_eq!(raw, vec![0x1A, 0xF8]);
        let reading = obd.read_pid(0x0C).unwrap();
        assert!((reading.value.unwrap() - 750.0).abs() < 1e-6);
        drop(obd);
        assert_eq!(sim.attempted().len(), 2);
        assert!(sim.attempted().iter().all(|f| f.id == 0x7DF && !f.extended));
        assert_eq!(sim.attempted()[0].data, response_sf(&[0x01, 0x0C]));
        // Leftover responses from other ECUs were not merged into the first.
        assert_eq!(sim.queued_rx(), 1);
    }

    // ------------------------------------------------------------------
    // Exhaustive RealReadOnly bypass negative tests
    // ------------------------------------------------------------------

    #[test]
    fn uds_real_readonly_blocks_every_disallowed_sid_before_transport() {
        let mut sim = fault_sim();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            for sid in 0u8..=255 {
                let allowed = matches!(
                    sid,
                    0x01 | 0x02
                        | 0x03
                        | 0x06
                        | 0x07
                        | 0x09
                        | 0x0A
                        | 0x10
                        | 0x19
                        | 0x21
                        | 0x22
                        | 0x29
                        | 0x3E
                );
                assert_eq!(client.mode().allows(sid), allowed, "SID 0x{sid:02X}");
                assert_eq!(
                    SafetyMode::RealReadOnly.allows(sid),
                    allowed,
                    "SID 0x{sid:02X}"
                );
                if !allowed {
                    let result = client.request_with_id(0x7E0, &[sid, 0x00, 0x00]);
                    assert!(
                        matches!(result, Err(Error::Blocked(_))),
                        "SID 0x{sid:02X} must be Blocked before send, got {result:?}"
                    );
                }
            }
            // 0x10 is allowed only for default (0x01) / extended (0x03)
            // reading sessions; programming/bootloader session 0x02 must
            // always be blocked before any frame is sent.
            let result = client.request_with_id(0x7E0, &[0x10, 0x02, 0x00]);
            assert!(
                matches!(result, Err(Error::Blocked(_))),
                "0x10 0x02 programming session must be Blocked, got {result:?}"
            );
            // 0x29 is allowed in RealReadOnly only for the exact 0x29 0x08
            // AuthenticationConfiguration probe; every other subfunction is
            // blocked before send.
            assert!(client.mode().allows_request(&[0x29, 0x08]));
            for payload in [
                vec![0x29],
                vec![0x29, 0x00],
                vec![0x29, 0x01],
                vec![0x29, 0x02],
                vec![0x29, 0x03],
                vec![0x29, 0x04],
                vec![0x29, 0x07],
                vec![0x29, 0x08, 0x00],
            ] {
                let result = client.request_with_id(0x7E0, &payload);
                assert!(
                    matches!(result, Err(Error::Blocked(_))),
                    "payload {payload:02X?} must be Blocked before send, got {result:?}"
                );
            }
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        assert_eq!(sim.recv_calls(), 0);
    }

    #[test]
    fn uds_real_readonly_allows_default_and_extended_session_but_blocks_programming() {
        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x50, 0x03]).unwrap();
        sim.inject_iso_tp_response(0x7E8, &[0x50, 0x01]).unwrap();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            client.diagnostic_session_control(0x7E0, 0x03).unwrap();
            client.diagnostic_session_control(0x7E0, 0x01).unwrap();
            for sub in [0x02u8, 0x04, 0xFF] {
                let result = client.diagnostic_session_control(0x7E0, sub);
                assert!(
                    matches!(result, Err(Error::Blocked(_))),
                    "0x10 0x{sub:02X} must be Blocked, got {result:?}"
                );
            }
            // SecurityAccess and writes remain blocked.
            assert!(matches!(
                client.security_access(0x7E0, 0x01, |_| vec![0]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.write_did(0x7E0, 0x1234, &[1, 2, 3]),
                Err(Error::Blocked(_))
            ));
        }
        // Exactly the two allowed sessions reached the transport; the
        // blocked session/write attempts sent zero frames.
        assert_eq!(sim.attempted().len(), 2);
        assert_eq!(sim.attempted()[0].data, response_sf(&[0x10, 0x03]));
        assert_eq!(sim.attempted()[1].data, response_sf(&[0x10, 0x01]));
        assert_eq!(sim.recv_calls(), 2);
    }

    #[test]
    fn uds_real_readonly_blocks_all_named_write_control_helpers() {
        let mut sim = fault_sim();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let req = 0x7E0;
            macro_rules! blocked {
                ($expr:expr, $label:literal) => {
                    let result = $expr;
                    assert!(
                        matches!(result, Err(Error::Blocked(_))),
                        "{} must be Blocked, got {:?}",
                        $label,
                        result
                    );
                };
            }
            blocked!(client.diagnostic_session_control(req, 0x02), "0x10 02");
            blocked!(
                client.security_access(req, 0x01, |_| vec![0]),
                "0x27 seed"
            );
            blocked!(client.security_access_auto(req, 0x01), "0x27 auto");
            blocked!(
                client.write_did(req, 0x1234, &[1, 2, 3]),
                "0x2E write"
            );
            blocked!(client.start_routine(req, 0xFF00), "0x31 start");
            blocked!(client.stop_routine(req, 0xFF00), "0x31 stop");
            blocked!(client.routine_control(req, 0x03, 0xFF00, &[]), "0x31 result");
            blocked!(client.clear_dtcs(req), "0x14 clear");
            blocked!(client.ecu_reset(req, 0x01), "0x11 reset");
            blocked!(
                client.input_output_control(req, 0xF004, 0x03, &[1]),
                "0x2F io control"
            );
            blocked!(client.control_dtc_setting(req, 0x02), "0x85 dtc setting");
            blocked!(client.communication_control(req, 0x00, 0x03), "0x28 comm");
            blocked!(
                client.request(req, &[0x04, 0xFF, 0x00]),
                "OBD 0x04 raw"
            );
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        assert_eq!(sim.recv_calls(), 0);
    }

    #[test]
    fn uds_simulation_control_is_a_negative_control_for_bypass_test() {
        let mut sim = fault_sim();
        sim.inject_iso_tp_response(0x7E8, &[0x6E, 0x12, 0x34]).unwrap();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::Simulation);
            client.write_did(0x7E0, 0x1234, &[0xAA, 0xBB]).unwrap();
        }
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.attempted()[0].data[1], 0x2E);

        let mut sim = fault_sim();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.write_did(0x7E0, 0x1234, &[0xAA, 0xBB]),
                Err(Error::Blocked(_))
            ));
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
    }

    #[test]
    fn obd_raw_and_helpers_block_writes_in_real_readonly_without_wire_frames() {
        let mut sim = fault_sim();
        {
            let mut obd = ObdClient::new(&mut sim, SafetyMode::RealReadOnly);
            let raw_write_payloads: &[&[u8]] = &[
                &[0x04],
                &[0x04, 0x00],
                &[0x2E, 0xF1, 0x99, 0x01],
                &[0x14, 0xFF, 0xFF, 0xFF],
                &[0x31, 0x01, 0xFF, 0x00],
                &[0x2F, 0xF0, 0x04, 0x03, 0x01],
                &[0x11, 0x01],
                &[0x10, 0x02],
                &[0x27, 0x01],
                &[0x85, 0x02],
                &[0x28, 0x00, 0x03],
            ];
            for payload in raw_write_payloads {
                assert!(
                    matches!(obd.raw_request(payload), Err(Error::Blocked(_))),
                    "OBD raw payload {payload:02X?} must be Blocked"
                );
            }
            assert!(matches!(obd.clear_dtcs(), Err(Error::Blocked(_))));
            assert_eq!(obd.raw_request(&[]), Err(Error::Protocol("empty OBD request".into())));
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        assert_eq!(sim.recv_calls(), 0);

        // Same via a physical request id client (0x7E0 instead of 0x7DF).
        let mut sim = fault_sim();
        {
            let mut obd = ObdClient::with_request_id(&mut sim, SafetyMode::RealReadOnly, 0x7E0);
            assert!(matches!(
                obd.raw_request(&[0x04]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                obd.raw_request(&[0x2E, 0xF1, 0x90, 0x00]),
                Err(Error::Blocked(_))
            ));
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
    }

    #[test]
    fn macro_runner_real_readonly_blocks_all_write_steps_before_transport() {
        let macro_json = r#"{
          "name": "write attack macro",
          "request_id": "0x7E0",
          "steps": [
            {"name": "session", "tx": "10 03", "allow_failure": true},
            {"name": "seed", "tx": "27 01", "allow_failure": true},
            {"name": "write did", "tx": "2E F1 99 DE AD BE EF", "allow_failure": true},
            {"name": "routine", "tx": "31 01 FF 00", "allow_failure": true},
            {"name": "io control", "tx": "2F F0 04 03 01", "allow_failure": true},
            {"name": "clear dtcs", "tx": "14 FF FF FF", "allow_failure": true},
            {"name": "reset", "tx": "11 01", "allow_failure": true},
            {"name": "dtc setting", "tx": "85 02", "allow_failure": true},
            {"name": "comm control", "tx": "28 00 03", "allow_failure": true},
            {"name": "obd clear", "tx": "04", "allow_failure": true}
          ]
        }"#;
        let m = Macro::parse(macro_json).unwrap();
        assert_eq!(m.steps.len(), 10);
        let mut sim = fault_sim();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let run = run_macro(&mut client, &m, 0x7E0);
            assert!(!run.passed);
            assert_eq!(run.steps.len(), 10);
            for step in &run.steps {
                assert!(!step.ok, "{} unexpectedly passed", step.name);
                if step.name == "session" {
                    // 0x10 0x03 is an allowed reading session; the scripted
                    // transport has no reply, so it fails with timeout, not
                    // a safety block.
                    assert_eq!(
                        step.error.as_deref(),
                        Some("timeout: no response from ECU"),
                        "session: {:?}",
                        step.error
                    );
                } else {
                    assert!(
                        step.error.as_deref().unwrap_or("").contains("blocked"),
                        "{} expected blocked error, got {:?}",
                        step.name,
                        step.error
                    );
                }
                assert!(step.response.is_none());
            }
        }
        // Only the allowed session request reached the transport; every
        // write/control/clear/reset step sent zero frames.
        assert_eq!(sim.attempted().len(), 1);
        assert_eq!(sim.attempted()[0].data, response_sf(&[0x10, 0x03]));
        assert_eq!(sim.wire().len(), 1);
        assert_eq!(sim.recv_calls(), 1);
    }

    #[test]
    fn macro_runner_real_readonly_read_macro_still_reaches_wire() {
        let m = Macro::parse(
            r#"{"steps":[
                {"name":"read vin","tx":"22 F1 90","expect_prefix":"62 F1 90"},
                {"name":"write attempt","tx":"2E F1 99 00","allow_failure":true},
                {"name":"read again","tx":"22 F1 90","expect_prefix":"62 F1 90"}
            ]}"#,
        )
        .unwrap();
        let mut sim = fault_sim();
        for _ in 0..2 {
            sim.inject_iso_tp_response(0x7E8, &[0x62, 0xF1, 0x90, 0xAA])
                .unwrap();
        }
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let run = run_macro(&mut client, &m, 0x7E0);
            assert_eq!(run.steps.len(), 3);
            assert!(run.steps[0].ok);
            assert!(!run.steps[1].ok);
            assert!(run.steps[1].error.as_deref().unwrap().contains("blocked"));
            assert!(run.steps[2].ok);
        }
        assert_eq!(sim.attempted().len(), 2);
        assert!(sim.attempted().iter().all(|f| f.data[1] == 0x22));
        assert_eq!(sim.attempted()[0].data, response_sf(&[0x22, 0xF1, 0x90]));
        assert!(sim.attempted().iter().all(|f| f.data[1] != 0x2E));
    }

    #[test]
    fn macro_runner_malformed_inputs_and_hex_parser_never_panic() {
        let bad_hex = [
            "", " ", "0", "0x", "0x1", "1G", "GG", "1 2 3", "0x10 0x0", "22 F1 90 Z",
        ];
        for text in bad_hex {
            assert!(
                macro_runner::parse_hex(text, "tx").is_err(),
                "expected bad hex error for {text:?}"
            );
        }
        let bad_macros = [
            "[]",
            "{}",
            r#"{"steps":[]}"#,
            r#"{"steps":[{}]}"#,
            r#"{"steps":[{"tx":"2E F"}]}"#,
            r#"{"steps":[{"tx":"2E ZZ"}]}"#,
            r#"{"steps":[{"tx":"22 ${}"}]}"#,
            r#"{"steps":[{"tx":"22 ${seed"}]}"#,
            r#"{"steps":[{"tx":"22 ${seed[x]}"}]}"#,
            r#"{"steps":[{"delay_ms":1,"expect":"50"}]}"#,
            r#"{"steps":[{"tx":"22 00","delay_ms":-1}]}"#,
            r#"{"steps":[{"tx":"22 00","expect_min_len":-1}]}"#,
            r#"{"steps":[{"tx":"22 00","save":""}]}"#,
            r#"{"steps":[{"tx":123}]}"#,
            r#"{"steps":"nope"}"#,
            r#"{"steps":[{"tx":"22 00"}],"ecu":-1}"#,
            "\u{0}\u{1}\u{2}",
        ];
        for text in bad_macros {
            assert!(
                Macro::parse(text).is_err(),
                "expected malformed macro rejection for {text:?}"
            );
        }
    }

    #[test]
    fn kwp_real_readonly_blocks_clear_before_any_link_bytes() {
        struct TestKwpLink {
            sent: Vec<Vec<u8>>,
            responses: VecDeque<Result<Vec<u8>>>,
            recv_calls: usize,
            fail_send: Option<Error>,
        }
        impl KwpLink for TestKwpLink {
            fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
                self.sent.push(bytes.to_vec());
                if let Some(err) = self.fail_send.take() {
                    return Err(err);
                }
                Ok(())
            }
            fn recv_bytes(&mut self) -> Result<Vec<u8>> {
                self.recv_calls += 1;
                self.responses
                    .pop_front()
                    .unwrap_or(Err(Error::Timeout))
            }
        }

        // Exhaustive KWP SID allowlist.
        for sid in 0u8..=255 {
            let allowed = matches!(sid, 0x10 | 0x81 | 0x18 | 0x21 | 0x3E);
            assert_eq!(
                kwp::kwp_allows(SafetyMode::RealReadOnly, sid),
                allowed,
                "KWP SID 0x{sid:02X}"
            );
        }

        let mut link = TestKwpLink {
            sent: Vec::new(),
            responses: VecDeque::new(),
            recv_calls: 0,
            fail_send: None,
        };
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            assert!(matches!(client.clear_dtcs(), Err(Error::Blocked(_))));
        }
        assert!(link.sent.is_empty());
        assert_eq!(link.recv_calls, 0);

        // Read-only KWP service still transmits in real mode.
        let response = kwp::encode_kwp_frame(0xF1, 0x33, &[0x61, 0x00, 0x01, 0x42]).unwrap();
        let mut link = TestKwpLink {
            sent: Vec::new(),
            responses: VecDeque::from([Ok(response)]),
            recv_calls: 0,
            fail_send: None,
        };
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            let data = client.read_data(0x0001).unwrap();
            assert_eq!(data, vec![0x42]);
        }
        assert_eq!(link.sent.len(), 1);
        let (target, source, payload) = kwp::decode_kwp_frame(&link.sent[0]).unwrap();
        assert_eq!((target, source), (0x33, 0xF1));
        assert_eq!(payload, vec![0x21, 0x00, 0x01]);

        // Malformed KWP response frames never panic.
        let malformed_frames: Vec<Vec<u8>> = vec![
            vec![],
            vec![0x80],
            vec![0x80, 0x00, 0x00, 0x00],
            vec![0x40, 0x00, 0x00, 0x00, 0x00],
            vec![0x83, 0x33, 0xF1, 0x58, 0x00, 0x00],
            {
                let mut f = kwp::encode_kwp_frame(0xF1, 0x33, &[0x58, 0x00]).unwrap();
                *f.last_mut().unwrap() ^= 0xFF;
                f
            },
            kwp::encode_kwp_frame(0xF1, 0x34, &[0x58, 0x00]).unwrap(),
            kwp::encode_kwp_frame(0xF1, 0x33, &[0x7F, 0x18, 0x22]).unwrap(),
            kwp::encode_kwp_frame(0xF1, 0x33, &[0x7F, 0x18]).unwrap(),
        ];
        for frame in malformed_frames {
            let _ = kwp::decode_kwp_frame(&frame);
            let mut link = TestKwpLink {
                sent: Vec::new(),
                responses: VecDeque::from([Ok(frame)]),
                recv_calls: 0,
                fail_send: None,
            };
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            assert!(
                client.read_dtcs().is_err(),
                "malformed KWP response must not succeed"
            );
        }

        // Wrong identifier / malformed response through client.
        let mut link = TestKwpLink {
            sent: Vec::new(),
            responses: VecDeque::from([Ok(kwp::encode_kwp_frame(
                0xF1,
                0x33,
                &[0x61, 0x99, 0x99, 0x00],
            )
            .unwrap())]),
            recv_calls: 0,
            fail_send: None,
        };
        {
            let mut client = KwpClient::new(&mut link, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.read_data(0x0001),
                Err(Error::Protocol(_))
            ));
        }
        assert_eq!(link.sent.len(), 1);

        // Simulated send disconnect returns Io and does not panic.
        let mut link = TestKwpLink {
            sent: Vec::new(),
            responses: VecDeque::new(),
            recv_calls: 0,
            fail_send: Some(Error::Io("injected kwp disconnect".into())),
        };
        let mut client = KwpClient::new(&mut link, SafetyMode::Simulation);
        assert!(matches!(client.clear_dtcs(), Err(Error::Io(_))));
    }

    #[test]
    fn kwp1281_real_readonly_blocks_delete_title_before_line_calls() {
        struct SpyLine {
            wakeups: usize,
            writes: Vec<u8>,
            reads: usize,
            write_calls: usize,
            fail_write_at: Option<usize>,
            read_queue: VecDeque<Result<u8>>,
            last_written: u8,
        }
        impl Kwp1281Line for SpyLine {
            fn wake_up(&mut self, _address: u8) -> Result<()> {
                self.wakeups += 1;
                Ok(())
            }
            fn write_byte(&mut self, byte: u8) -> Result<()> {
                self.write_calls += 1;
                if self.fail_write_at == Some(self.write_calls) {
                    return Err(Error::Io("injected kwp1281 write disconnect".into()));
                }
                self.writes.push(byte);
                self.last_written = byte;
                Ok(())
            }
            fn read_byte(&mut self) -> Result<u8> {
                self.reads += 1;
                if let Some(queued) = self.read_queue.pop_front() {
                    queued
                } else {
                    Ok(!self.last_written)
                }
            }
        }

        // Exhaustive KWP1281 block-title allowlist.
        let allowed_titles = [0x00u8, 0x06, 0x07, 0x09, 0x12, 0x29];
        for title in 0u8..=255 {
            assert_eq!(
                kwp1281::kwp1281_allows(SafetyMode::RealReadOnly, title),
                allowed_titles.contains(&title),
                "KWP1281 title 0x{title:02X}"
            );
        }
        assert!(!kwp1281::kwp1281_allows(
            SafetyMode::RealReadOnly,
            TITLE_FAULT_CODES_DELETE
        ));

        let mut line = SpyLine {
            wakeups: 0,
            writes: Vec::new(),
            reads: 0,
            write_calls: 0,
            fail_write_at: None,
            read_queue: VecDeque::new(),
            last_written: 0,
        };
        {
            let mut client = Kwp1281Client::new(&mut line, SafetyMode::RealReadOnly);
            assert_eq!(
                client.mode(),
                SafetyMode::RealReadOnly
            );
            assert!(matches!(
                client.clear_fault_codes(),
                Err(Error::Blocked(_))
            ));
        }
        // The safety gate fires before wake-up, encode or any wire byte.
        assert_eq!(line.wakeups, 0);
        assert!(line.writes.is_empty());
        assert_eq!(line.write_calls, 0);
        assert_eq!(line.reads, 0);

        // Simulation mode negative control: delete block is actually written
        // (proving the spy would see it if the gate were bypassed).
        let mut line = SpyLine {
            wakeups: 0,
            writes: Vec::new(),
            reads: 0,
            write_calls: 0,
            fail_write_at: None,
            read_queue: VecDeque::new(),
            last_written: 0,
        };
        {
            let mut client = Kwp1281Client::new(&mut line, SafetyMode::Simulation);
            // send_block writes the block, then receive_blocks hits timeout on
            // the first read; the bytes written already include title 0x05.
            let _ = client.clear_fault_codes();
        }
        assert!(line.writes.len() >= 3);
        assert_eq!(line.writes[0], 0x03);
        assert_eq!(line.writes[2], TITLE_FAULT_CODES_DELETE);

        // Mid-write disconnect on the second byte return Io, no panic.
        let mut line = SpyLine {
            wakeups: 0,
            writes: Vec::new(),
            reads: 0,
            write_calls: 0,
            fail_write_at: Some(2),
            read_queue: VecDeque::new(),
            last_written: 0,
        };
        {
            let mut client = Kwp1281Client::new(&mut line, SafetyMode::Simulation);
            let err = client.clear_fault_codes().unwrap_err();
            assert!(matches!(err, Error::Io(_)));
        }
        assert_eq!(line.write_calls, 2);
        assert_eq!(line.writes.len(), 1);

        // Connect with a bad sync byte returns Protocol, no panic.
        let mut line = SpyLine {
            wakeups: 0,
            writes: Vec::new(),
            reads: 0,
            write_calls: 0,
            fail_write_at: None,
            read_queue: VecDeque::from([Ok(0x00)]),
            last_written: 0,
        };
        {
            let mut client = Kwp1281Client::new(&mut line, SafetyMode::RealReadOnly);
            assert!(matches!(
                client.connect(kwp1281::ADDR_ENGINE),
                Err(Error::Protocol(_))
            ));
        }
        assert_eq!(line.wakeups, 1);
        assert!(line.writes.is_empty());

        // Malformed KWP1281 parser inputs never panic.
        let corpus: Vec<Vec<u8>> = vec![
            vec![],
            vec![0x03],
            vec![0x03, 0x00, 0x09, 0x03],
            vec![0x05, 0x00, 0x09, 0x03],
            vec![0xFF, 0x00, 0x09, 0x03],
            vec![0x03, 0x00, 0x09, 0x04],
        ];
        for bytes in corpus {
            let _ = kwp1281::parse_block(&bytes);
            let _ = kwp1281::parse_fault_codes(&bytes);
            let _ = kwp1281::parse_group_values(&bytes);
        }
        assert!(kwp1281::parse_block(&[0x03, 0x00, 0x09, 0x03]).is_ok());
        assert!(kwp1281::parse_fault_codes(&[0x01, 0x02]).is_err());
        assert!(kwp1281::parse_group_values(&[0x01, 0x02]).is_err());
    }

    #[test]
    fn actuation_real_readonly_blocks_every_catalog_entry_on_every_brand() {
        assert_eq!(
            actuator_by_id("fuel-pump").unwrap().id,
            "fuel-pump"
        );
        let mut sim = fault_sim();
        let mut blocked = 0usize;
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            for brand in BRANDS {
                let actuators = actuators_for_brand(brand);
                assert!(!actuators.is_empty(), "{} has no actuators", brand.id);
                for actuator in actuators {
                    for command in ["on", "off", "release", "reset", "freeze"] {
                        let result = run_actuation(&mut client, brand, actuator, command, None);
                        assert!(
                            matches!(result, Err(Error::Blocked(_))),
                            "{} {} on {} must be Blocked, got {:?}",
                            actuator.id,
                            command,
                            brand.id,
                            result
                        );
                        blocked += 1;
                    }
                }
            }
        }
        assert!(blocked >= BRANDS.len() * 10);
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        assert_eq!(sim.recv_calls(), 0);
    }

    #[test]
    fn doip_real_readonly_blocks_writes_while_reads_use_loopback() {
        let brand: &'static BrandProfile = brand_by_id("renault").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_doip_one(stream, brand)
        });
        let doip = DoipTransport::connect(&addr, brand).unwrap();
        let mut sim = FaultTransport::new(doip);
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        }
        assert!(!sim.attempted().is_empty());
        sim.clear_logs();
        {
            let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
            let req = brand.ecus[0].request_id;
            assert!(matches!(
                client.diagnostic_session_control(req, 0x02),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.security_access(req, 0x01, |_| vec![0]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.write_did(req, 0x1234, &[1, 2, 3, 4]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.start_routine(req, 0xFF00),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.clear_dtcs(req),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.ecu_reset(req, 0x01),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                client.input_output_control(req, 0xF004, 0x03, &[1]),
                Err(Error::Blocked(_))
            ));
        }
        {
            let mut obd = ObdClient::new(&mut sim, SafetyMode::RealReadOnly);
            assert!(matches!(obd.clear_dtcs(), Err(Error::Blocked(_))));
            assert!(matches!(
                obd.raw_request(&[0x04]),
                Err(Error::Blocked(_))
            ));
            assert!(matches!(
                obd.raw_request(&[0x2E, 0xF1, 0x90, 0x00]),
                Err(Error::Blocked(_))
            ));
        }
        assert!(sim.attempted().is_empty());
        assert!(sim.wire().is_empty());
        drop(sim);
        let serve_result = handle.join().expect("doip server thread panicked");
        assert!(serve_result.is_ok(), "doip server ended: {serve_result:?}");
    }

    #[test]
    fn doip_server_rejects_malformed_packets_without_panicking() {
        fn probe(bytes: Vec<u8>) -> Result<()> {
            let brand: &'static BrandProfile = brand_by_id("renault").unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let (done_tx, done_rx) = mpsc::channel();
            let handle = thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .ok();
                let result = serve_doip_one(stream, brand);
                let _ = done_tx.send(());
                result
            });
            let mut client = TcpStream::connect(addr).unwrap();
            client
                .set_write_timeout(Some(Duration::from_secs(2)))
                .ok();
            client.write_all(&bytes).unwrap();
            let _ = client.shutdown(Shutdown::Write);
            // The server must finish promptly (no hang on malformed header).
            let _ = done_rx.recv_timeout(Duration::from_secs(3));
            drop(client);
            handle.join().expect("doip server panicked")
        }

        // Bad protocol version/inverse.
        assert!(probe(vec![0x01, 0xFE, 0x80, 0x01, 0, 0, 0, 0]).is_err());
        // Oversized payload length must be rejected before allocation.
        assert!(probe(vec![0x02, 0xFD, 0x80, 0x01, 0xFF, 0xFF, 0xFF, 0xFF]).is_err());
        // Truncated body / clean EOF must not panic either.
        let _ = probe(vec![0x02, 0xFD, 0x80, 0x01, 0x00, 0x00, 0x00, 0x64, 0x00]);
        let _ = probe(vec![]);
    }

    // ------------------------------------------------------------------
    // Deterministic malformed-corpus fuzzing (no panics)
    // ------------------------------------------------------------------

    #[test]
    fn deterministic_malformed_corpus_never_panics() {
        let mut state: u32 = 0x1234_5678;
        let mut next_byte = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state & 0xFF) as u8
        };

        let mut corpus: Vec<Vec<u8>> = Vec::new();
        for len in 0..=72usize {
            corpus.push(vec![0x00; len]);
            corpus.push(vec![0xFF; len]);
            corpus.push((0..len).map(|i| (i & 0xFF) as u8).collect());
            corpus.push((0..len).map(|_| next_byte()).collect());
            corpus.push((0..len).map(|_| next_byte()).collect());
        }
        // Hand-crafted tricky headers.
        corpus.extend([
            vec![0x00],
            vec![0x00, 0x3E],
            vec![0x00, 0x3F],
            vec![0x00, 0xFF],
            vec![0x0F],
            vec![0x10],
            vec![0x10, 0x00],
            vec![0x10, 0x00, 0xFF, 0xFF, 0xFF, 0xFF],
            vec![0x2F],
            vec![0x2F, 0xFF],
            vec![0x30],
            vec![0x30, 0xFF],
            vec![0x3F, 0xFF, 0xFF],
        ]);

        for data in &corpus {
            let _ = classify_isotp_pdu(data);
            let _ = isotp::decode_single_frame(data);
            let _ = isotp::decode_flow_control(data);
            let _ = isotp::encode_single_frame(data);
            let _ = isotp::encode_frames(data);
            let _ = isotp::encode_frames_fd(data);
            let mut reassembler = Reassembler::new();
            let _ = reassembler.push(data);
            let _ = kwp::decode_kwp_frame(data);
            let _ = kwp::encode_kwp_frame(0x33, 0xF1, data);
            let _ = kwp1281::parse_block(data);
            let _ = kwp1281::parse_fault_codes(data);
            let _ = kwp1281::parse_group_values(data);
        }

        // Random raw frames fed through UdsClient (both 11-bit and 29-bit
        // request ids) must never panic; errors/ok are both acceptable.
        for data in corpus.iter().take(160) {
            for id in [0x7E0u32, 0x18DA10F1] {
                let mut sim = fault_sim();
                sim.inject_raw(0x7E8, false, data.clone());
                let mut client = UdsClient::new(&mut sim, SafetyMode::RealReadOnly);
                let _ = client.request_with_id(id, &[0x22, 0xF1, 0x90]);
            }
        }

        // Sensor decode table must tolerate every type byte.
        for t in 0u8..=255 {
            for &(a, b) in &[(0u8, 0u8), (1, 255), (255, 0), (255, 255)] {
                let reading = kwp1281::SensorValue {
                    sensor_type: t,
                    a,
                    b,
                }
                .decode();
                assert!(!reading.text.is_empty());
            }
        }
    }
}
