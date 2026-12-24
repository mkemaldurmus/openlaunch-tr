//! ELM327/STN-style ASCII transport over a byte stream (TCP or serial) and a
//! matching in-process ELM327 server backed by any raw-frame Transport.
//! Std-only: no external crates.
//!
//! Wire format used (raw CAN mode):
//! - Client sends `ATZ`, `ATE0`, `ATL0`, `ATS1`, `ATH1`, `ATCAF0`, `ATSP6`
//!   (11-bit 500 kbps) or `ATSP7` (29-bit 500 kbps), then `ATSH<3-hex-id>` for
//!   standard headers or `ATCP <hh>` + `ATSH <hh> <hh> <hh>` for 29-bit ids.
//! - Data requests are hex bytes (framed ISO-TP payload, PCI byte included).
//! - Each response frame line is `<id> <byte> <byte> ...` with `ATH1`; 11-bit
//!   ids use 3 hex digits, 29-bit ids use 8. `NO DATA` means no ECU answered.
//!   Every response ends with the `>` prompt.
//! - STN adapters (vLinker FS / OBDLink EX) switch buses with `STP33`
//!   (HS-CAN 500 kbps) and `STP53` (Ford MS-CAN 125 kbps).

use crate::serial::SerialPort;
use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

fn io_err(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

/// CAN bus selected on an STN-capable adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanBus {
    /// Standard OBD HS-CAN, 500 kbps (`STP33`).
    HighSpeed,
    /// Ford MS-CAN, 125 kbps (`STP53`).
    MsCan,
}

impl CanBus {
    pub fn as_str(self) -> &'static str {
        match self {
            CanBus::HighSpeed => "hs",
            CanBus::MsCan => "ms",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "hs" | "hscan" | "hs-can" | "high" | "highspeed" => Some(CanBus::HighSpeed),
            "ms" | "mscan" | "ms-can" | "medium" => Some(CanBus::MsCan),
            _ => None,
        }
    }
}

/// A connected ELM327 stream: TCP socket or serial port.
pub enum Elm327Stream {
    Tcp(TcpStream),
    Serial(SerialPort),
}

impl Read for Elm327Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Elm327Stream::Tcp(s) => s.read(buf),
            Elm327Stream::Serial(s) => s.read(buf),
        }
    }
}

impl Write for Elm327Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Elm327Stream::Tcp(s) => s.write(buf),
            Elm327Stream::Serial(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Elm327Stream::Tcp(s) => s.flush(),
            Elm327Stream::Serial(s) => s.flush(),
        }
    }
}

/// Raw-frame Transport that speaks ELM327 ASCII over any Read+Write stream.
pub struct Elm327Transport<S: Read + Write> {
    stream: S,
    current_header: Option<(u32, bool)>,
    /// Current ELM327 protocol number: 3 = ISO 9141-2 K-Line,
    /// 4 = ISO 14230 KWP2000 5-baud, 5 = ISO 14230 KWP2000 fast init,
    /// 6 = CAN 11-bit 500k, 7 = CAN 29-bit 500k, 8 = CAN 11-bit 250k,
    /// 9 = CAN 29-bit 250k.
    protocol: u8,
    pending: VecDeque<Frame>,
}

impl<S: Read + Write> Elm327Transport<S> {
    pub fn new(stream: S) -> Result<Self> {
        let mut transport = Elm327Transport {
            stream,
            current_header: None,
            protocol: 6,
            pending: VecDeque::new(),
        };
        transport.command("ATZ")?;
        for cmd in ["ATE0", "ATL0", "ATS1", "ATH1", "ATCAF0", "ATSP6"] {
            let resp = transport.command(cmd)?;
            if resp.trim() == "?" {
                return Err(Error::Protocol(format!("ELM327 does not support {cmd}")));
            }
        }
        transport.protocol = 6;
        Ok(transport)
    }

    fn command(&mut self, cmd: &str) -> Result<String> {
        self.stream.write_all(cmd.as_bytes()).map_err(io_err)?;
        self.stream.write_all(b"\r").map_err(io_err)?;
        self.stream.flush().map_err(io_err)?;
        self.read_until_prompt()
    }

