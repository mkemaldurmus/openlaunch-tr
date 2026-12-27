//! BMW F/G series ENET HSFZ transport (TCP 6801) and UDP discovery (6811).
//!
//! HSFZ is BMW's proprietary UDS-over-Ethernet framing used by the ENET
//! adapter on F/G-series vehicles. The on-wire frame is:
//!
//! ```text
//! request (tester -> gateway):
//!   [length u32 BE = uds_len + 2][0x00][0x01 HSFZ_DATA][0xF4 tester][target ECU][UDS...]
//! response (gateway -> tester):
//!   [length u32 BE][control u16 BE][body ...]
//!   control 0x0001 DATA:        body = [source ECU][0xF4 tester][UDS...]
//!   control 0x0002 ACK:         body echoes the request; drain and continue
//!   control 0x0012 alive check: reply 7 bytes [0,0,0,1,0x00,0x13,0xF4]
//!   control 0x0040..0x004F:     server error (unknown target, ...)
//! ```
//!
//! The diagnostic payload carries a whole UDS message in one HSFZ DATA frame
//! (not ISO-TP over CAN). [`HsfzTransport`] adapts it to the crate's
//! frame-oriented [`Transport`] trait: outgoing ISO-TP frames are reassembled
//! into a single UDS request, synthetic Flow Control is returned for
//! multi-frame sends, and responses are re-framed as ISO-TP for the existing
//! UDS/OBD clients. The safety mode gates stay in `UdsClient`; this transport
//! only carries frames.
//!
//! Software-only: no real ENET adapter/vehicle verification is claimed
//! (`vehicle_verified: false`).

use crate::brands::BrandProfile;
use crate::doip::{logical_address_for_ecu, oem_logical_address};
use crate::isotp::{encode_flow_control, encode_frames, Reassembler};
use crate::sim::MockTransport;
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

/// HSFZ diagnostic TCP port on BMW F/G gateways (ZGW/FEM/BDC).
pub const HSFZ_TCP_PORT: u16 = 6801;
/// HSFZ UDP identification/discovery port.
pub const HSFZ_UDP_PORT: u16 = 6811;
/// Default ENET tester address used by Ediabas/HSFZ tools.
pub const HSFZ_TESTER_ADDRESS: u8 = 0xF4;
/// Gateway diagnostic address advertised in the UDP identification payload.
pub const HSFZ_GATEWAY_ADDRESS: u8 = 0x10;
/// HSFZ frame header length before the length-counted body.
pub const HSFZ_HEADER_LEN: usize = 6;
/// Defensive cap for a decoded HSFZ body (length field).
pub const HSFZ_MAX_PAYLOAD: usize = 64 * 1024;
/// Diagnostic data frame (carries UDS + source/target addresses).
pub const HSFZ_CTRL_DATA: u16 = 0x0001;
/// Acknowledgement / echo of a diagnostic request.
pub const HSFZ_CTRL_ACK: u16 = 0x0002;
/// Identification announcement (UDP 6811).
pub const HSFZ_CTRL_IDENT: u16 = 0x0011;
/// Alive check request from the gateway.
pub const HSFZ_CTRL_ALIVE_CHECK: u16 = 0x0012;
/// Alive check response from the tester.
pub const HSFZ_CTRL_ALIVE_REPLY: u16 = 0x0013;
/// First server error control word range.
pub const HSFZ_CTRL_SERVER_ERROR_START: u16 = 0x0040;
/// Last server error control word range.
pub const HSFZ_CTRL_SERVER_ERROR_END: u16 = 0x004F;
/// Verbatim 6-byte HSFZ UDP identification request (`00 00 00 00 00 11`).
pub const HSFZ_IDENT_REQUEST: [u8; HSFZ_HEADER_LEN] = [0, 0, 0, 0, 0, 0x11];
/// Software-only marker; no real vehicle/ENET verification is claimed.
pub const VEHICLE_VERIFIED: bool = false;

/// Retry delay for a busy ECU (`7F xx 21`).
const BUSY_RETRY_DELAY: Duration = Duration::from_millis(20);
/// Maximum busy retries before failing.
const MAX_BUSY_RETRIES: u8 = 3;

fn io_error(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock {
        Error::Timeout
    } else {
        Error::Io(format!("hsfz: {e}"))
    }
}

/// One HSFZ frame: 6-byte header (`u32` length + `u16` control) and body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HsfzFrame {
    pub control: u16,
    pub payload: Vec<u8>,
}

