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
    /// Update the read timeout used by passive monitor reads.
    pub fn set_read_timeout(&mut self, timeout: std::time::Duration) -> Result<()> {
        match self {
            Elm327Stream::Tcp(stream) => stream
                .set_read_timeout(Some(timeout))
                .map_err(|e| Error::Io(format!("set TCP read timeout: {e}"))),
            Elm327Stream::Serial(port) => {
                port.set_timeout(timeout).map_err(|e| {
                    Error::Io(format!("set serial read timeout: {e}"))
                })
            }
        }
    }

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

// ---------------------------------------------------------------------------
// STN22xx / vLinker CAN-FD read-only helpers
// ---------------------------------------------------------------------------

/// Maximum CAN-FD payload length in bytes.
pub const ELM_CANFD_MAX_BYTES: usize = 64;
/// CAN-FD DLC nibble -> payload length mapping.
pub const ELM_CANFD_DLC_LENGTHS: [usize; 16] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64,
];

/// Map a CAN-FD payload length to its DLC nibble (`0..=8,9..=15`).
pub fn elm_canfd_dlc_code(len: usize) -> Option<u8> {
    ELM_CANFD_DLC_LENGTHS
        .iter()
        .position(|&candidate| candidate == len)
        .map(|index| index as u8)
}

/// Map a CAN-FD DLC nibble back to its payload byte length.
pub fn elm_canfd_dlc_len(code: u8) -> Option<usize> {
    ELM_CANFD_DLC_LENGTHS.get(usize::from(code)).copied()
}

/// Smallest valid CAN-FD payload length (DLC step) that holds `len` bytes.
/// `0..=8` stay as-is, larger lengths round up to `12,16,20,24,32,48,64`.
pub fn canfd_padded_length(len: usize) -> Option<usize> {
    if len > ELM_CANFD_MAX_BYTES {
        return None;
    }
    if len <= 8 {
        return Some(len);
    }
    ELM_CANFD_DLC_LENGTHS
        .iter()
        .copied()
        .find(|&candidate| candidate >= len)
}

/// Extract the STN chip model token (`STN2255`, `STN2120`, ...) from an
/// `STI` or `STDI` response string.
pub fn parse_stn_chip(ident: &str) -> Option<String> {
    ident.split_whitespace().find_map(|token| {
        let cleaned = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let upper = cleaned.to_ascii_uppercase();
        let rest = upper.strip_prefix("STN")?;
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            Some(upper)
        } else {
            None
        }
    })
}

/// Whether an `STI`/`STDI` identity names an STN22xx-family chip
/// (STN2230..STN2256, ...), the family documented as CAN-FD capable.
/// Software-only capability hint (`vehicle_verified: false`); confirm the
/// adapter/firmware actually accepts the FD protocol command.
pub fn stn22xx_supports_can_fd(ident: &str) -> bool {
    parse_stn_chip(ident).is_some_and(|chip| chip.starts_with("STN22"))
}

/// Broader adapter-level CAN-FD capability hint from `STI` + `STDI`.
///
/// Only STN22xx-family chips and adapters whose name explicitly says `FD` /
/// `CAN-FD` are treated as CAN-FD capable. In particular `vLinker FS` (and
/// `vLinker MC`, `STN2120` class) are classic CAN 2.0B adapters (HS-CAN + MS-CAN
/// + FEPS + K-Line) and must NOT be reported as CAN-FD capable.
pub fn stn_adapter_supports_can_fd(sti: &str, stdi: &str) -> bool {
    if stn22xx_supports_can_fd(sti) || stn22xx_supports_can_fd(stdi) {
        return true;
    }
    let device = stdi.to_ascii_uppercase();
    if device.contains("CANFD") || device.contains("CAN-FD") || device.contains("CAN FD") {
        return true;
    }
    device.contains("VLINKER")
        && (device.contains("VLINKER FD")
            || device.contains("VLINKER-FD")
            || device.contains("VLINKER_FD")
            || device.split_whitespace().any(|tok| tok == "FD"))
}

/// STN CAN-FD protocol presets used by the helper.
///
/// The STN FRPM exposes protocol presets through `STP<n>`; firmware families
/// differ, so these documented preset commands are a helper convention
/// (`vehicle_verified: false`) rather than a guarantee for every adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StnCanFdProtocol {
    Can11Bit500kData2M,
    Can29Bit500kData2M,
    Can11Bit500kData5M,
    Can29Bit500kData5M,
}

