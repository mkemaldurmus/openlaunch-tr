//! Diagnostics over IP (DoIP, ISO 13400-2) over a plain std TCP socket.
//!
//! Modern vehicles (VAG MQB/MEB, BMW F/G series, Mercedes) expose UDS over
//! Ethernet instead of CAN. The wire protocol is a small TCP framing layer:
//! an 8-byte header (protocol version `0x02`, inverse version `0xFD`, message
//! type, payload length) followed by message-type-specific payloads.
//!
//! [`DoipTransport`] adapts DoIP to the crate's frame-oriented
//! [`Transport`] trait so every existing UDS/OBD command works unchanged:
//! outgoing ISO-TP frames are reassembled into one UDS payload and sent as a
//! DoIP diagnostic message (`0x8001`); synthetic Flow Control frames are
//! returned for multi-frame sends, and DoIP responses are re-framed as
//! ISO-TP for the UDS client.
//!
//! [`serve_doip_one`] / [`serve_doip_listener`] implement the vehicle side on
//! top of the in-memory simulator, giving a full loopback lab on any OS.

use crate::brands::BrandProfile;
use crate::isotp::{encode_flow_control, encode_frames, Reassembler};
use crate::sim::MockTransport;
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// Protocol version byte (ISO 13400-2 default) and its inverse.
pub const PROTOCOL_VERSION: u8 = 0x02;
const PROTOCOL_VERSION_INVERSE: u8 = 0xFD;

/// Vehicle announcement.
pub const MSG_VEHICLE_ANNOUNCEMENT: u16 = 0x0001;
/// VehicleIdentificationRequest / entity status response pair.
pub const MSG_ENTITY_STATUS_REQUEST: u16 = 0x0003;
pub const MSG_ENTITY_STATUS_RESPONSE: u16 = 0x0004;
/// Routing activation request / response pair.
pub const MSG_ROUTING_ACTIVATION_REQUEST: u16 = 0x0005;
pub const MSG_ROUTING_ACTIVATION_RESPONSE: u16 = 0x0006;
/// Alive check request / response pair.
pub const MSG_ALIVE_CHECK_REQUEST: u16 = 0x0007;
pub const MSG_ALIVE_CHECK_RESPONSE: u16 = 0x0008;
/// Diagnostic message, positive ACK and negative ACK.
pub const MSG_DIAGNOSTIC_MESSAGE: u16 = 0x8001;
pub const MSG_DIAGNOSTIC_MESSAGE_ACK: u16 = 0x8002;
pub const MSG_DIAGNOSTIC_MESSAGE_NACK: u16 = 0x8003;

/// Logical address of the diagnostic tester (client) side.
pub const TESTER_LOGICAL_ADDRESS: u16 = 0x0E00;

/// Logical address assigned to the brand-pack ECU at `index`
/// (`0x100`, `0x110`, `0x120`, ...). The virtual DoIP gateway answers for
/// every ECU in the pack on its own logical address.
pub fn ecu_logical_address(index: usize) -> u16 {
    0x0100 + (index as u16) * 0x10
}

/// Brand-pack ECU index for a logical address, if it belongs to the pack.
pub fn ecu_index_for_logical(brand: &BrandProfile, logical: u16) -> Option<usize> {
    (0..brand.ecus.len()).find(|&i| ecu_logical_address(i) == logical)
}

const MAX_PAYLOAD: usize = 1_000_000;

fn io_error(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock {
        Error::Timeout
    } else {
        Error::Io(format!("doip: {e}"))
    }
}

fn write_packet(stream: &mut TcpStream, msg_type: u16, payload: &[u8]) -> Result<()> {
    let mut header = [0u8; 8];
    header[0] = PROTOCOL_VERSION;
    header[1] = PROTOCOL_VERSION_INVERSE;
    header[2] = (msg_type >> 8) as u8;
    header[3] = (msg_type & 0xFF) as u8;
    header[4..8].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    stream.write_all(&header).map_err(io_error)?;
    stream.write_all(payload).map_err(io_error)?;
    stream.flush().map_err(io_error)
}

fn read_exact(stream: &mut TcpStream, buf: &mut [u8]) -> Result<()> {
    stream.read_exact(buf).map_err(io_error)
}