impl HsfzFrame {
    /// Encode the frame to wire bytes.
    pub fn encode(&self) -> Result<Vec<u8>> {
        if self.payload.len() > HSFZ_MAX_PAYLOAD {
            return Err(Error::Protocol(format!(
                "HSFZ payload {} bytes exceeds {HSFZ_MAX_PAYLOAD}",
                self.payload.len()
            )));
        }
        let mut out = Vec::with_capacity(HSFZ_HEADER_LEN + self.payload.len());
        out.extend_from_slice(&(self.payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.control.to_be_bytes());
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decode one complete frame from the front of `buf`. Returns the frame
    /// and the number of consumed bytes. Never panics on arbitrary input.
    pub fn decode(buf: &[u8]) -> Result<(Self, usize)> {
        if buf.len() < HSFZ_HEADER_LEN {
            return Err(Error::Protocol(format!(
                "short HSFZ header: {} bytes (need {HSFZ_HEADER_LEN})",
                buf.len()
            )));
        }
        let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        if len > HSFZ_MAX_PAYLOAD {
            return Err(Error::Protocol(format!(
                "HSFZ payload too large: {len} bytes"
            )));
        }
        let total = HSFZ_HEADER_LEN + len;
        if buf.len() < total {
            return Err(Error::Protocol(format!(
                "truncated HSFZ frame: have {} bytes, need {total}",
                buf.len()
            )));
        }
        let control = u16::from_be_bytes([buf[4], buf[5]]);
        Ok((
            HsfzFrame {
                control,
                payload: buf[HSFZ_HEADER_LEN..total].to_vec(),
            },
            total,
        ))
    }
}

/// Encode an arbitrary HSFZ frame (`control` + `payload`).
pub fn encode_hsfz(control: u16, payload: &[u8]) -> Result<Vec<u8>> {
    HsfzFrame {
        control,
        payload: payload.to_vec(),
    }
    .encode()
}

/// Encode a diagnostic request body `[tester, target, uds...]` under control
/// `0x0001`. The resulting wire frame begins with the 8-byte request header
/// `[len u32 BE = uds_len+2, 0x00, 0x01, tester, target]`.
pub fn encode_diagnostic_request(tester: u8, target: u8, uds: &[u8]) -> Result<Vec<u8>> {
    if uds.is_empty() {
        return Err(Error::Protocol("empty HSFZ UDS request".into()));
    }
    if uds.len() + 2 > HSFZ_MAX_PAYLOAD {
        return Err(Error::Protocol(format!(
            "HSFZ UDS request {} bytes too large",
            uds.len()
        )));
    }
    let mut body = Vec::with_capacity(uds.len() + 2);
    body.push(tester);
    body.push(target);
    body.extend_from_slice(uds);
    encode_hsfz(HSFZ_CTRL_DATA, &body)
}

/// The 7-byte alive check reply (`[0,0,0,1,0x00,0x13,tester]`).
pub fn alive_reply_bytes(tester: u8) -> [u8; 7] {
    [0, 0, 0, 1, 0x00, 0x13, tester]
}

fn read_exact(stream: &mut TcpStream, buf: &mut [u8]) -> Result<()> {
    stream.read_exact(buf).map_err(io_error)
}

fn read_hsfz_frame(stream: &mut TcpStream) -> Result<HsfzFrame> {
    let mut header = [0u8; HSFZ_HEADER_LEN];
    read_exact(stream, &mut header)?;
    let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if len > HSFZ_MAX_PAYLOAD {
        return Err(Error::Protocol(format!(
            "HSFZ payload too large: {len} bytes"
        )));
    }
    let control = u16::from_be_bytes([header[4], header[5]]);
    let mut payload = vec![0u8; len];
    read_exact(stream, &mut payload)?;
    Ok(HsfzFrame { control, payload })
}

fn write_frame(stream: &mut TcpStream, frame: &HsfzFrame) -> Result<()> {
    let bytes = frame.encode()?;
    stream.write_all(&bytes).map_err(io_error)?;
    stream.flush().map_err(io_error)
}

/// Map a brand ECU to its BMW HSFZ 8-bit diagnostic address.
///
/// Uses the `0x600 + addr` response id convention when present, otherwise the
/// brand OEM table (when 8-bit), otherwise the BMW F/G role table (so any
/// brand can be carried over an ENET gateway in simulation/lab setups).
pub fn hsfz_ecu_address(brand: &BrandProfile, index: usize) -> Option<u8> {
    let ecu = brand.ecus.get(index)?;
    if (0x600..=0x6FF).contains(&ecu.response_id) {
        return Some((ecu.response_id - 0x600) as u8);
    }
    if let Some(address) = oem_logical_address(brand.id, index, ecu.name, ecu.response_id) {
        if let Ok(addr8) = u8::try_from(address) {
            return Some(addr8);
        }
    }
    oem_logical_address("bmw", index, ecu.name, ecu.response_id)
        .and_then(|address| u8::try_from(address).ok())
}

/// Brand ECU index for an HSFZ target/source ECU address.
pub fn ecu_index_for_hsfz_address(brand: &BrandProfile, address: u8) -> Option<usize> {
    (0..brand.ecus.len()).find(|&i| hsfz_ecu_address(brand, i) == Some(address))
}

/// HSFZ client transport over TCP 6801.
pub struct HsfzTransport {
    stream: TcpStream,
    brand: &'static BrandProfile,
    tester: u8,
    tx_reasm: Reassembler,
    pending: VecDeque<Frame>,
    last_request: Option<(u8, Vec<u8>)>,
    last_is_functional: bool,
    busy_retries: u8,
}

impl HsfzTransport {
    /// Connect to a BMW ENET HSFZ gateway (`host:6801`) and prepare a
    /// synchronous diagnostic channel.
    pub fn connect(addr: &str, brand: &'static BrandProfile) -> Result<Self> {
        let stream = TcpStream::connect(addr)
            .map_err(|e| Error::Io(format!("hsfz tcp connect {addr}: {e}")))?;
        let _ = stream.set_nodelay(true);
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;
        stream
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(io_error)?;
        Ok(HsfzTransport {
            stream,
            brand,
            tester: HSFZ_TESTER_ADDRESS,
            tx_reasm: Reassembler::new(),
            pending: VecDeque::new(),
            last_request: None,
            last_is_functional: false,
            busy_retries: 0,
        })
    }

    /// Tester address used in HSFZ frames (default `0xF4`).
    pub fn tester_address(&self) -> u8 {
        self.tester
    }

    fn target_for_frame(&self, frame: &Frame) -> Result<(usize, u8)> {
        let idx = if frame.id == 0x7DF {
            Some(0)
        } else {
            self.brand
                .ecus
                .iter()
                .position(|ecu| ecu.request_id == frame.id)
        };
        match idx {
            Some(i) => match hsfz_ecu_address(self.brand, i) {
                Some(target) => Ok((i, target)),
                None => Err(Error::Protocol(format!(
                    "CAN id 0x{:03X} has no HSFZ ECU address in brand '{}'",
                    frame.id, self.brand.id
                ))),
            },
            None => Err(Error::Protocol(format!(
                "CAN id 0x{:03X} has no HSFZ ECU address in brand '{}'",
                frame.id, self.brand.id
            ))),
        }
    }

    fn response_id_for_address(&self, address: u8) -> Result<u32> {
        match ecu_index_for_hsfz_address(self.brand, address) {
            Some(i) => Ok(self.brand.ecus[i].response_id),
            None => Err(Error::Protocol(format!(
                "HSFZ response from unknown ECU address 0x{address:02X}"
            ))),
        }
    }

    fn resend_last_request(&mut self) -> Result<()> {
        let Some((target, payload)) = self.last_request.clone() else {
            return Err(Error::Protocol("no HSFZ request to retry".into()));
        };
        let bytes = encode_diagnostic_request(self.tester, target, &payload)?;
        self.stream.write_all(&bytes).map_err(io_error)?;
        self.stream.flush().map_err(io_error)
    }
}

impl Transport for HsfzTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        // Tester Flow Control for a multi-frame response is local
        // bookkeeping; HSFZ carries whole UDS messages.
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
            // Synthetic Flow Control so the UDS client sends the remaining
            // consecutive frames; the request travels as one HSFZ frame once
            // reassembly completes.
            let fc = Frame::standard(
                self.brand.ecus[idx].response_id,
                encode_flow_control(0, 0, 0),
            );
            self.pending.push_front(fc);
        }
        if let Some(payload) = self.tx_reasm.push(&frame.data)? {
            let bytes = encode_diagnostic_request(self.tester, target, &payload)?;
            self.stream.write_all(&bytes).map_err(io_error)?;
            self.stream.flush().map_err(io_error)?;
            self.last_request = Some((target, payload));
            // OBD functional requests expect the standard 0x7E8 responder id
            // in UdsClient/ObdClient; physical requests map back to brand ids.
            self.last_is_functional = frame.id == 0x7DF;
            self.busy_retries = 0;
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(Some(frame));
        }
        if self.last_request.is_none() {
            return Ok(None);
        }
        loop {
            let frame = read_hsfz_frame(&mut self.stream)?;
            match frame.control {
                HSFZ_CTRL_ACK => continue,
                HSFZ_CTRL_ALIVE_CHECK => {
                    let reply = alive_reply_bytes(self.tester);
                    self.stream.write_all(&reply).map_err(io_error)?;
                    self.stream.flush().map_err(io_error)?;
                    continue;
                }
                HSFZ_CTRL_DATA => {
                    if frame.payload.len() < 3 {
                        return Err(Error::Protocol(format!(
                            "short HSFZ diagnostic response: {} bytes",
                            frame.payload.len()
                        )));
                    }
                    let source = frame.payload[0];
                    let destination = frame.payload[1];
                    if destination != self.tester {
                        // Addressed to a different tester: ignore.
                        continue;
                    }
                    let expected = match &self.last_request {
                        Some((target, _)) => *target,
                        None => continue,
                    };
                    if source != expected {
                        // Response from another ECU: ignore.
                        continue;
                    }
                    let uds = &frame.payload[2..];
                    if uds.len() >= 3 && uds[0] == 0x7F && uds[2] == 0x78 {
                        // ResponsePending: keep waiting for the final reply.
                        continue;
                    }
                    if uds.len() >= 3 && uds[0] == 0x7F && uds[2] == 0x21 {
                        // BusyRepeatRequest: retry up to 3 times.
                        if self.busy_retries < MAX_BUSY_RETRIES {
                            self.busy_retries += 1;
                            std::thread::sleep(BUSY_RETRY_DELAY);
                            self.resend_last_request()?;
                            continue;
                        }
                        return Err(Error::Protocol(
                            "HSFZ ECU busy (NRC 0x21) after 3 retries".into(),
                        ));
                    }
                    let response_id = if self.last_is_functional {
                        0x7E8
                    } else {
                        self.response_id_for_address(source)?
                    };
                    let frames = encode_frames(uds)?;
                    for data in frames {
                        self.pending
                            .push_back(Frame::standard(response_id, data));
                    }
                    return Ok(self.pending.pop_front());
                }
                ctrl if (HSFZ_CTRL_SERVER_ERROR_START..=HSFZ_CTRL_SERVER_ERROR_END)
                    .contains(&ctrl) =>
                {
                    return Err(Error::Protocol(format!(
                        "HSFZ server error (control 0x{ctrl:04X})"
                    )))
                }
                _ => continue,
            }
        }
    }
}