    fn read_until_prompt(&mut self) -> Result<String> {
        let mut out = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            let n = self.stream.read(&mut byte).map_err(io_err)?;
            if n == 0 {
                return Err(Error::Io("ELM327 connection closed".into()));
            }
            if byte[0] == b'>' {
                break;
            }
            out.push(byte[0]);
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Switch the adapter's CAN bus. Uses STN `STP33` / `STP53`; plain
    /// ELM327 clones fall back to `ATSP6` for HS-CAN and report an error for
    /// MS-CAN (which requires STN hardware plus the pin 3/11 connection).
    pub fn set_can_bus(&mut self, bus: CanBus) -> Result<()> {
        let (cmd, fallback) = match bus {
            CanBus::HighSpeed => ("STP33", true),
            CanBus::MsCan => ("STP53", false),
        };
        let resp = self.command(cmd)?;
        let trimmed = resp.trim();
        if trimmed == "?" {
            if fallback {
                let resp = self.command("ATSP6")?;
                if !resp.contains("OK") {
                    return Err(Error::Protocol(format!(
                        "ELM327 rejected ATSP6: {}",
                        resp.trim()
                    )));
                }
            } else {
                return Err(Error::Protocol(
                    "adapter does not support MS-CAN switching (STP53 rejected); STN-based adapter required"
                        .into(),
                ));
            }
        } else if !trimmed.contains("OK") {
            return Err(Error::Protocol(format!(
                "adapter rejected {cmd}: {trimmed}"
            )));
        }
        self.protocol = 6;
        self.current_header = None;
        Ok(())
    }

    /// Select an ELM327 protocol (`ATSP<hex>`): 3 = ISO 9141-2 K-Line,
    /// 4 = ISO 14230 KWP2000 5-baud, 5 = ISO 14230 KWP2000 fast init,
    /// 6 = CAN 11-bit 500k, 7 = CAN 29-bit 500k, 8 = CAN 11-bit 250k,
    /// 9 = CAN 29-bit 250k.
    pub fn set_elm_protocol(&mut self, protocol: u8) -> Result<()> {
        let cmd = format!("ATSP{protocol:X}");
        let resp = self.command(&cmd)?;
        let trimmed = resp.trim();
        if trimmed == "?" || !trimmed.contains("OK") {
            return Err(Error::Protocol(format!(
                "ELM327 rejected {cmd}: {trimmed}"
            )));
        }
        self.protocol = protocol;
        self.current_header = None;
        Ok(())
    }

    /// Probe the K-Line phase used by `auto`: try ISO 9141-2 (`ATSP3`),
    /// KWP2000 5-baud (`ATSP4`) and KWP2000 fast init (`ATSP5`), send OBD
    /// Mode 09 PID 02 (`0902`) with headers off and scan the hex response
    /// for a 17-character VIN. Always restores `ATH1` + `ATSP6` afterwards.
    pub fn probe_kline_vin(&mut self) -> Result<String> {
        let mut errors: Vec<String> = Vec::new();
        let mut found: Option<String> = None;
        for protocol in [3u8, 4u8, 5u8] {
            if let Err(e) = self.set_elm_protocol(protocol) {
                errors.push(format!("ATSP{protocol:X}: {e}"));
                continue;
            }
            let _ = self.command("ATH0");
            let resp = self.command("0902");
            match resp {
                Ok(text) => {
                    if let Some(vin) = crate::vin::find_vin_in_hex_text(&text) {
                        if let Ok(valid) = crate::vin::validate_vin(&vin) {
                            found = Some(valid);
                            break;
                        }
                    }
                    errors.push(format!(
                        "ATSP{protocol:X}: no VIN in response {}",
                        text.trim().replace(['\r', '\n'], " ")
                    ));
                }
                Err(e) => errors.push(format!("ATSP{protocol:X}: {e}")),
            }
        }
        // Restore the adapter to CAN 11-bit 500k with headers on, whether
        // the probe succeeded or every K-Line protocol failed.
        let _ = self.command("ATH1");
        let _ = self.set_elm_protocol(6);
        if let Some(vin) = found {
            return Ok(vin);
        }
        Err(Error::Protocol(format!(
            "K-Line VIN probe failed: {}",
            errors.join("; ")
        )))
    }

    fn set_header(&mut self, id: u32, extended: bool) -> Result<()> {
        if extended {
            if id > 0x1FFF_FFFF {
                return Err(Error::Protocol(format!(
                    "29-bit CAN id 0x{id:X} out of range"
                )));
            }
        } else if id > 0x7FF {
            return Err(Error::Protocol(format!(
                "11-bit CAN id 0x{id:X} out of range"
            )));
        }
        if self.current_header == Some((id, extended)) {
            return Ok(());
        }
        if extended {
            if self.protocol != 7 {
                self.set_elm_protocol(7)?;
            }
            let cp = (id >> 24) & 0x1F;
            let resp = self.command(&format!("ATCP {cp:02X}"))?;
            if !resp.contains("OK") {
                return Err(Error::Protocol(format!(
                    "ELM327 rejected 29-bit priority 0x{cp:02X}: {}",
                    resp.trim()
                )));
            }
            let b2 = (id >> 16) & 0xFF;
            let b1 = (id >> 8) & 0xFF;
            let b0 = id & 0xFF;
            let resp = self.command(&format!("ATSH {b2:02X} {b1:02X} {b0:02X}"))?;
            if !resp.contains("OK") {
                return Err(Error::Protocol(format!(
                    "ELM327 rejected header 0x{id:08X}: {}",
                    resp.trim()
                )));
            }
        } else {
            if self.protocol != 6 {
                self.set_elm_protocol(6)?;
            }
            let resp = self.command(&format!("ATSH{id:03X}"))?;
            if !resp.contains("OK") {
                return Err(Error::Protocol(format!(
                    "ELM327 rejected header 0x{id:03X}: {}",
                    resp.trim()
                )));
            }
        }
        self.current_header = Some((id, extended));
        Ok(())
    }
}

impl Elm327Transport<TcpStream> {
    pub fn connect_tcp(addr: &str) -> Result<Self> {
        let stream = TcpStream::connect(addr)
            .map_err(|e| Error::Io(format!("tcp connect {addr}: {e}")))?;
        let _ = stream.set_nodelay(true);
        Self::new(stream)
    }
}

impl Elm327Transport<SerialPort> {
    /// Open a serial port (e.g. `/dev/ttyUSB0` for a vLinker FS / OBDLink EX)
    /// and initialize the ELM327/STN adapter.
    pub fn connect_serial(path: &str, baud: u32) -> Result<Self> {
        let port = SerialPort::open(path, baud)?;
        Self::new(port)
    }
}

impl Elm327Stream {
    /// Open `host:port` (TCP) or a serial device path (anything without a
    /// colon) without running the CAN adapter initialization.
    pub fn connect(addr: &str, baud: u32) -> Result<Self> {
        if addr.contains(':') {
            let stream = TcpStream::connect(addr)
                .map_err(|e| Error::Io(format!("tcp connect {addr}: {e}")))?;
            let _ = stream.set_nodelay(true);
            Ok(Elm327Stream::Tcp(stream))
        } else {
            Ok(Elm327Stream::Serial(SerialPort::open(addr, baud)?))
        }
    }
}

impl Elm327Transport<Elm327Stream> {
    /// Connect to `host:port` (TCP) or a serial device path (anything without
    /// a colon), then initialize the adapter.
    pub fn connect(addr: &str, baud: u32) -> Result<Self> {
        Self::new(Elm327Stream::connect(addr, baud)?)
    }
}

fn parse_response_frames(resp: &str) -> Vec<Frame> {
    let mut frames = Vec::new();
    for raw_line in resp.split(['\r', '\n']) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        if !tokens[0].chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let Ok(id) = u32::from_str_radix(tokens[0], 16) else {
            continue;
        };
        let extended = tokens[0].len() > 3 || id > 0x7FF;
        if extended && id > 0x1FFF_FFFF {
            continue;
        }
        let mut data = Vec::new();
        let mut valid = true;
        for tok in &tokens[1..] {
            if tok.len() % 2 != 0 || !tok.chars().all(|c| c.is_ascii_hexdigit()) {
                valid = false;
                break;
            }
            for i in (0..tok.len()).step_by(2) {
                match u8::from_str_radix(&tok[i..i + 2], 16) {
                    Ok(b) => data.push(b),
                    Err(_) => {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid {
                break;
            }
        }
        if valid && !data.is_empty() {
            frames.push(Frame { id, extended, data });
        }
    }
    frames
}

impl<S: Read + Write> Transport for Elm327Transport<S> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        // Flow Control after a multi-frame response: when ELM already
        // delivered the consecutive frames in `pending` (e.g. the adapter
        // drained the whole ECU response in one command), no extra ELM
        // command should be sent. When the ECU is actually waiting for FC
        // (`pending` empty), transmit the FC frame below as a normal command.
        if frame
            .data
            .first()
            .is_some_and(|b| (0x30..=0x32).contains(b))
            && !self.pending.is_empty()
        {
            return Ok(());
        }
        self.set_header(frame.id, frame.extended)?;
        let mut cmd = String::with_capacity(frame.data.len() * 2);
        for b in &frame.data {
            cmd.push_str(&format!("{b:02X}"));
        }
        let resp = self.command(&cmd)?;
        for f in parse_response_frames(&resp) {
            self.pending.push_back(f);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.pending.pop_front())
    }

    fn drain_rx(&mut self) -> Vec<Frame> {
        self.pending.drain(..).collect()
    }
}

/// Stateful ELM327 command handler around a raw-frame backend Transport.
pub struct Elm327Server<T: Transport> {
    transport: T,
    header: u32,
    extended: bool,
    headers_on: bool,
    echo: bool,
    protocol: u8,
    bus: CanBus,
}

impl<T: Transport> Elm327Server<T> {
    pub fn new(transport: T) -> Self {
        Elm327Server {
            transport,
            header: 0x7E0,
            extended: false,
            headers_on: true,
            echo: false,
            protocol: 6,
            bus: CanBus::HighSpeed,
        }
    }

