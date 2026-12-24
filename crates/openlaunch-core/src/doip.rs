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

fn parse_announcement(payload: &[u8]) -> Option<VehicleAnnouncement> {
    if payload.len() < 19 {
        return None;
    }
    let vin = String::from_utf8_lossy(&payload[..17]).trim().to_string();
    let logical_address = u16::from_be_bytes([payload[17], payload[18]]);
    Some(VehicleAnnouncement { vin, logical_address })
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
    /// Connect to a DoIP entity (vehicle gateway) and perform routing
    /// activation with the default activation type (`0x00`).
    ///
    /// No vehicle announcement is expected on a TCP connection (ISO 13400-2
    /// announcements are UDP); if one still arrives before the routing
    /// activation response it is recorded and skipped.
    pub fn connect(addr: &str, brand: &'static BrandProfile) -> Result<Self> {
        let stream = TcpStream::connect(addr).map_err(io_error)?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;

        let mut transport = DoipTransport {
            stream,
            brand,
            tester: TESTER_LOGICAL_ADDRESS,
            announcement: None,
            tx_reasm: Reassembler::new(),
            pending: VecDeque::new(),
        };
        transport.routing_activation()?;
        Ok(transport)
    }

    fn routing_activation(&mut self) -> Result<()> {
        // ISO 13400-2 Table 23: source LA (2), activation type (1),
        // reserved (4); the optional OEM-specific 4 bytes are omitted.
        let mut payload = Vec::with_capacity(7);
        payload.extend_from_slice(&self.tester.to_be_bytes());
        payload.push(0x00); // default activation type
        payload.extend_from_slice(&[0, 0, 0, 0]); // reserved by ISO
        write_packet(&mut self.stream, MSG_ROUTING_ACTIVATION_REQUEST, &payload)?;
        // Read until the activation response; skip stray announcements.
        loop {
            let (msg_type, payload) = read_packet(&mut self.stream)?;
            match msg_type {
                MSG_ROUTING_ACTIVATION_RESPONSE => {
                    // ISO 13400-2 Table 24: tester LA (2), entity LA (2),
                    // response code (1), reserved (4) and optional OEM (4):
                    // 9 bytes minimum, or 13 bytes with OEM-specific data.
                    if payload.len() != 9 && payload.len() != 13 {
                        return Err(Error::Protocol(format!(
                            "routing activation response must be 9 or 13 bytes, got {}",
                            payload.len()
                        )));
                    }
                    let tester_la = u16::from_be_bytes([payload[0], payload[1]]);
                    if tester_la != self.tester {
                        return Err(Error::Protocol(format!(
                            "routing activation response for 0x{tester_la:04X}, expected tester 0x{:04X}",
                            self.tester
                        )));
                    }
                    let _entity_la = u16::from_be_bytes([payload[2], payload[3]]);
                    let code = payload[4];
                    if code == 0x10 {
                        return Ok(());
                    }
                    return Err(Error::Protocol(format!(
                        "routing activation denied, code 0x{code:02X}"
                    )));
                }
                MSG_VEHICLE_ANNOUNCEMENT => {
                    if let Some(announcement) = parse_announcement(&payload) {
                        self.announcement = Some(announcement);
                    }
                    continue;
                }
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
        // Tester-side ISO-TP Flow Control for a multi-frame diagnostic
        // response is local transport bookkeeping; DoIP carries the whole
        // UDS message, so never feed FC into the request reassembler.
        if frame
            .data
            .first()
            .is_some_and(|b| (0x30..=0x32).contains(b))
        {
            return Ok(());
        }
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

#[cfg(test)]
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

/// Encode an ISO 13400-2 Table 24 RoutingActivationResponse payload:
/// `tester_la` (2) + `entity_la` (2) + response code (1) + reserved (4) =
/// 9 bytes; the optional OEM-specific 4 bytes are omitted.
fn encode_routing_activation_response(tester_la: u16, entity_la: u16, code: u8) -> Vec<u8> {
    let mut payload = Vec::with_capacity(9);
    payload.extend_from_slice(&tester_la.to_be_bytes());
    payload.extend_from_slice(&entity_la.to_be_bytes());
    payload.push(code);
    payload.extend_from_slice(&[0u8; 4]);
    payload
}

/// Serve one DoIP connection against the in-memory vehicle simulator.
/// Returns when the client disconnects or errors.
pub fn serve_doip_one(mut stream: TcpStream, brand: &'static BrandProfile) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let mut vehicle = MockTransport::new(brand);
    loop {
        let (msg_type, payload) = match read_packet(&mut stream) {
            Ok(packet) => packet,
            Err(Error::Io(_)) | Err(Error::Timeout) => return Ok(()),
            Err(e) => return Err(e),
        };
        match msg_type {
            MSG_ROUTING_ACTIVATION_REQUEST => {
                // ISO 13400-2 Table 23: source LA (2), activation type (1),
                // reserved (4) and optional OEM-specific (4) => 7 or 11 bytes.
                if payload.len() != 7 && payload.len() != 11 {
                    return Err(Error::Protocol(format!(
                        "routing activation request must be 7 or 11 bytes, got {}",
                        payload.len()
                    )));
                }
                let source = u16::from_be_bytes([payload[0], payload[1]]);
                let code = if source == TESTER_LOGICAL_ADDRESS { 0x10 } else { 0x00 };
                let resp = encode_routing_activation_response(source, ecu_logical_address(0), code);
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
        // The TCP server no longer sends a UDP-style vehicle announcement.
        assert!(transport.announcement().is_none());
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
    fn server_sends_no_announcement_on_connect_and_table24_routing_response() {
        let brand = by_id("renault").unwrap();
        let addr = spawn_server(brand);
        let mut stream = TcpStream::connect(&addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();

        // TCP connect alone must not push an unsolicited announcement.
        let mut probe = [0u8; 1];
        match stream.read(&mut probe) {
            Ok(n) => panic!("server sent {n} unsolicited byte(s) after TCP connect"),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => panic!("unexpected read error after connect: {e}"),
        }
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();

        // Standard 7-byte Table 23 request with default activation type.
        let request = [0x0E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        write_packet(&mut stream, MSG_ROUTING_ACTIVATION_REQUEST, &request).unwrap();
        let (msg_type, payload) = read_packet(&mut stream).unwrap();
        assert_eq!(msg_type, MSG_ROUTING_ACTIVATION_RESPONSE);
        assert_eq!(payload.len(), 9, "Table 24 minimum response is 9 bytes");
        assert_eq!(&payload[0..2], &TESTER_LOGICAL_ADDRESS.to_be_bytes());
        assert_eq!(&payload[2..4], &ecu_logical_address(0).to_be_bytes());
        assert_eq!(payload[4], 0x10);
        assert_eq!(&payload[5..9], &[0, 0, 0, 0]);

        // Unknown source address is denied with the same Table 24 layout.
        let denied = [0x0E, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00];
        write_packet(&mut stream, MSG_ROUTING_ACTIVATION_REQUEST, &denied).unwrap();
        let (msg_type, payload) = read_packet(&mut stream).unwrap();
        assert_eq!(msg_type, MSG_ROUTING_ACTIVATION_RESPONSE);
        assert_eq!(payload.len(), 9);
        assert_eq!(&payload[0..2], &[0x0E, 0x01]);
        assert_eq!(&payload[2..4], &ecu_logical_address(0).to_be_bytes());
        assert_eq!(payload[4], 0x00);
        assert_eq!(&payload[5..9], &[0, 0, 0, 0]);
    }

    fn table24_response(
        tester_la: u16,
        entity_la: u16,
        code: u8,
        oem: Option<[u8; 4]>,
    ) -> Vec<u8> {
        let mut payload = encode_routing_activation_response(tester_la, entity_la, code);
        if let Some(oem) = oem {
            payload.extend_from_slice(&oem);
        }
        payload
    }

    /// One-shot server: records the first client packet and replies with
    /// `response` as a routing activation response.
    fn spawn_routing_responder(
        response: Vec<u8>,
    ) -> (String, std::sync::mpsc::Receiver<(u16, Vec<u8>)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            if let Ok((msg_type, payload)) = read_packet(&mut stream) {
                let _ = tx.send((msg_type, payload));
                let _ = write_packet(&mut stream, MSG_ROUTING_ACTIVATION_RESPONSE, &response);
            }
        });
        (addr, rx)
    }

    #[test]
    fn client_sends_default_activation_type_and_accepts_9_or_13_byte_responses() {
        let brand = by_id("renault").unwrap();
        for oem in [None, Some([0xDE, 0xAD, 0xBE, 0xEF])] {
            let response = table24_response(
                TESTER_LOGICAL_ADDRESS,
                ecu_logical_address(0),
                0x10,
                oem,
            );
            assert_eq!(response.len(), if oem.is_some() { 13 } else { 9 });
            let (addr, rx) = spawn_routing_responder(response);
            let transport = DoipTransport::connect(&addr, brand).unwrap();
            assert_eq!(transport.tester_logical_address(), TESTER_LOGICAL_ADDRESS);
            assert!(transport.announcement().is_none());

            let (msg_type, request) = rx.recv().unwrap();
            assert_eq!(msg_type, MSG_ROUTING_ACTIVATION_REQUEST);
            assert_eq!(request.len(), 7);
            assert_eq!(&request[0..2], &TESTER_LOGICAL_ADDRESS.to_be_bytes());
            assert_eq!(request[2], 0x00, "activation_type must be default 0x00");
            assert_eq!(&request[3..7], &[0, 0, 0, 0]);
        }
    }

    #[test]
    fn client_rejects_malformed_routing_activation_responses() {
        let brand = by_id("renault").unwrap();
        let bad_payloads = [
            // Legacy non-compliant 7-byte response.
            vec![0x0E, 0x00, 0x10, 0, 0, 0, 0],
            // Truncated 8-byte Table 24 payload.
            vec![0x0E, 0x00, 0x01, 0x00, 0x10, 0, 0, 0],
            // Wrong tester logical address in a 9-byte payload.
            table24_response(0x0E01, ecu_logical_address(0), 0x10, None),
            // Denied response code.
            table24_response(TESTER_LOGICAL_ADDRESS, ecu_logical_address(0), 0x02, None),
        ];
        for bad in bad_payloads {
            let (addr, _rx) = spawn_routing_responder(bad);
            assert!(matches!(
                DoipTransport::connect(&addr, brand),
                Err(Error::Protocol(_))
            ));
        }
    }

    #[test]
    fn client_accepts_optional_announcement_before_routing_response() {
        let brand = by_id("renault").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let announcement = announcement_payload(brand);
        let response = table24_response(
            TESTER_LOGICAL_ADDRESS,
            ecu_logical_address(0),
            0x10,
            None,
        );
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_packet(&mut stream);
            let _ = write_packet(&mut stream, MSG_VEHICLE_ANNOUNCEMENT, &announcement);
            let _ = write_packet(&mut stream, MSG_ROUTING_ACTIVATION_RESPONSE, &response);
        });
        let transport = DoipTransport::connect(&addr, brand).unwrap();
        let ann = transport
            .announcement()
            .expect("optional announcement recorded");
        assert_eq!(ann.vin, brand.vin);
        assert_eq!(ann.logical_address, ecu_logical_address(0));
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