/// Read one DoIP packet: returns `(message_type, payload)`.
fn read_packet(stream: &mut TcpStream) -> Result<(u16, Vec<u8>)> {
    let mut header = [0u8; 8];
    read_exact(stream, &mut header)?;
    if header[0] != PROTOCOL_VERSION || header[1] != PROTOCOL_VERSION_INVERSE {
        return Err(Error::Protocol(format!(
            "bad DoIP header version/inverse: {:02X} {:02X}",
            header[0], header[1]
        )));
    }
    let msg_type = u16::from_be_bytes([header[2], header[3]]);
    let len = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > MAX_PAYLOAD {
        return Err(Error::Protocol(format!("DoIP payload too large: {len} bytes")));
    }
    let mut payload = vec![0u8; len];
    read_exact(stream, &mut payload)?;
    Ok((msg_type, payload))
}

/// Vehicle announcement information received during connect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VehicleAnnouncement {
    pub vin: String,
    pub logical_address: u16,
}

/// DoIP client transport: speaks ISO 13400-2 over TCP and adapts it to the
/// frame-oriented [`Transport`] trait used by the UDS/OBD clients.
pub struct DoipTransport {
    stream: TcpStream,
    brand: &'static BrandProfile,
    tester: u16,
    announcement: Option<VehicleAnnouncement>,
    tx_reasm: Reassembler,
    pending: VecDeque<Frame>,
}

impl DoipTransport {
    /// Connect to a DoIP entity (vehicle gateway), optionally consume a
    /// leading vehicle announcement, and perform routing activation with
    /// the default activation type (`0x01`).
    pub fn connect(addr: &str, brand: &'static BrandProfile) -> Result<Self> {
        let mut stream = TcpStream::connect(addr).map_err(io_error)?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;

        // A vehicle announcement (0x0001) may arrive first; accept it if it
        // shows up promptly, otherwise continue without one. VIN is 17
        // bytes followed by the gateway logical address.
        let mut announcement = None;
        if let Ok((msg_type, payload)) = read_packet(&mut stream) {
            if msg_type == MSG_VEHICLE_ANNOUNCEMENT && payload.len() >= 19 {
                let vin = String::from_utf8_lossy(&payload[..17]).trim().to_string();
                let logical_address = u16::from_be_bytes([payload[17], payload[18]]);
                announcement = Some(VehicleAnnouncement { vin, logical_address });
            } else if msg_type != MSG_ROUTING_ACTIVATION_RESPONSE {
                return Err(Error::Protocol(format!(
                    "unexpected first DoIP message 0x{msg_type:04X}"
                )));
            }
            // If we consumed a routing-activation-looking packet it did not
            // come from our request; routing activation below will re-read.
            let _ = msg_type;
        }

        let mut transport = DoipTransport {
            stream,
            brand,
            tester: TESTER_LOGICAL_ADDRESS,
            announcement,
            tx_reasm: Reassembler::new(),
            pending: VecDeque::new(),
        };
        transport.routing_activation()?;
        Ok(transport)
    }