impl StnCanFdProtocol {
    /// `STP` command string for the preset.
    pub fn command(self) -> &'static str {
        match self {
            StnCanFdProtocol::Can11Bit500kData2M => "STP41",
            StnCanFdProtocol::Can29Bit500kData2M => "STP42",
            StnCanFdProtocol::Can11Bit500kData5M => "STP43",
            StnCanFdProtocol::Can29Bit500kData5M => "STP44",
        }
    }

    pub fn extended(self) -> bool {
        matches!(
            self,
            StnCanFdProtocol::Can29Bit500kData2M | StnCanFdProtocol::Can29Bit500kData5M
        )
    }

    pub fn data_bitrate(self) -> u32 {
        match self {
            StnCanFdProtocol::Can11Bit500kData2M
            | StnCanFdProtocol::Can29Bit500kData2M => 2_000_000,
            StnCanFdProtocol::Can11Bit500kData5M
            | StnCanFdProtocol::Can29Bit500kData5M => 5_000_000,
        }
    }
}

/// Choose an STN CAN-FD protocol preset for `extended` id width and nominal
/// data-phase bitrate (2 or 5 Mbit/s).
pub fn stn22xx_select_can_fd_protocol(
    extended: bool,
    data_bitrate: u32,
) -> Option<StnCanFdProtocol> {
    match (extended, data_bitrate) {
        (false, 2_000_000) => Some(StnCanFdProtocol::Can11Bit500kData2M),
        (true, 2_000_000) => Some(StnCanFdProtocol::Can29Bit500kData2M),
        (false, 5_000_000) => Some(StnCanFdProtocol::Can11Bit500kData5M),
        (true, 5_000_000) => Some(StnCanFdProtocol::Can29Bit500kData5M),
        _ => None,
    }
}

/// `STP` command string for the selected STN CAN-FD protocol preset.
pub fn stn22xx_fd_protocol_command(extended: bool, data_bitrate: u32) -> Option<&'static str> {
    stn22xx_select_can_fd_protocol(extended, data_bitrate).map(StnCanFdProtocol::command)
}

/// Format a CAN-FD payload as uppercase space-separated hex bytes padded to
/// the next valid CAN-FD DLC length. Rejects payloads larger than 64 bytes.
pub fn stn22xx_format_fd_payload(data: &[u8]) -> Result<String> {
    let padded_len = canfd_padded_length(data.len()).ok_or_else(|| {
        Error::Protocol(format!(
            "CAN-FD payload {} bytes exceeds {ELM_CANFD_MAX_BYTES} bytes",
            data.len()
        ))
    })?;
    let mut padded = vec![0u8; padded_len];
    padded[..data.len()].copy_from_slice(data);
    Ok(padded
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" "))
}

/// Parse a space-separated ASCII hex CAN-FD payload (max 64 bytes).
pub fn stn22xx_parse_fd_payload(text: &str) -> Result<Vec<u8>> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.len() > ELM_CANFD_MAX_BYTES {
        return Err(Error::Protocol(format!(
            "CAN-FD payload {} bytes exceeds {ELM_CANFD_MAX_BYTES} bytes",
            tokens.len()
        )));
    }
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.len() != 2 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Protocol(format!(
                "invalid CAN-FD hex byte '{token}'"
            )));
        }
        let byte = u8::from_str_radix(token, 16)
            .map_err(|_| Error::Protocol(format!("invalid CAN-FD hex byte '{token}'")))?;
        out.push(byte);
    }
    Ok(out)
}

/// Decoded STN/ELM CAN-FD response line (`<id> <hex bytes...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StnFdLine {
    pub id: u32,
    pub extended: bool,
    pub data: Vec<u8>,
}

/// Format one ELM/STN CAN-FD response line with headers on: 3-hex id for
/// 11-bit frames, 8-hex id for 29-bit frames, followed by the padded FD
/// payload. Rejects ids out of range and payloads larger than 64 bytes.
pub fn stn22xx_format_fd_line(id: u32, extended: bool, data: &[u8]) -> Result<String> {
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
    let payload = stn22xx_format_fd_payload(data)?;
    let id_text = if extended {
        format!("{id:08X}")
    } else {
        format!("{id:03X}")
    };
    if payload.is_empty() {
        Ok(id_text)
    } else {
        Ok(format!("{id_text} {payload}"))
    }
}