    pub fn bus(&self) -> CanBus {
        self.bus
    }

    pub fn protocol(&self) -> u8 {
        self.protocol
    }

    /// Handle one command line and return the response text (without the `>`).
    pub fn handle_line(&mut self, line: &str) -> String {
        // ELM327/STN accepts commands with spaces; strip them before parsing.
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.is_empty() {
            return String::new();
        }
        let upper = compact.to_ascii_uppercase();
        if let Some(args) = upper.strip_prefix("AT") {
            return self.handle_at(args);
        }
        if let Some(args) = upper.strip_prefix("ST") {
            return self.handle_st(args);
        }
        // Raw CAN frame payload as hex bytes.
        if !upper.len().is_multiple_of(2) || !upper.chars().all(|c| c.is_ascii_hexdigit()) {
            return "?".into();
        }
        let data: Vec<u8> = (0..upper.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&upper[i..i + 2], 16).expect("validated hex"))
            .collect();
        let frame = if self.extended {
            Frame::extended(self.header, data)
        } else {
            Frame::standard(self.header, data)
        };
        if let Err(e) = self.transport.send(&frame) {
            return format!("CAN ERROR: {e}");
        }
        let mut lines = Vec::new();
        while let Ok(Some(resp)) = self.transport.recv() {
            lines.push(self.format_frame(&resp));
        }
        if lines.is_empty() {
            "NO DATA".into()
        } else {
            lines.join("\r")
        }
    }