    fn routing_activation(&mut self) -> Result<()> {
        let mut payload = Vec::with_capacity(7);
        payload.extend_from_slice(&self.tester.to_be_bytes());
        payload.push(0x01); // default activation type (ISO-TP over DoIP)
        payload.extend_from_slice(&[0, 0, 0, 0]); // reserved
        write_packet(&mut self.stream, MSG_ROUTING_ACTIVATION_REQUEST, &payload)?;
        // Read until the activation response; skip stray announcements.
        loop {
            let (msg_type, payload) = read_packet(&mut self.stream)?;
            match msg_type {
                MSG_ROUTING_ACTIVATION_RESPONSE => {
                    if payload.len() < 3 {
                        return Err(Error::Protocol(
                            "short routing activation response".into(),
                        ));
                    }
                    let source = u16::from_be_bytes([payload[0], payload[1]]);
                    if source != self.tester {
                        return Err(Error::Protocol(format!(
                            "routing activation response for 0x{source:04X}, expected tester 0x{:04X}",
                            self.tester
                        )));
                    }
                    let code = payload[2];
                    if code == 0x10 {
                        return Ok(());
                    }
                    return Err(Error::Protocol(format!(
                        "routing activation denied, code 0x{code:02X}"
                    )));
                }
                MSG_VEHICLE_ANNOUNCEMENT => continue,
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected DoIP message 0x{other:04X} during routing activation"
                    )))
                }
            }
        }
    }

    /// Vehicle announcement captured during connect, if the server sent one.
    pub fn announcement(&self) -> Option<&VehicleAnnouncement> {
        self.announcement.as_ref()
    }

    /// Tester logical address used on this connection.
    pub fn tester_logical_address(&self) -> u16 {
        self.tester
    }

    /// Alive check (0x0007/0x0008): asks the entity to confirm it is alive.
    pub fn alive_check(&mut self) -> Result<()> {
        write_packet(
            &mut self.stream,
            MSG_ALIVE_CHECK_REQUEST,
            &self.tester.to_be_bytes(),
        )?;
        loop {
            let (msg_type, payload) = read_packet(&mut self.stream)?;
            match msg_type {
                MSG_ALIVE_CHECK_RESPONSE => {
                    if payload.len() < 2 {
                        return Err(Error::Protocol("short alive check response".into()));
                    }
                    return Ok(());
                }
                MSG_VEHICLE_ANNOUNCEMENT | MSG_DIAGNOSTIC_MESSAGE_ACK => continue,
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected DoIP message 0x{other:04X} during alive check"
                    )))
                }
            }
        }
    }

    /// Entity status request (0x0003/0x0004). Returns the entity status
    /// code (0x00 = valid/active).
    pub fn entity_status(&mut self) -> Result<u8> {
        write_packet(&mut self.stream, MSG_ENTITY_STATUS_REQUEST, &[])?;
        loop {
            let (msg_type, payload) = read_packet(&mut self.stream)?;
            match msg_type {
                MSG_ENTITY_STATUS_RESPONSE => {
                    if payload.len() < 3 {
                        return Err(Error::Protocol("short entity status response".into()));
                    }
                    return Ok(payload[2]);
                }
                MSG_VEHICLE_ANNOUNCEMENT | MSG_DIAGNOSTIC_MESSAGE_ACK => continue,
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected DoIP message 0x{other:04X} during entity status"
                    )))
                }
            }
        }
    }

    fn target_for_frame(&self, frame: &Frame) -> Result<(usize, u16)> {
        let idx = if frame.id == 0x7DF {
            // Functional OBD-II addressing goes to the primary ECU.
            Some(0)
        } else {
            self.brand
                .ecus
                .iter()
                .position(|e| e.request_id == frame.id)
        };
        match idx {
            Some(i) => Ok((i, ecu_logical_address(i))),
            None => Err(Error::Protocol(format!(
                "CAN id 0x{:03X} has no DoIP logical address in brand '{}'",
                frame.id, self.brand.id
            ))),
        }
    }

    fn response_id_for_logical(&self, logical: u16) -> Result<u32> {
        match ecu_index_for_logical(self.brand, logical) {
            Some(i) => Ok(self.brand.ecus[i].response_id),
            None => Err(Error::Protocol(format!(
                "DoIP response from unknown logical address 0x{logical:04X}"
            ))),
        }
    }
}

impl Transport for DoipTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        let (idx, target) = self.target_for_frame(frame)?;
        let was_ff = !frame.data.is_empty() && frame.data[0] >> 4 == 1;
        if was_ff {
            // Synthetic Flow Control so the UDS client proceeds with CFs;
            // the real payload travels inside the DoIP diagnostic message.
            let fc = Frame::standard(
                self.brand.ecus[idx].response_id,
                encode_flow_control(0, 0, 0),
            );
            self.pending.push_front(fc);
        }
        let complete = self.tx_reasm.push(&frame.data)?;
        if let Some(payload) = complete {
            let mut packet = Vec::with_capacity(4 + payload.len());
            packet.extend_from_slice(&self.tester.to_be_bytes());
            packet.extend_from_slice(&target.to_be_bytes());
            packet.extend_from_slice(&payload);
            write_packet(&mut self.stream, MSG_DIAGNOSTIC_MESSAGE, &packet)?;
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(Some(frame));
        }
        loop {
            let (msg_type, payload) = read_packet(&mut self.stream)?;
            match msg_type {
                MSG_DIAGNOSTIC_MESSAGE_ACK => continue,
                MSG_DIAGNOSTIC_MESSAGE_NACK => {
                    let code = payload.get(4).copied().unwrap_or(0);
                    return Err(Error::Protocol(format!(
                        "DoIP diagnostic NACK, code 0x{code:02X}"
                    )));
                }
                MSG_ALIVE_CHECK_RESPONSE | MSG_VEHICLE_ANNOUNCEMENT => continue,
                MSG_DIAGNOSTIC_MESSAGE => {
                    if payload.len() < 4 {
                        return Err(Error::Protocol(
                            "short DoIP diagnostic message".into(),
                        ));
                    }
                    let source = u16::from_be_bytes([payload[0], payload[1]]);
                    let response_id = self.response_id_for_logical(source)?;
                    let frames = encode_frames(&payload[4..])?;
                    for data in frames {
                        self.pending.push_back(Frame::standard(response_id, data));
                    }
                    return Ok(self.pending.pop_front());
                }
                other => {
                    return Err(Error::Protocol(format!(
                        "unexpected DoIP message 0x{other:04X} while waiting for diagnostic response"
                    )))
                }
            }
        }
    }
}