/// Serve one HSFZ connection against the in-memory vehicle simulator.
pub fn serve_hsfz_one(mut stream: TcpStream, brand: &'static BrandProfile) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let mut vehicle = MockTransport::new(brand);
    loop {
        let frame = match read_hsfz_frame(&mut stream) {
            Ok(frame) => frame,
            Err(Error::Io(_)) | Err(Error::Timeout) => return Ok(()),
            Err(e) => return Err(e),
        };
        match frame.control {
            HSFZ_CTRL_ALIVE_REPLY => continue,
            HSFZ_CTRL_DATA => {
                if frame.payload.len() < 3 {
                    return Err(Error::Protocol("short HSFZ diagnostic request".into()));
                }
                let tester = frame.payload[0];
                let target = frame.payload[1];
                let uds = &frame.payload[2..];
                // Echo acknowledgement first (tester must drain it).
                write_frame(
                    &mut stream,
                    &HsfzFrame {
                        control: HSFZ_CTRL_ACK,
                        payload: frame.payload.clone(),
                    },
                )?;
                let Some(idx) = ecu_index_for_hsfz_address(brand, target) else {
                    write_frame(
                        &mut stream,
                        &HsfzFrame {
                            control: HSFZ_CTRL_SERVER_ERROR_START,
                            payload: Vec::new(),
                        },
                    )?;
                    continue;
                };
                let ecu = &brand.ecus[idx];
                let frames = encode_frames(uds)?;
                for data in &frames {
                    vehicle.send(&Frame::standard(ecu.request_id, data.clone()))?;
                }
                let mut reasm = Reassembler::new();
                let mut response: Option<Vec<u8>> = None;
                while let Some(reply) = vehicle.recv()? {
                    if !reply.data.is_empty() && reply.data[0] >> 4 == 3 {
                        continue;
                    }
                    if let Some(done) = reasm.push(&reply.data)? {
                        response = Some(done);
                        break;
                    }
                }
                if let Some(resp) = response {
                    let mut body = Vec::with_capacity(2 + resp.len());
                    body.push(target);
                    body.push(tester);
                    body.extend_from_slice(&resp);
                    write_frame(
                        &mut stream,
                        &HsfzFrame {
                            control: HSFZ_CTRL_DATA,
                            payload: body,
                        },
                    )?;
                }
            }
            _ => continue,
        }
    }
}