    fn handle_at(&mut self, args: &str) -> String {
        match args {
            "Z" => {
                self.header = 0x7E0;
                self.extended = false;
                self.headers_on = true;
                self.echo = false;
                self.protocol = 6;
                self.bus = CanBus::HighSpeed;
                "ELM327 v1.5".into()
            }
            "E0" => {
                self.echo = false;
                "OK".into()
            }
            "E1" => {
                self.echo = true;
                "OK".into()
            }
            "H0" => {
                self.headers_on = false;
                "OK".into()
            }
            "H1" => {
                self.headers_on = true;
                "OK".into()
            }
            "L0" | "L1" | "S0" | "S1" | "CAF0" | "CAF1" | "AL" => "OK".into(),
            "DPN" => format!("A{:X}", self.protocol),
            "DP" => {
                if self.extended || self.protocol == 7 {
                    "ISO 15765-4 (CAN 29/500)".into()
                } else {
                    "ISO 15765-4 (CAN 11/500)".into()
                }
            }
            "RV" => "14.2V".into(),
            "I" => "ELM327 v1.5".into(),
            "@1" => "OpenLaunch-Sim".into(),
            _ => {
                if let Some(rest) = args.strip_prefix("CP") {
                    if rest.len() == 2 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(prio) = u8::from_str_radix(rest, 16) {
                            if prio <= 0x1F {
                                self.header =
                                    ((prio as u32) << 24) | (self.header & 0x00FF_FFFF);
                                self.extended = true;
                                return "OK".into();
                            }
                        }
                    }
                    return "?".into();
                }
                if let Some(rest) = args.strip_prefix("SH") {
                    if rest.len() == 3 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(id) = u32::from_str_radix(rest, 16) {
                            self.header = id;
                            self.extended = false;
                            return "OK".into();
                        }
                    } else if rest.len() == 6 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(low) = u32::from_str_radix(rest, 16) {
                            let top = if self.extended {
                                self.header & 0x1F00_0000
                            } else {
                                0
                            };
                            self.header = top | (low & 0x00FF_FFFF);
                            self.extended = true;
                            return "OK".into();
                        }
                    } else if rest.len() == 8 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(id) = u32::from_str_radix(rest, 16) {
                            if id <= 0x1FFF_FFFF {
                                self.header = id;
                                self.extended = true;
                                return "OK".into();
                            }
                        }
                    }
                    return "?".into();
                }
                if let Some(rest) = args.strip_prefix("SP") {
                    if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(protocol) = u8::from_str_radix(rest, 16) {
                            self.protocol = protocol;
                            return "OK".into();
                        }
                    }
                    return "?".into();
                }
                if let Some(rest) = args.strip_prefix("PP") {
                    if rest.len() >= 4 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        return "OK".into();
                    }
                    return "?".into();
                }
                "?".into()
            }
        }
    }

    fn handle_st(&mut self, args: &str) -> String {
        match args {
            "I" => "STN2120 v5.1.0".into(),
            "DI" => "STN2120 OpenLaunch-Sim".into(),
            _ => {
                if let Some(rest) = args.strip_prefix('P') {
                    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
                        return "?".into();
                    }
                    match rest {
                        "33" => {
                            self.bus = CanBus::HighSpeed;
                            self.protocol = 6;
                        }
                        "53" => {
                            self.bus = CanBus::MsCan;
                            self.protocol = 6;
                        }
                        _ => {}
                    }
                    self.header = 0x7E0;
                    self.extended = false;
                    return "OK".into();
                }
                "?".into()
            }
        }
    }

    fn format_frame(&self, frame: &Frame) -> String {
        let data: Vec<String> = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        if self.headers_on {
            if frame.extended || frame.id > 0x7FF {
                format!("{:08X} {}", frame.id, data.join(" "))
            } else {
                format!("{:03X} {}", frame.id, data.join(" "))
            }
        } else {
            data.join(" ")
        }
    }
}