fn announcement_payload(brand: &BrandProfile) -> Vec<u8> {
    let mut payload = Vec::with_capacity(33);
    let vin = brand.vin.as_bytes();
    let mut vin_field = [b' '; 17];
    let n = vin.len().min(17);
    vin_field[..n].copy_from_slice(&vin[..n]);
    payload.extend_from_slice(&vin_field);
    payload.extend_from_slice(&ecu_logical_address(0).to_be_bytes());
    // EID (6 bytes) derived from the VIN, GID (6 bytes) zeros.
    let mut eid = [0u8; 6];
    for (i, b) in vin.iter().take(6).enumerate() {
        eid[i] = *b;
    }
    payload.extend_from_slice(&eid);
    payload.extend_from_slice(&[0u8; 6]);
    payload.push(0x00); // further action required: none
    payload.push(0x00); // vehicle sync status
    payload
}

/// Serve one DoIP connection against the in-memory vehicle simulator.
/// Returns when the client disconnects or errors.
pub fn serve_doip_one(mut stream: TcpStream, brand: &'static BrandProfile) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let mut vehicle = MockTransport::new(brand);
    write_packet(
        &mut stream,
        MSG_VEHICLE_ANNOUNCEMENT,
        &announcement_payload(brand),
    )?;
    loop {
        let (msg_type, payload) = match read_packet(&mut stream) {
            Ok(packet) => packet,
            Err(Error::Io(_)) | Err(Error::Timeout) => return Ok(()),
            Err(e) => return Err(e),
        };
        match msg_type {
            MSG_ROUTING_ACTIVATION_REQUEST => {
                if payload.len() < 2 {
                    return Err(Error::Protocol("short routing activation request".into()));
                }
                let source = u16::from_be_bytes([payload[0], payload[1]]);
                let code = if source == TESTER_LOGICAL_ADDRESS { 0x10 } else { 0x00 };
                let mut resp = Vec::with_capacity(7);
                resp.extend_from_slice(&source.to_be_bytes());
                resp.push(code);
                resp.extend_from_slice(&[0, 0, 0, 0]);
                write_packet(&mut stream, MSG_ROUTING_ACTIVATION_RESPONSE, &resp)?;
            }
            MSG_ENTITY_STATUS_REQUEST => {
                let mut resp = Vec::with_capacity(3);
                resp.extend_from_slice(&ecu_logical_address(0).to_be_bytes());
                resp.push(0x00);
                write_packet(&mut stream, MSG_ENTITY_STATUS_RESPONSE, &resp)?;
            }
            MSG_ALIVE_CHECK_REQUEST => {
                if payload.len() < 2 {
                    return Err(Error::Protocol("short alive check request".into()));
                }
                write_packet(
                    &mut stream,
                    MSG_ALIVE_CHECK_RESPONSE,
                    &payload[..2],
                )?;
            }
            MSG_DIAGNOSTIC_MESSAGE => {
                if payload.len() < 4 {
                    return Err(Error::Protocol("short diagnostic message".into()));
                }
                let tester = u16::from_be_bytes([payload[0], payload[1]]);
                let target = u16::from_be_bytes([payload[2], payload[3]]);
                let user = &payload[4..];
                match ecu_index_for_logical(brand, target) {
                    None => {
                        let mut nack = Vec::with_capacity(5);
                        nack.extend_from_slice(&target.to_be_bytes());
                        nack.extend_from_slice(&tester.to_be_bytes());
                        nack.push(0x01); // unknown target address
                        write_packet(&mut stream, MSG_DIAGNOSTIC_MESSAGE_NACK, &nack)?;
                    }
                    Some(idx) => {
                        let ecu = &brand.ecus[idx];
                        let mut ack = Vec::with_capacity(5);
                        ack.extend_from_slice(&target.to_be_bytes());
                        ack.extend_from_slice(&tester.to_be_bytes());
                        ack.push(0x00); // request confirmed
                        write_packet(&mut stream, MSG_DIAGNOSTIC_MESSAGE_ACK, &ack)?;

                        // Feed the UDS payload to the simulated ECU as ISO-TP
                        // frames and reassemble a single response payload,
                        // skipping the simulator's Flow Control frames.
                        let frames = encode_frames(user)?;
                        for data in &frames {
                            vehicle.send(&Frame::standard(ecu.request_id, data.clone()))?;
                        }
                        let mut reasm = Reassembler::new();
                        let mut response: Option<Vec<u8>> = None;
                        while let Some(frame) = vehicle.recv()? {
                            if !frame.data.is_empty() && frame.data[0] >> 4 == 3 {
                                continue; // Flow Control for the request
                            }
                            if let Some(done) = reasm.push(&frame.data)? {
                                response = Some(done);
                                break;
                            }
                        }
                        if let Some(resp_payload) = response {
                            let mut packet = Vec::with_capacity(4 + resp_payload.len());
                            packet.extend_from_slice(&target.to_be_bytes());
                            packet.extend_from_slice(&tester.to_be_bytes());
                            packet.extend_from_slice(&resp_payload);
                            write_packet(&mut stream, MSG_DIAGNOSTIC_MESSAGE, &packet)?;
                        }
                    }
                }
            }
            other => {
                return Err(Error::Protocol(format!(
                    "unsupported DoIP message type 0x{other:04X}"
                )));
            }
        }
    }
}