/// Serve HSFZ connections sequentially on an already-bound listener.
pub fn serve_hsfz_listener(listener: TcpListener, brand: &'static BrandProfile) -> Result<()> {
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(e) => return Err(io_error(e)),
        };
        if let Err(e) = serve_hsfz_one(stream, brand) {
            eprintln!("openlaunch-hsfz-sim: connection ended: {e}");
        }
    }
    Ok(())
}

/// Bind `addr` and serve HSFZ connections.
pub fn serve_hsfz(addr: &str, brand: &'static BrandProfile) -> Result<()> {
    let listener = TcpListener::bind(addr).map_err(io_error)?;
    serve_hsfz_listener(listener, brand)
}

/// A gateway that answered the HSFZ UDP identification broadcast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HsfzGateway {
    /// Gateway IP — the UDP source address of the reply.
    pub ip: Ipv4Addr,
    /// VIN parsed from `BMWVIN` or a 17-character VIN run, if present.
    pub vin: Option<String>,
    /// Gateway diagnostic address parsed from `DIAGADR<hex>`, if present.
    pub diag_address: Option<u8>,
    /// Raw reply datagram.
    pub raw: Vec<u8>,
}

fn is_vin_char(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P' | b'R'..=b'Z')
}

fn parse_ident_payload(payload: &[u8]) -> (Option<String>, Option<u8>) {
    let text = String::from_utf8_lossy(payload);
    let upper = text.to_ascii_uppercase();
    let diag_address = upper.find("DIAGADR").and_then(|pos| {
        upper
            .get(pos + 7..pos + 9)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
    });
    let vin = upper
        .find("BMWVIN")
        .and_then(|pos| payload.get(pos + 6..pos + 6 + 17))
        .filter(|bytes| bytes.iter().all(|&b| is_vin_char(b)))
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .or_else(|| {
            payload
                .windows(17)
                .find(|window| window.iter().all(|&b| is_vin_char(b)))
                .map(|window| String::from_utf8_lossy(window).into_owned())
        });
    (vin, diag_address)
}