/// Serve one connected client (TCP stream or any Read+Write) until EOF.
pub fn handle_elm327_connection<S: Read + Write, T: Transport>(
    mut stream: S,
    transport: T,
) -> std::io::Result<()> {
    let mut server = Elm327Server::new(transport);
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Ok(());
        }
        match byte[0] {
            b'\r' | b'\n' => {
                if line.is_empty() {
                    continue;
                }
                let cmd = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                let response = server.handle_line(&cmd);
                let mut out = String::new();
                if server.echo {
                    out.push_str(cmd.trim());
                    out.push('\r');
                }
                if !response.is_empty() {
                    out.push_str(&response);
                    out.push('\r');
                }
                out.push('>');
                stream.write_all(out.as_bytes())?;
                stream.flush()?;
            }
            b => line.push(b),
        }
    }
}

/// Accept ELM327 TCP connections forever, creating a fresh backend transport
/// per connection.
pub fn serve_elm327<T, F>(listener: TcpListener, mut make_transport: F) -> std::io::Result<()>
where
    T: Transport,
    F: FnMut() -> T,
{
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let _ = stream.set_nodelay(true);
        let transport = make_transport();
        let _ = handle_elm327_connection(stream, transport);
    }
    Ok(())
}

impl<S: Read + Write> crate::auto_detect::AutoTransport for Elm327Transport<S> {
    fn prepare_auto_phase(&mut self, phase: crate::auto_detect::AutoPhase) -> Result<()> {
        let protocol = match phase {
            crate::auto_detect::AutoPhase::Can11Bit500k => 6,
            crate::auto_detect::AutoPhase::Can29Bit500k => 7,
            crate::auto_detect::AutoPhase::Can11Bit250k => 8,
            crate::auto_detect::AutoPhase::KLine => 4,
        };
        self.set_elm_protocol(protocol)
    }