/// Parse one ELM/STN CAN-FD response line (`<id> <hex bytes...>`). Rejects
/// malformed ids/bytes and payloads larger than 64 bytes.
pub fn stn22xx_parse_fd_line(line: &str) -> Result<StnFdLine> {
    let mut tokens = line.split_whitespace();
    let Some(id_token) = tokens.next() else {
        return Err(Error::Protocol("empty STN CAN-FD line".into()));
    };
    if !(3..=8).contains(&id_token.len())
        || !id_token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::Protocol(format!(
            "invalid STN CAN-FD id '{id_token}'"
        )));
    }
    let id = u32::from_str_radix(id_token, 16)
        .map_err(|_| Error::Protocol(format!("invalid STN CAN-FD id '{id_token}'")))?;
    if id > 0x1FFF_FFFF {
        return Err(Error::Protocol(format!(
            "29-bit CAN id 0x{id:X} out of range"
        )));
    }
    let extended = id_token.len() > 3 || id > 0x7FF;
    let rest: Vec<&str> = tokens.collect();
    if rest.len() > ELM_CANFD_MAX_BYTES {
        return Err(Error::Protocol(format!(
            "CAN-FD payload {} bytes exceeds {ELM_CANFD_MAX_BYTES} bytes",
            rest.len()
        )));
    }
    let data = if rest.is_empty() {
        Vec::new()
    } else {
        stn22xx_parse_fd_payload(&rest.join(" "))?
    };
    Ok(StnFdLine { id, extended, data })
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

    #[test]
    fn stn22xx_capability_detection_from_sti_and_stdi() {
        assert_eq!(parse_stn_chip("STN2255 v5.10.3").as_deref(), Some("STN2255"));
        assert_eq!(parse_stn_chip("STN2120 v5.1.0").as_deref(), Some("STN2120"));
        assert_eq!(parse_stn_chip("ELM327 v1.5"), None);
        assert_eq!(parse_stn_chip(""), None);
        assert!(stn22xx_supports_can_fd("STN2255 v5.10.3"));
        assert!(stn22xx_supports_can_fd("STN2232 v5.12.4"));
        assert!(!stn22xx_supports_can_fd("STN2120 v5.1.0"));
        assert!(!stn22xx_supports_can_fd("ELM327 v1.5"));
        assert!(stn_adapter_supports_can_fd("STN2256 v5.11.4", "OBDLink MX+"));
        assert!(stn_adapter_supports_can_fd("", "vLinker FD"));
        assert!(stn_adapter_supports_can_fd("", "Vgate vLinker FD USB"));
        assert!(stn_adapter_supports_can_fd("", "CAN-FD adapter"));
        // vLinker FS (STN2120 class) is classic CAN 2.0B, NOT CAN-FD.
        assert!(!stn_adapter_supports_can_fd(
            "STN2120 v5.1.0",
            "Vgate vLinker FS USB"
        ));
        assert!(!stn_adapter_supports_can_fd("", "vLinker MC"));
        assert!(!stn_adapter_supports_can_fd("STN2120 v5.1.0", "OBDLink EX"));
        assert!(!stn_adapter_supports_can_fd("", "ELM327 clone"));
    }

    #[test]
    fn stn22xx_protocol_presets_for_can_fd() {
        let p11 = stn22xx_select_can_fd_protocol(false, 2_000_000).unwrap();
        assert_eq!(p11.command(), "STP41");
        assert!(!p11.extended());
        assert_eq!(p11.data_bitrate(), 2_000_000);
        assert_eq!(
            stn22xx_select_can_fd_protocol(true, 5_000_000)
                .unwrap()
                .command(),
            "STP44"
        );
        assert_eq!(
            stn22xx_fd_protocol_command(true, 2_000_000),
            Some("STP42")
        );
        assert_eq!(
            stn22xx_fd_protocol_command(false, 5_000_000),
            Some("STP43")
        );
        assert_eq!(stn22xx_fd_protocol_command(false, 1_000_000), None);
        assert_eq!(stn22xx_select_can_fd_protocol(true, 4_000_000), None);
    }

    #[test]
    fn stn22xx_can_fd_payload_formatting_pads_and_rejects_gt_64() {
        assert_eq!(elm_canfd_dlc_code(0), Some(0));
        assert_eq!(elm_canfd_dlc_code(64), Some(15));
        assert_eq!(elm_canfd_dlc_code(9), None);
        assert_eq!(elm_canfd_dlc_len(9), Some(12));
        assert_eq!(elm_canfd_dlc_len(15), Some(64));
        assert_eq!(elm_canfd_dlc_len(16), None);
        assert_eq!(canfd_padded_length(0), Some(0));
        assert_eq!(canfd_padded_length(8), Some(8));
        assert_eq!(canfd_padded_length(9), Some(12));
        assert_eq!(canfd_padded_length(13), Some(16));
        assert_eq!(canfd_padded_length(25), Some(32));
        assert_eq!(canfd_padded_length(33), Some(48));
        assert_eq!(canfd_padded_length(49), Some(64));
        assert_eq!(canfd_padded_length(65), None);
        // Exact/no padding for <= 8 bytes, zero padding to next FD length after.
        assert_eq!(stn22xx_format_fd_payload(&[0xAA, 0x55]).unwrap(), "AA 55");
        assert_eq!(
            stn22xx_format_fd_payload(&[0x01; 8]).unwrap(),
            "01 01 01 01 01 01 01 01"
        );
        let padded = stn22xx_format_fd_payload(&[0xFF; 9]).unwrap();
        assert_eq!(padded.split_whitespace().count(), 12);
        assert!(padded.ends_with("00 00 00"));
        let padded64 = stn22xx_format_fd_payload(&[0xEE; 64]).unwrap();
        assert_eq!(padded64.split_whitespace().count(), 64);
        let err = stn22xx_format_fd_payload(&[0u8; 65]).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(stn22xx_parse_fd_payload(&"AA ".repeat(65)).is_err());
        // Decode rejects malformed tokens and odd lengths.
        assert!(stn22xx_parse_fd_payload("A").is_err());
        assert!(stn22xx_parse_fd_payload("GG").is_err());
        assert!(stn22xx_parse_fd_payload("AABB").is_err());
        assert_eq!(
            stn22xx_parse_fd_payload("aa 55 00").unwrap(),
            vec![0xAA, 0x55, 0x00]
        );
    }

    #[test]
    fn stn22xx_can_fd_line_format_parse_and_bounds() {
        let line = stn22xx_format_fd_line(0x7E8, false, &[0x62, 0xF1, 0x90]).unwrap();
        assert_eq!(line, "7E8 62 F1 90");
        let parsed = stn22xx_parse_fd_line(&line).unwrap();
        assert_eq!(
            parsed,
            StnFdLine {
                id: 0x7E8,
                extended: false,
                data: vec![0x62, 0xF1, 0x90],
            }
        );
        let ext = stn22xx_format_fd_line(0x18DAF110, true, &[0x7E; 9]).unwrap();
        assert!(ext.starts_with("18DAF110 "));
        assert_eq!(ext.split_whitespace().count(), 1 + 12);
        let parsed_ext = stn22xx_parse_fd_line(&ext).unwrap();
        assert!(parsed_ext.extended);
        assert_eq!(parsed_ext.id, 0x18DAF110);
        assert_eq!(parsed_ext.data.len(), 12);

        // 0 data bytes -> id-only line; 64 bytes accepted; >64 rejected.
        assert_eq!(stn22xx_format_fd_line(0x123, false, &[]).unwrap(), "123");
        let max_line = stn22xx_format_fd_line(0x1FFF_FFFF, true, &[0x5A; 64]).unwrap();
        assert_eq!(stn22xx_parse_fd_line(&max_line).unwrap().data.len(), 64);
        assert!(stn22xx_format_fd_line(0x7E8, false, &[0u8; 65]).is_err());
        assert!(stn22xx_format_fd_line(0x800, false, &[]).is_err());
        assert!(stn22xx_format_fd_line(0x2000_0000, true, &[]).is_err());
        let too_many = format!("7E8 {}", "00 ".repeat(65));
        assert!(stn22xx_parse_fd_line(&too_many).is_err());
        assert!(stn22xx_parse_fd_line("").is_err());
        assert!(stn22xx_parse_fd_line("ZZZZ 00").is_err());
        assert!(stn22xx_parse_fd_line("7E8 0").is_err());
        // Fuzz-ish: arbitrary lines never panic.
        let mut state: u32 = 0xC0FF_EE01;
        for _ in 0..1000 {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            let len = (state % 96) as usize;
            let mut line = String::new();
            for i in 0..len {
                line.push((((state >> ((i % 4) * 8)) & 0x7F) as u8 + 0x20) as char);
            }
            let _ = stn22xx_parse_fd_line(&line);
            let _ = stn22xx_parse_fd_payload(&line);
        }
    }
}