/// Send the 6-byte HSFZ UDP identification probe to `target_addr` (e.g.
/// `255.255.255.255:6811` or `127.0.0.1:<port>` in loopback tests) and
/// collect gateways until `timeout` elapses. The gateway IP is taken from the
/// reply's UDP source address.
pub fn discover_hsfz(target_addr: &str, timeout: Duration) -> Result<Vec<HsfzGateway>> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(io_error)?;
    socket.set_broadcast(true).map_err(io_error)?;
    socket
        .send_to(&HSFZ_IDENT_REQUEST, target_addr)
        .map_err(io_error)?;
    let deadline = Instant::now() + timeout;
    let mut found: Vec<HsfzGateway> = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let wait = deadline.saturating_duration_since(now).max(Duration::from_millis(1));
        socket.set_read_timeout(Some(wait)).map_err(io_error)?;
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(value) => value,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                break
            }
            Err(e) => return Err(io_error(e)),
        };
        let IpAddr::V4(ip) = from.ip() else {
            continue;
        };
        if found.iter().any(|gateway| gateway.ip == ip) {
            continue;
        }
        let raw = buf[..n].to_vec();
        let payload = match HsfzFrame::decode(&raw) {
            Ok((frame, _)) => frame.payload,
            Err(_) => raw.get(HSFZ_HEADER_LEN..).unwrap_or(&raw).to_vec(),
        };
        let (vin, diag_address) = parse_ident_payload(&payload);
        found.push(HsfzGateway {
            ip,
            vin,
            diag_address,
            raw,
        });
    }
    Ok(found)
}

/// Build the HSFZ `0x0011` UDP identification response body
/// (`DIAGADR<hex>BMWMAC<mac>BMWVIN<vin>`).
pub fn encode_hsfz_ident_response(
    vin: &str,
    diag_address: u8,
) -> Result<Vec<u8>> {
    let mut mac = String::with_capacity(12);
    for byte in vin.as_bytes().iter().take(6) {
        mac.push_str(&format!("{byte:02X}"));
    }
    while mac.len() < 12 {
        mac.push('0');
    }
    let body = format!("DIAGADR{diag_address:02X}BMWMAC{mac}BMWVIN{vin}");
    encode_hsfz(HSFZ_CTRL_IDENT, body.as_bytes())
}