    fn probe_kline_vin(&mut self) -> Result<String> {
        Elm327Transport::probe_kline_vin(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::{sim_key_for_seed, MockTransport, SESSION_EXTENDED, WRITABLE_CODING_DID};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::sync::{Arc, Mutex};

    /// Test backend that records sent frames and answers 29-bit requests on
    /// 0x18DA10F1 from 0x18DAF110 with TesterPresent positive response.
    struct ExtendedBackend {
        sent: Arc<Mutex<Vec<Frame>>>,
        inbox: VecDeque<Frame>,
    }

    impl ExtendedBackend {
        fn new() -> (Self, Arc<Mutex<Vec<Frame>>>) {
            let sent = Arc::new(Mutex::new(Vec::new()));
            (
                ExtendedBackend {
                    sent: Arc::clone(&sent),
                    inbox: VecDeque::new(),
                },
                sent,
            )
        }
    }

    impl Transport for ExtendedBackend {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.lock().unwrap().push(frame.clone());
            if frame.extended && frame.id == 0x18DA10F1 {
                let sub = frame.data.get(2).copied().unwrap_or(0);
                self.inbox
                    .push_back(Frame::extended(0x18DAF110, vec![0x02, 0x7E, sub]));
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.inbox.pop_front())
        }
    }

    #[test]
    fn server_handles_at_and_raw_frames() {
        let brand = by_id("renault").unwrap();
        let mut server = Elm327Server::new(MockTransport::new(brand));
        assert_eq!(server.handle_line("ATZ"), "ELM327 v1.5");
        assert_eq!(server.handle_line("ATE0"), "OK");
        assert_eq!(server.handle_line("ATH1"), "OK");
        assert_eq!(server.handle_line("ATS1"), "OK");
        assert_eq!(server.handle_line("ATCAF0"), "OK");
        assert_eq!(server.handle_line("ATSP6"), "OK");
        assert_eq!(server.handle_line("ATSH7E0"), "OK");
        assert_eq!(server.handle_line("ATBOGUS"), "?");
        assert_eq!(server.handle_line("STP33"), "OK");
        assert_eq!(server.bus(), CanBus::HighSpeed);
        assert_eq!(server.handle_line("STP53"), "OK");
        assert_eq!(server.bus(), CanBus::MsCan);
        assert!(server.handle_line("STI").starts_with("STN"));
        assert_eq!(server.handle_line("STBOGUS"), "?");
        let resp = server.handle_line("0322F190");
        assert!(resp.starts_with("7E8 10 14 62 F1 90"), "resp: {resp}");
        assert_eq!(server.handle_line("ATSH7EF"), "OK");
        assert_eq!(server.handle_line("0322F194"), "NO DATA");
    }

    #[test]
    fn server_supports_29bit_headers() {
        let (backend, sent) = ExtendedBackend::new();
        let mut server = Elm327Server::new(backend);
        assert_eq!(server.handle_line("ATZ"), "ELM327 v1.5");
        assert_eq!(server.handle_line("ATSP7"), "OK");
        assert_eq!(server.handle_line("ATCP 18"), "OK");
        assert_eq!(server.handle_line("ATSH DA 10 F1"), "OK");
        assert_eq!(server.handle_line("ATBOGUS"), "?");
        let resp = server.handle_line("02 3E 00");
        assert_eq!(resp, "18DAF110 02 7E 00");
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0], Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x00]));
        drop(sent);
        assert_eq!(server.handle_line("ATCP 20"), "?");
        assert_eq!(server.handle_line("ATSH 18DA10F1"), "OK");
        let resp = server.handle_line("023E00");
        assert_eq!(resp, "18DAF110 02 7E 00");
    }

    #[test]
    fn parser_handles_standard_and_extended_lines() {
        let frames = parse_response_frames(
            "7E8 02 7E 00\r\n18DAF110 02 7E 00\rNO DATA\rSEARCHING...\r",
        );
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], Frame::standard(0x7E8, vec![0x02, 0x7E, 0x00]));
        assert_eq!(
            frames[1],
            Frame::extended(0x18DAF110, vec![0x02, 0x7E, 0x00])
        );
        assert!(parse_response_frames("NO DATA\r").is_empty());
    }

    #[test]
    fn tcp_elm327_transport_end_to_end() {
        let brand = by_id("renault").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_elm327_connection(stream, MockTransport::new(brand)).unwrap();
        });

        let mut elm = Elm327Transport::connect_tcp(&addr.to_string()).unwrap();
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::Simulation);
            // 20-byte VIN response exercises multi-frame response over ELM.
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
            // Multi-frame request (FF/FC/CF) for a 16-byte write DID.
            client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
            client.security_access(req, 0x01, sim_key_for_seed).unwrap();
            let coding: Vec<u8> = (0..16u8).map(|i| 0x30 + i).collect();
            client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
            assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);
            assert_eq!(client.read_dtcs(req).unwrap().len(), brand.dtcs.len());
            client.clear_dtcs(req).unwrap();
            assert!(client.read_dtcs(req).unwrap().is_empty());
        }
        drop(elm);
        handle.join().unwrap();
    }

    #[test]
    fn tcp_elm327_transport_supports_29bit_frames() {
        let (backend, sent) = ExtendedBackend::new();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_elm327_connection(stream, backend).unwrap();
        });

        let mut elm = Elm327Transport::connect_tcp(&addr.to_string()).unwrap();
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::Simulation);
            let (response_id, data) = client
                .request_with_id(0x18DA10F1, &[0x3E, 0x00])
                .unwrap();
            assert_eq!(response_id, 0x18DAF110);
            assert_eq!(data, vec![0x7E, 0x00]);
        }
        drop(elm);
        handle.join().unwrap();
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].extended);
        assert_eq!(sent[0].id, 0x18DA10F1);
        assert_eq!(sent[0].data, vec![0x02, 0x3E, 0x00]);
    }

    #[test]
    fn ms_can_bus_switch_uses_stp53() {
        let brand = by_id("ford").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_elm327_connection(stream, MockTransport::new(brand)).unwrap();
        });

        let mut elm = Elm327Transport::connect_tcp(&addr.to_string()).unwrap();
        elm.set_can_bus(CanBus::MsCan).unwrap();
        let req = brand.ecus[2].request_id; // BCM 0x726
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::Simulation);
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        }
        drop(elm);
        handle.join().unwrap();
    }

    /// Minimal scripted ELM327 TCP server: accepts one client, records every
    /// CR-terminated command and replies with `respond(cmd) + "\r>"`.
    struct FakeElmServer {
        addr: std::net::SocketAddr,
        commands: Arc<Mutex<Vec<String>>>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl FakeElmServer {
        fn start<F>(mut respond: F) -> Self
        where
            F: FnMut(&str) -> String + Send + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let commands = Arc::new(Mutex::new(Vec::new()));
            let captured = Arc::clone(&commands);
            let handle = std::thread::spawn(move || {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let _ = stream.set_nodelay(true);
                let Ok(mut reader) = stream.try_clone() else {
                    return;
                };
                let mut line = Vec::new();
                let mut byte = [0u8; 1];
                loop {
                    match reader.read(&mut byte) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    if byte[0] == b'\r' || byte[0] == b'\n' {
                        if line.is_empty() {
                            continue;
                        }
                        let cmd = String::from_utf8_lossy(&line).into_owned();
                        line.clear();
                        captured.lock().unwrap().push(cmd.clone());
                        let response = respond(&cmd);
                        let mut out = String::new();
                        if !response.is_empty() {
                            out.push_str(&response);
                            out.push('\r');
                        }
                        out.push('>');
                        if stream.write_all(out.as_bytes()).is_err() {
                            break;
                        }
                        let _ = stream.flush();
                    } else {
                        line.push(byte[0]);
                    }
                }
            });
            FakeElmServer {
                addr,
                commands,
                handle: Some(handle),
            }
        }

        fn addr(&self) -> String {
            self.addr.to_string()
        }

        fn commands(&self) -> Vec<String> {
            self.commands.lock().unwrap().clone()
        }

        fn join(mut self) {
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    #[test]
    fn prepare_auto_phase_kline_selects_atsp4() {
        use crate::auto_detect::{AutoPhase, AutoTransport};
        let server = FakeElmServer::start(|cmd| match cmd {
            "ATZ" => "ELM327 v1.5".into(),
            cmd if cmd.starts_with("AT") => "OK".into(),
            _ => "NO DATA".into(),
        });
        let mut elm = Elm327Transport::connect_tcp(&server.addr()).unwrap();
        elm.prepare_auto_phase(AutoPhase::KLine).unwrap();
        let cmds = server.commands();
        assert_eq!(cmds.last().map(String::as_str), Some("ATSP4"), "{cmds:?}");
        drop(elm);
        server.join();
    }

    #[test]
    fn probe_kline_vin_uses_atsp4_and_restores_adapter() {
        let server = FakeElmServer::start(|cmd| match cmd {
            "ATZ" => "ELM327 v1.5".into(),
            "ATSP3" | "ATSP5" => "?".into(),
            "0902" => {
                "49 02 01 5A 46 41 33 35 36 30 30 30 30 36 31 32 33 34 35 36".into()
            }
            cmd if cmd.starts_with("AT") => "OK".into(),
            _ => "NO DATA".into(),
        });
        let mut elm = Elm327Transport::connect_tcp(&server.addr()).unwrap();
        let vin = elm.probe_kline_vin().unwrap();
        assert_eq!(vin, "ZFA35600006123456");
        let cmds = server.commands();
        let atsp3 = cmds
            .iter()
            .position(|c| c == "ATSP3")
            .expect("ATSP3 was tried");
        let atsp4 = cmds
            .iter()
            .position(|c| c == "ATSP4")
            .expect("ATSP4 was tried");
        assert!(atsp3 < atsp4, "{cmds:?}");
        assert_eq!(
            cmds.iter().filter(|c| *c == "ATSP4").count(),
            1,
            "{cmds:?}"
        );
        assert!(!cmds.iter().any(|c| c == "ATSP5"), "{cmds:?}");
        let tail: Vec<&str> = cmds[cmds.len() - 2..].iter().map(String::as_str).collect();
        assert_eq!(tail, vec!["ATH1", "ATSP6"], "{cmds:?}");
        drop(elm);
        server.join();
    }

    #[test]
    fn probe_kline_vin_restores_adapter_when_all_protocols_fail() {
        let server = FakeElmServer::start(|cmd| match cmd {
            "ATZ" => "ELM327 v1.5".into(),
            "ATSP3" | "ATSP4" | "ATSP5" => "?".into(),
            cmd if cmd.starts_with("AT") => "OK".into(),
            _ => "NO DATA".into(),
        });
        let mut elm = Elm327Transport::connect_tcp(&server.addr()).unwrap();
        let err = elm.probe_kline_vin().unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref m) if m.contains("K-Line VIN probe failed")),
            "{err:?}"
        );
        let cmds = server.commands();
        let p3 = cmds.iter().position(|c| c == "ATSP3").unwrap();
        let p4 = cmds.iter().position(|c| c == "ATSP4").unwrap();
        let p5 = cmds.iter().position(|c| c == "ATSP5").unwrap();
        assert!(p3 < p4 && p4 < p5, "{cmds:?}");
        let tail: Vec<&str> = cmds[cmds.len() - 2..].iter().map(String::as_str).collect();
        assert_eq!(tail, vec!["ATH1", "ATSP6"], "{cmds:?}");
        drop(elm);
        server.join();
    }

    #[test]
    fn fake_elm_awaits_nrc_0x78_then_returns_positive_response() {
        let server = FakeElmServer::start(|cmd| match cmd {
            "ATZ" => "ELM327 v1.5".into(),
            "0322F190" => "7E8 03 7F 22 78\r7E8 04 62 F1 90 41".into(),
            cmd if cmd.starts_with("AT") => "OK".into(),
            _ => "NO DATA".into(),
        });
        let mut elm = Elm327Transport::connect_tcp(&server.addr()).unwrap();
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::RealReadOnly);
            let data = client.read_did(0x7E0, 0xF190).unwrap();
            assert_eq!(data, vec![0x41]);
        }
        let cmds = server.commands();
        assert!(cmds.iter().any(|c| c == "0322F190"), "{cmds:?}");
        drop(elm);
        server.join();
    }

    #[test]
    fn fake_elm_multi_frame_vin_response_over_one_reply() {
        let server = FakeElmServer::start(|cmd| match cmd {
            "ATZ" => "ELM327 v1.5".into(),
            "0322F190" => concat!(
                "7E8 10 14 62 F1 90 56 46 31\r",
                "7E8 21 31 32 33 34 35 36 37\r",
                "7E8 22 38 39 30 31 32 33 34"
            )
            .into(),
            cmd if cmd.starts_with("AT") => "OK".into(),
            _ => "NO DATA".into(),
        });
        let mut elm = Elm327Transport::connect_tcp(&server.addr()).unwrap();
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::RealReadOnly);
            let vin = client.read_did(0x7E0, 0xF190).unwrap();
            assert_eq!(vin, b"VF112345678901234".to_vec());
        }
        let cmds = server.commands();
        assert!(cmds.iter().any(|c| c == "0322F190"), "{cmds:?}");
        assert_eq!(
            cmds.iter().filter(|c| *c == "0322F190").count(),
            1,
            "{cmds:?}"
        );
        // Any Flow Control / later command is answered "NO DATA" without
        // crashing; the remaining CFs from the original reply stay queued.
        drop(elm);
        server.join();
    }
}