/// Serve DoIP connections sequentially on an already-bound listener.
pub fn serve_doip_listener(listener: TcpListener, brand: &'static BrandProfile) -> Result<()> {
    for stream in listener.incoming() {
        let stream = stream.map_err(io_error)?;
        if let Err(e) = serve_doip_one(stream, brand) {
            eprintln!("openlaunch-doip-sim: connection ended: {e}");
        }
    }
    Ok(())
}

/// Bind `addr` (e.g. `127.0.0.1:13400`) and serve DoIP connections.
pub fn serve_doip(addr: &str, brand: &'static BrandProfile) -> Result<()> {
    let listener = TcpListener::bind(addr).map_err(io_error)?;
    serve_doip_listener(listener, brand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::obd::ObdClient;
    use crate::sim::{sim_key_for_seed, WRITABLE_CODING_DID};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;

    fn spawn_server(brand: &'static BrandProfile) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let _ = serve_doip_listener(listener, brand);
        });
        addr
    }

    #[test]
    fn logical_address_mapping_and_announcement_layout() {
        assert_eq!(ecu_logical_address(0), 0x0100);
        assert_eq!(ecu_logical_address(2), 0x0120);
        let brand = by_id("renault").unwrap();
        assert_eq!(ecu_index_for_logical(brand, 0x0110), Some(1));
        assert_eq!(ecu_index_for_logical(brand, 0x0E00), None);
        let payload = announcement_payload(brand);
        assert_eq!(payload.len(), 33);
        assert_eq!(&payload[..17], brand.vin.as_bytes());
        assert_eq!(u16::from_be_bytes([payload[17], payload[18]]), 0x0100);
    }

    #[test]
    fn doip_loopback_uds_and_obd_end_to_end() {
        let brand = by_id("renault").unwrap();
        let addr = spawn_server(brand);
        let mut transport = DoipTransport::connect(&addr, brand).unwrap();
        let ann = transport.announcement().expect("vehicle announcement");
        assert_eq!(ann.vin, brand.vin);
        assert_eq!(ann.logical_address, 0x0100);
        assert_eq!(transport.entity_status().unwrap(), 0x00);
        transport.alive_check().unwrap();

        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);

        // Multi-frame write + readback over DoIP.
        client
            .diagnostic_session_control(req, crate::sim::SESSION_EXTENDED)
            .unwrap();
        client
            .security_access(req, 0x01, sim_key_for_seed)
            .unwrap();
        let coding: Vec<u8> = (0..16u8).map(|i| 0xC0u8.wrapping_add(i)).collect();
        client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
        assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);

        // OBD over functional addressing reaches the primary ECU.
        let mut obd = ObdClient::new(&mut transport, SafetyMode::Simulation);
        assert_eq!(obd.read_vin().unwrap(), brand.vin);
        let rpm = obd.read_pid(0x0C).unwrap();
        assert!(rpm.value.unwrap() > 0.0);
    }

    #[test]
    fn doip_real_mode_still_blocks_writes() {
        let brand = by_id("ford").unwrap();
        let addr = spawn_server(brand);
        let mut transport = DoipTransport::connect(&addr, brand).unwrap();
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let req = brand.ecus[0].request_id;
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        assert!(matches!(
            client.write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4]),
            Err(Error::Blocked(_))
        ));
        assert!(!client.read_dtcs(req).unwrap().is_empty());
    }
}