/// Answer one HSFZ UDP discovery probe (`00 00 00 00 00 11`) for `brand`.
pub fn respond_hsfz_discovery_datagram(
    datagram: &[u8],
    brand: &BrandProfile,
) -> Option<Vec<u8>> {
    let is_probe = datagram == HSFZ_IDENT_REQUEST
        || matches!(
            HsfzFrame::decode(datagram),
            Ok((ref frame, _))
                if frame.control == HSFZ_CTRL_IDENT && frame.payload.is_empty()
        );
    if !is_probe {
        return None;
    }
    encode_hsfz_ident_response(brand.vin, HSFZ_GATEWAY_ADDRESS).ok()
}

/// Serve one HSFZ UDP discovery probe from an already-bound socket.
pub fn serve_hsfz_discovery_once(
    socket: &UdpSocket,
    brand: &'static BrandProfile,
) -> Result<bool> {
    let mut buf = [0u8; 2048];
    let (n, from) = match socket.recv_from(&mut buf) {
        Ok(value) => value,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) =>
        {
            return Ok(false)
        }
        Err(e) => return Err(io_error(e)),
    };
    if let Some(response) = respond_hsfz_discovery_datagram(&buf[..n], brand) {
        socket.send_to(&response, from).map_err(io_error)?;
        return Ok(true);
    }
    Ok(false)
}

/// Serve HSFZ UDP discovery probes until the socket read times out.
pub fn serve_hsfz_discovery_udp(
    socket: UdpSocket,
    brand: &'static BrandProfile,
) -> Result<()> {
    let mut buf = [0u8; 2048];
    loop {
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => {
                if let Some(response) =
                    respond_hsfz_discovery_datagram(&buf[..n], brand)
                {
                    socket.send_to(&response, from).map_err(io_error)?;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                return Ok(())
            }
            Err(e) => return Err(io_error(e)),
        }
    }
}

/// Convenience helper: logical address used for an ECU over HSFZ/DoIP.
pub fn logical_address(brand: &BrandProfile, index: usize) -> Option<u16> {
    logical_address_for_ecu(brand, index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::obd::ObdClient;
    use crate::sim::{sim_key_for_seed, WRITABLE_CODING_DID};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;

    fn spawn_server(brand: &'static BrandProfile) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                let _ = serve_hsfz_one(stream, brand);
            }
        });
        (addr, handle)
    }

    #[test]
    fn frame_codec_matches_hsfz_reference_vectors() {
        // Request 22 F1 90 to DME (0x12): len=5 (2 addr + 3 UDS), 00 01, F4 12.
        let req = encode_diagnostic_request(0xF4, 0x12, &[0x22, 0xF1, 0x90]).unwrap();
        assert_eq!(
            req,
            vec![0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xF4, 0x12, 0x22, 0xF1, 0x90]
        );
        // Response 62 F1 90 "VIN..." from 0x12 to 0xF4.
        let body = {
            let mut b = vec![0x12, 0xF4, 0x62, 0xF1, 0x90];
            b.extend_from_slice(b"VF112345678901234");
            b
        };
        let resp = encode_hsfz(HSFZ_CTRL_DATA, &body).unwrap();
        let (decoded, used) = HsfzFrame::decode(&resp).unwrap();
        assert_eq!(used, resp.len());
        assert_eq!(decoded.control, HSFZ_CTRL_DATA);
        assert_eq!(decoded.payload, body);
        // Alive check reply is exactly 7 bytes [0,0,0,1,0x00,0x13,0xF4].
        assert_eq!(alive_reply_bytes(0xF4), [0, 0, 0, 1, 0x00, 0x13, 0xF4]);
        // UDP identification probe is verbatim 00 00 00 00 00 11.
        assert_eq!(HSFZ_IDENT_REQUEST, [0, 0, 0, 0, 0, 0x11]);
        let ident = encode_hsfz_ident_response("WBA8A9108K1234567", 0x10).unwrap();
        assert_eq!(&ident[..3], &[0, 0, 0]);
        assert_eq!(&ident[4..6], &[0x00, 0x11]);
        let (frame, _) = HsfzFrame::decode(&ident).unwrap();
        assert_eq!(frame.control, HSFZ_CTRL_IDENT);
        let (vin, diag) = parse_ident_payload(&frame.payload);
        assert_eq!(vin.as_deref(), Some("WBA8A9108K1234567"));
        assert_eq!(diag, Some(0x10));
    }

    #[test]
    fn frame_codec_rejects_truncated_oversized_and_empty_requests() {
        assert!(HsfzFrame::decode(&[0, 0, 0]).is_err());
        assert!(HsfzFrame::decode(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 1]).is_err());
        assert!(HsfzFrame::decode(&[0, 0, 0, 4, 0, 1, 0xF4]).is_err());
        assert!(encode_diagnostic_request(0xF4, 0x12, &[]).is_err());
        assert!(HsfzFrame {
            control: HSFZ_CTRL_DATA,
            payload: vec![0; HSFZ_MAX_PAYLOAD + 1],
        }
        .encode()
        .is_err());
        // Fuzz-ish: arbitrary bytes never panic.
        let mut state: u32 = 0x1234_5678;
        for _ in 0..500 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let len = (state % 64) as usize;
            let bytes: Vec<u8> = (0..len)
                .map(|i| ((state >> (i % 24)) & 0xFF) as u8)
                .collect();
            let _ = HsfzFrame::decode(&bytes);
        }
    }

    #[test]
    fn ecu_address_mapping_uses_bmw_diag_addresses_and_roundtrips() {
        let bmw = by_id("bmw").unwrap();
        assert_eq!(hsfz_ecu_address(bmw, 0), Some(0x12)); // DME
        assert_eq!(hsfz_ecu_address(bmw, 1), Some(0x29)); // DSC
        assert_eq!(hsfz_ecu_address(bmw, 2), Some(0x40)); // CAS/FEM
        assert_eq!(hsfz_ecu_address(bmw, 3), Some(0x18)); // EGS
        assert_eq!(hsfz_ecu_address(bmw, 4), Some(0x01)); // ACSM
        assert_eq!(hsfz_ecu_address(bmw, 5), Some(0x60)); // KOMBI
        assert_eq!(hsfz_ecu_address(bmw, 6), Some(0x30)); // EPS
        assert_eq!(ecu_index_for_hsfz_address(bmw, 0x12), Some(0));
        assert_eq!(ecu_index_for_hsfz_address(bmw, 0x18), Some(3));
        // 0x600 + addr convention is honoured for arbitrary response ids.
        assert_eq!(oem_logical_address("bmw", 0, "Custom", 0x616), Some(0x16));
    }

    #[test]
    fn hsfz_tcp_loopback_uds_obd_and_real_mode_gate() {
        let brand = by_id("bmw").unwrap();
        let (addr, handle) = spawn_server(brand);
        let mut transport = HsfzTransport::connect(&addr, brand).unwrap();
        assert_eq!(transport.tester_address(), 0xF4);
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
            client
                .diagnostic_session_control(req, crate::sim::SESSION_EXTENDED)
                .unwrap();
            client
                .security_access(req, 0x01, sim_key_for_seed)
                .unwrap();
            let coding: Vec<u8> = (0..16u8).map(|i| 0x30 + i).collect();
            client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
            assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);
        }
        // OBD functional addressing works unchanged.
        let mut obd = ObdClient::new(&mut transport, SafetyMode::Simulation);
        assert_eq!(obd.read_vin().unwrap(), brand.vin);
        assert!(obd.read_pid(0x0C).unwrap().value.unwrap() > 0.0);
        drop(obd);
        drop(transport);
        handle.join().unwrap();

        // RealReadOnly blocks writes before they reach HSFZ.
        let (addr, handle) = spawn_server(brand);
        let mut transport = HsfzTransport::connect(&addr, brand).unwrap();
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        assert!(matches!(
            client.write_did(req, WRITABLE_CODING_DID, &[1, 2, 3, 4]),
            Err(Error::Blocked(_))
        ));
        drop(client);
        drop(transport);
        handle.join().unwrap();
    }

    #[test]
    fn hsfz_client_answers_alive_check_and_retries_busy() {
        let brand = by_id("bmw").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_nodelay(true);
            // Read request: F4 -> 12, 3E 00.
            let req = read_hsfz_frame(&mut stream).unwrap();
            assert_eq!(req.control, HSFZ_CTRL_DATA);
            assert_eq!(&req.payload[..3], &[0xF4, 0x12, 0x3E]);
            // Send ACK echo.
            write_frame(
                &mut stream,
                &HsfzFrame {
                    control: HSFZ_CTRL_ACK,
                    payload: req.payload.clone(),
                },
            )
            .unwrap();
            // Send alive check (len 1, ctrl 0x0012, payload 0x00) and expect
            // the exact 7-byte 0x0013 reply.
            write_frame(
                &mut stream,
                &HsfzFrame {
                    control: HSFZ_CTRL_ALIVE_CHECK,
                    payload: vec![0x00],
                },
            )
            .unwrap();
            let mut alive = [0u8; 7];
            stream.read_exact(&mut alive).unwrap();
            assert_eq!(alive, alive_reply_bytes(0xF4));
            // ResponsePending is skipped without a retry.
            write_frame(
                &mut stream,
                &HsfzFrame {
                    control: HSFZ_CTRL_DATA,
                    payload: vec![0x12, 0xF4, 0x7F, 0x3E, 0x78],
                },
            )
            .unwrap();
            // Two busy replies; each must be followed by a retried request.
            for _ in 0..2 {
                write_frame(
                    &mut stream,
                    &HsfzFrame {
                        control: HSFZ_CTRL_DATA,
                        payload: vec![0x12, 0xF4, 0x7F, 0x3E, 0x21],
                    },
                )
                .unwrap();
                let retry = read_hsfz_frame(&mut stream).unwrap();
                assert_eq!(retry.control, HSFZ_CTRL_DATA);
                assert_eq!(&retry.payload[..4], &[0xF4, 0x12, 0x3E, 0x00]);
            }
            write_frame(
                &mut stream,
                &HsfzFrame {
                    control: HSFZ_CTRL_DATA,
                    payload: vec![0x12, 0xF4, 0x7E, 0x00],
                },
            )
            .unwrap();
        });
        let mut transport = HsfzTransport::connect(&addr, brand).unwrap();
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        client.tester_present(brand.ecus[0].request_id).unwrap();
        drop(client);
        drop(transport);
        handle.join().unwrap();
    }

    #[test]
    fn hsfz_server_reports_error_for_unknown_target() {
        let brand = by_id("bmw").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = serve_hsfz_one(stream, brand);
        });
        let mut stream = TcpStream::connect(&addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let req = encode_diagnostic_request(0xF4, 0x77, &[0x3E, 0x00]).unwrap();
        stream.write_all(&req).unwrap();
        let ack = read_hsfz_frame(&mut stream).unwrap();
        assert_eq!(ack.control, HSFZ_CTRL_ACK);
        let err = read_hsfz_frame(&mut stream).unwrap();
        assert_eq!(err.control, HSFZ_CTRL_SERVER_ERROR_START);
        drop(stream);
        handle.join().unwrap();

        // Client maps the server error control word to a protocol error.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_hsfz_frame(&mut stream);
            let _ = write_frame(
                &mut stream,
                &HsfzFrame {
                    control: HSFZ_CTRL_SERVER_ERROR_START,
                    payload: vec![],
                },
            );
        });
        let mut transport = HsfzTransport::connect(&addr, brand).unwrap();
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        assert!(matches!(
            client.tester_present(brand.ecus[0].request_id),
            Err(Error::Protocol(_))
        ));
        drop(client);
        drop(transport);
        handle.join().unwrap();
    }

    #[test]
    fn hsfz_udp_discovery_loopback_returns_gateway_ip_and_vin() {
        let brand = by_id("bmw").unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(150)))
            .unwrap();
        let addr = socket.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || serve_hsfz_discovery_udp(socket, brand));
        let gateways = discover_hsfz(&addr, Duration::from_millis(100)).unwrap();
        handle.join().unwrap().unwrap();
        assert_eq!(gateways.len(), 1);
        assert_eq!(gateways[0].ip, Ipv4Addr::LOCALHOST);
        assert_eq!(gateways[0].vin.as_deref(), Some(brand.vin));
        assert_eq!(gateways[0].diag_address, Some(0x10));
    }

    #[test]
    fn hsfz_udp_discovery_rejects_non_probe_and_supports_once_helper() {
        let brand = by_id("bmw").unwrap();
        assert!(respond_hsfz_discovery_datagram(&[1, 2, 3], brand).is_none());
        let response = respond_hsfz_discovery_datagram(&HSFZ_IDENT_REQUEST, brand).unwrap();
        let (frame, _) = HsfzFrame::decode(&response).unwrap();
        assert_eq!(frame.control, HSFZ_CTRL_IDENT);
        assert!(String::from_utf8_lossy(&frame.payload).contains(brand.vin));

        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let addr = socket.local_addr().unwrap();
        let handle = std::thread::spawn(move || serve_hsfz_discovery_once(&socket, brand));
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        client.send_to(&HSFZ_IDENT_REQUEST, addr).unwrap();
        let mut buf = [0u8; 512];
        let (n, _) = client.recv_from(&mut buf).unwrap();
        let (frame, _) = HsfzFrame::decode(&buf[..n]).unwrap();
        assert_eq!(frame.control, HSFZ_CTRL_IDENT);
        assert!(handle.join().unwrap().unwrap());
    }
}
