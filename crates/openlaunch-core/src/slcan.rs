//! Lawicel/SLCAN ASCII CAN transport over a serial port.
//!
//! Works with SLCAN-compatible adapters such as CANable 2.0 (slcan firmware),
//! USBtin and CANTact. Frames use the Lawicel ASCII protocol:
//!
//! * 11-bit: `t<3 hex id><1 hex dlc><data hex>\r`
//! * 29-bit: `T<8 hex id><1 hex dlc><data hex>\r`
//!
//! Channel bring-up uses the standard Lawicel sequence `C\r`, `S<n>\r`, `O\r`
//! (default `S6` = 500 kbit/s) and closing the transport sends `C\r`
//! best-effort. Host serial speed defaults to 115200 baud at the CLI; this
//! module accepts any validated serial baud rate via [`SlcanTransport::open`].
//!
//! All behavior in this module is software-only; the in-memory tests use a
//! fake line device, not a real adapter or vehicle (`vehicle_verified: false`).

use crate::serial::SerialPort;
use crate::transport::{Error, Frame, Result, Transport};
use std::io::{ErrorKind, Read, Write};
use std::time::Duration;

/// Default host serial baud rate used by CANable 2.0 / USBtin / CANTact.
pub const DEFAULT_SERIAL_BAUD: u32 = 115_200;
/// Default CAN bitrate configured by [`SlcanTransport::open`] (500 kbit/s).
pub const DEFAULT_CAN_BITRATE: u32 = 500_000;
/// Maximum accepted SLCAN line length before a line is discarded as overlong.
/// A 29-bit frame with 8 data bytes is 26 characters, so 64 is generous.
pub const MAX_LINE_LEN: usize = 64;
/// Lawicel command sequence that closes/resets the channel.
pub const EXIT_SEQUENCE: &[u8] = b"C\r";
/// Software-only marker; no real adapter/vehicle verification is claimed.
pub const VEHICLE_VERIFIED: bool = false;

/// Maximum 11-bit standard CAN identifier.
pub const MAX_STANDARD_ID: u32 = 0x7FF;
/// Maximum 29-bit extended CAN identifier.
pub const MAX_EXTENDED_ID: u32 = 0x1FFF_FFFF;

/// Map a CAN bitrate in bit/s to the Lawicel `S<n>` command code.
pub fn slcan_bitrate_code(can_bitrate: u32) -> Option<u8> {
    match can_bitrate {
        10_000 => Some(0),
        20_000 => Some(1),
        50_000 => Some(2),
        100_000 => Some(3),
        125_000 => Some(4),
        250_000 => Some(5),
        500_000 => Some(6),
        800_000 => Some(7),
        1_000_000 => Some(8),
        _ => None,
    }
}

/// Build the Lawicel initialization sequence `C\r`, `S<n>\r`, `O\r`.
pub fn init_sequence(bitrate_code: u8) -> Result<Vec<u8>> {
    if bitrate_code > 8 {
        return Err(Error::Protocol(format!(
            "invalid SLCAN bitrate code {bitrate_code}: expected 0..=8"
        )));
    }
    let mut seq = Vec::with_capacity(7);
    seq.extend_from_slice(b"C\r");
    seq.push(b'S');
    seq.push(b'0' + bitrate_code);
    seq.extend_from_slice(b"\rO\r");
    Ok(seq)
}

/// Build the Lawicel listen-only initialization sequence `C\r`, `S<n>\r`,
/// `L\r`. The `L` command opens the adapter channel in hardware listen-only
/// mode (no CAN frames are ever transmitted; zero TX).
pub fn listen_only_init_sequence(bitrate_code: u8) -> Result<Vec<u8>> {
    if bitrate_code > 8 {
        return Err(Error::Protocol(format!(
            "invalid SLCAN bitrate code {bitrate_code}: expected 0..=8"
        )));
    }
    let mut seq = Vec::with_capacity(7);
    seq.extend_from_slice(b"C\r");
    seq.push(b'S');
    seq.push(b'0' + bitrate_code);
    seq.extend_from_slice(b"\rL\r");
    Ok(seq)
}

/// Result of decoding one SLCAN line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodedLine {
    /// A valid CAN frame (`t` or `T` line).
    Frame(Frame),
    /// Blank, command echo or status line (`z`, `Z`, `C`, `S6`, `O`, ...) that
    /// carries no frame and is safely skipped.
    Ignored,
    /// A `t`/`T` line that violates the wire format (bad hex, wrong length,
    /// DLC > 8, identifier out of range). Carries a human-readable reason.
    Malformed(String),
}

fn hex_digit(byte: u8) -> Option<u32> {
    match byte {
        b'0'..=b'9' => Some(u32::from(byte - b'0')),
        b'a'..=b'f' => Some(u32::from(byte - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(byte - b'A') + 10),
        _ => None,
    }
}

const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

fn push_hex(out: &mut String, byte: u8) {
    out.push(HEX_DIGITS[usize::from(byte >> 4)] as char);
    out.push(HEX_DIGITS[usize::from(byte & 0x0F)] as char);
}

/// Pure ASCII codec for Lawicel/SLCAN frames (no I/O).
#[derive(Clone, Copy, Debug, Default)]
pub struct SlcanCodec;

impl SlcanCodec {
    /// Encode `frame` as a SLCAN line including the trailing `\r`.
    pub fn encode(frame: &Frame) -> Result<Vec<u8>> {
        Ok(Self::encode_line(frame)?.into_bytes())
    }

    /// Encode `frame` as a SLCAN line string including the trailing `\r`.
    ///
    /// Preserves the standard/extended distinction: an extended frame with a
    /// small id still uses the 29-bit `T` form, and a standard frame is
    /// rejected if its id exceeds 11 bits.
    pub fn encode_line(frame: &Frame) -> Result<String> {
        let dlc = frame.data.len();
        if dlc > 8 {
            return Err(Error::Protocol(format!(
                "SLCAN frame payload {dlc} bytes exceeds 8 bytes"
            )));
        }
        let (prefix, id_digits) = if frame.extended {
            if frame.id > MAX_EXTENDED_ID {
                return Err(Error::Protocol(format!(
                    "29-bit CAN id 0x{:X} out of range for SLCAN",
                    frame.id
                )));
            }
            ('T', 8)
        } else {
            if frame.id > MAX_STANDARD_ID {
                return Err(Error::Protocol(format!(
                    "11-bit CAN id 0x{:X} out of range for SLCAN",
                    frame.id
                )));
            }
            ('t', 3)
        };
        let mut line = String::with_capacity(1 + id_digits + 1 + dlc * 2 + 1);
        line.push(prefix);
        for pos in (0..id_digits).rev() {
            let nibble = ((frame.id >> (pos * 4)) & 0x0F) as usize;
            line.push(HEX_DIGITS[nibble] as char);
        }
        line.push((b'0' + dlc as u8) as char);
        for &byte in &frame.data {
            push_hex(&mut line, byte);
        }
        line.push('\r');
        Ok(line)
    }

    /// Decode one SLCAN line (trailing `\r`/`\n`/whitespace tolerated).
    ///
    /// Never panics on arbitrary input, including non-ASCII text.
    pub fn decode_line(line: &str) -> DecodedLine {
        let line = line.trim();
        if line.is_empty() {
            return DecodedLine::Ignored;
        }
        let bytes = line.as_bytes();
        let (extended, id_start, id_len) = match bytes[0] {
            b't' => (false, 1, 3),
            b'T' => (true, 1, 8),
            _ => return DecodedLine::Ignored,
        };
        if !line.is_ascii() {
            return DecodedLine::Malformed("non-ASCII SLCAN line".into());
        }
        let dlc_index = id_start + id_len;
        let Some(&dlc_byte) = bytes.get(dlc_index) else {
            return DecodedLine::Malformed(format!("truncated SLCAN line: {line:?}"));
        };
        let Some(dlc_digit) = hex_digit(dlc_byte) else {
            return DecodedLine::Malformed(format!(
                "invalid SLCAN DLC character in line: {line:?}"
            ));
        };
        if dlc_digit > 8 {
            return DecodedLine::Malformed(format!("SLCAN DLC {dlc_digit} exceeds 8"));
        }
        let dlc = dlc_digit as usize;
        let data_start = dlc_index + 1;
        let expected_len = data_start + dlc * 2;
        if bytes.len() != expected_len {
            return DecodedLine::Malformed(format!(
                "SLCAN line length {} does not match DLC {dlc} (expected {expected_len})",
                bytes.len()
            ));
        }
        let mut id: u32 = 0;
        for &digit in &bytes[id_start..dlc_index] {
            let Some(value) = hex_digit(digit) else {
                return DecodedLine::Malformed(format!(
                    "invalid SLCAN id hex digit in line: {line:?}"
                ));
            };
            id = (id << 4) | value;
        }
        if extended {
            if id > MAX_EXTENDED_ID {
                return DecodedLine::Malformed(format!(
                    "29-bit CAN id 0x{id:X} out of range for SLCAN"
                ));
            }
        } else if id > MAX_STANDARD_ID {
            return DecodedLine::Malformed(format!(
                "11-bit CAN id 0x{id:X} out of range for SLCAN"
            ));
        }
        let mut data = Vec::with_capacity(dlc);
        for index in 0..dlc {
            let hi = hex_digit(bytes[data_start + index * 2]);
            let lo = hex_digit(bytes[data_start + index * 2 + 1]);
            match (hi, lo) {
                (Some(hi), Some(lo)) => data.push(((hi << 4) | lo) as u8),
                _ => {
                    return DecodedLine::Malformed(format!(
                        "invalid SLCAN data hex in line: {line:?}"
                    ))
                }
            }
        }
        DecodedLine::Frame(Frame { id, extended, data })
    }
}

// ---------------------------------------------------------------------------
// CAN-FD extension (CANable 2.0 / slcan_fd style ASCII framing)
// ---------------------------------------------------------------------------

/// Maximum CAN-FD payload length in bytes.
pub const CANFD_MAX_BYTES: usize = 64;
/// CAN-FD DLC nibble (`0`..=`F`) -> payload length:
/// `0..=8, 12, 16, 20, 24, 32, 48, 64`.
pub const SLCAN_FD_DLC_LENGTHS: [usize; 16] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64,
];
/// Longest valid CAN-FD SLCAN line including `\r` (29-bit id, 64 bytes).
pub const SLCAN_FD_MAX_LINE_LEN: usize = 1 + 8 + 1 + CANFD_MAX_BYTES * 2 + 1;

/// Map a CAN-FD payload byte length to its Lawicel FD DLC nibble.
/// Only the standard ISO 11898-1 CAN-FD lengths are representable.
pub fn slcan_fd_dlc_code(len: usize) -> Option<u8> {
    SLCAN_FD_DLC_LENGTHS
        .iter()
        .position(|&candidate| candidate == len)
        .map(|index| index as u8)
}

/// Map a Lawicel FD DLC nibble (`0`..=`F`) to its payload byte length.
pub fn slcan_fd_dlc_len(code: u8) -> Option<usize> {
    SLCAN_FD_DLC_LENGTHS.get(usize::from(code)).copied()
}

/// Map a CAN-FD data-phase bitrate in bit/s to the documented slcan-FD `Y<n>`
/// data bitrate code (`0`=1M, `1`=2M, `2`=4M, `3`=5M, `4`=8M).
///
/// CANable 2.0 / CANable-FD slcan firmware uses `Y<n>` after the nominal `S<n>`
/// arbitration bitrate and before `O` to open the channel; firmware variants
/// differ, so this mapping is documented and software-only
/// (`vehicle_verified: false`).
pub fn slcan_fd_data_bitrate_code(data_bitrate: u32) -> Option<u8> {
    match data_bitrate {
        1_000_000 => Some(0),
        2_000_000 => Some(1),
        4_000_000 => Some(2),
        5_000_000 => Some(3),
        8_000_000 => Some(4),
        _ => None,
    }
}

/// Build the slcan-FD initialization sequence:
/// `C\rS<arb_code>\r[Y<data_code>\r]O\r`.
pub fn slcan_fd_init_sequence(
    bitrate_code: u8,
    data_bitrate_code: Option<u8>,
) -> Result<Vec<u8>> {
    if bitrate_code > 8 {
        return Err(Error::Protocol(format!(
            "invalid SLCAN FD arbitration bitrate code {bitrate_code}: expected 0..=8"
        )));
    }
    if let Some(code) = data_bitrate_code {
        if code > 4 {
            return Err(Error::Protocol(format!(
                "invalid SLCAN FD data bitrate code {code}: expected 0..=4"
            )));
        }
    }
    let mut seq = Vec::with_capacity(12);
    seq.extend_from_slice(b"C\rS");
    seq.push(b'0' + bitrate_code);
    seq.extend_from_slice(b"\r");
    if let Some(code) = data_bitrate_code {
        seq.extend_from_slice(b"Y");
        seq.push(b'0' + code);
        seq.extend_from_slice(b"\r");
    }
    seq.extend_from_slice(b"O\r");
    Ok(seq)
}

/// Pure ASCII CAN-FD codec for Lawicel/slcan_fd framing.
///
/// Frame conventions (documented):
/// * `d`/`D`: 11-bit / 29-bit CAN-FD data frame; `b`/`B` are accepted on
///   decode as the bit-rate-switched (BRS) variants of `d`/`D`.
/// * `<id>`: 3 hex digits (11-bit) or 8 hex digits (29-bit).
/// * `<dlc>`: one hex nibble mapped by [`SLCAN_FD_DLC_LENGTHS`]
///   (`0..8, 12, 16, 20, 24, 32, 48, 64` bytes).
/// * `<data>`: exactly `<dlc>` payload bytes as hex.
///
/// Classical `t`/`T` frames stay in [`SlcanCodec`]; this codec ignores them
/// (returns [`DecodedLine::Ignored`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct SlcanFdCodec;

impl SlcanFdCodec {
    /// Encode `frame` as a CAN-FD SLCAN line including the trailing `\r`.
    pub fn encode(frame: &Frame) -> Result<Vec<u8>> {
        Ok(Self::encode_line(frame)?.into_bytes())
    }

    /// Encode `frame` as a CAN-FD SLCAN line string including the trailing `\r`.
    pub fn encode_line(frame: &Frame) -> Result<String> {
        let dlc = slcan_fd_dlc_code(frame.data.len()).ok_or_else(|| {
            Error::Protocol(format!(
                "SLCAN-FD payload {} bytes is not a valid CAN-FD length (supported: 0-8,12,16,20,24,32,48,64)",
                frame.data.len()
            ))
        })?;
        let (prefix, id_digits) = if frame.extended {
            if frame.id > MAX_EXTENDED_ID {
                return Err(Error::Protocol(format!(
                    "29-bit CAN id 0x{:X} out of range for SLCAN-FD",
                    frame.id
                )));
            }
            ('D', 8)
        } else {
            if frame.id > MAX_STANDARD_ID {
                return Err(Error::Protocol(format!(
                    "11-bit CAN id 0x{:X} out of range for SLCAN-FD",
                    frame.id
                )));
            }
            ('d', 3)
        };
        let mut line = String::with_capacity(1 + id_digits + 1 + frame.data.len() * 2 + 1);
        line.push(prefix);
        for pos in (0..id_digits).rev() {
            let nibble = ((frame.id >> (pos * 4)) & 0x0F) as usize;
            line.push(HEX_DIGITS[nibble] as char);
        }
        line.push(HEX_DIGITS[usize::from(dlc)] as char);
        for &byte in &frame.data {
            push_hex(&mut line, byte);
        }
        line.push('\r');
        Ok(line)
    }

    /// Decode one CAN-FD SLCAN line. Classical `t`/`T`/command/echo lines
    /// return [`DecodedLine::Ignored`]; malformed FD lines return
    /// [`DecodedLine::Malformed`]. Never panics on arbitrary input.
    pub fn decode_line(line: &str) -> DecodedLine {
        let line = line.trim();
        if line.is_empty() {
            return DecodedLine::Ignored;
        }
        let bytes = line.as_bytes();
        let (extended, id_start, id_len) = match bytes[0] {
            b'd' | b'b' => (false, 1, 3),
            b'D' | b'B' => (true, 1, 8),
            _ => return DecodedLine::Ignored,
        };
        if !line.is_ascii() {
            return DecodedLine::Malformed("non-ASCII SLCAN-FD line".into());
        }
        let dlc_index = id_start + id_len;
        let Some(&dlc_byte) = bytes.get(dlc_index) else {
            return DecodedLine::Malformed(format!("truncated SLCAN-FD line: {line:?}"));
        };
        let Some(dlc_code) = hex_digit(dlc_byte) else {
            return DecodedLine::Malformed(format!(
                "invalid SLCAN-FD DLC character in line: {line:?}"
            ));
        };
        let Some(dlc) = slcan_fd_dlc_len(dlc_code as u8) else {
            return DecodedLine::Malformed(format!("invalid SLCAN-FD DLC code {dlc_code}"));
        };
        let data_start = dlc_index + 1;
        let expected_len = data_start + dlc * 2;
        if bytes.len() != expected_len {
            return DecodedLine::Malformed(format!(
                "SLCAN-FD line length {} does not match payload length {dlc} (expected {expected_len})",
                bytes.len()
            ));
        }
        let mut id: u32 = 0;
        for &digit in &bytes[id_start..dlc_index] {
            let Some(value) = hex_digit(digit) else {
                return DecodedLine::Malformed(format!(
                    "invalid SLCAN-FD id hex digit in line: {line:?}"
                ));
            };
            id = (id << 4) | value;
        }
        if extended {
            if id > MAX_EXTENDED_ID {
                return DecodedLine::Malformed(format!(
                    "29-bit CAN id 0x{id:X} out of range for SLCAN-FD"
                ));
            }
        } else if id > MAX_STANDARD_ID {
            return DecodedLine::Malformed(format!(
                "11-bit CAN id 0x{id:X} out of range for SLCAN-FD"
            ));
        }
        let mut data = Vec::with_capacity(dlc);
        for index in 0..dlc {
            let hi = hex_digit(bytes[data_start + index * 2]);
            let lo = hex_digit(bytes[data_start + index * 2 + 1]);
            match (hi, lo) {
                (Some(hi), Some(lo)) => data.push(((hi << 4) | lo) as u8),
                _ => {
                    return DecodedLine::Malformed(format!(
                        "invalid SLCAN-FD data hex in line: {line:?}"
                    ))
                }
            }
        }
        DecodedLine::Frame(Frame {
            id,
            extended,
            data,
        })
    }
}

/// Free-function shorthand for [`SlcanFdCodec::encode_line`].
pub fn encode_fd_line(frame: &Frame) -> Result<String> {
    SlcanFdCodec::encode_line(frame)
}

/// Free-function shorthand for [`SlcanFdCodec::decode_line`].
pub fn decode_fd_line(line: &str) -> DecodedLine {
    SlcanFdCodec::decode_line(line)
}

/// Lawicel/SLCAN transport over any `Read + Write` line device.
///
/// Defaults to [`SerialPort`] for real adapters; tests substitute an in-memory
/// line device via [`SlcanTransport::from_io`] or
/// [`SlcanTransport::from_io_with_code`].
pub struct SlcanTransport<L: Read + Write = SerialPort> {
    io: L,
    buf: Vec<u8>,
    discarding_long_line: bool,
    closed: bool,
    listen_only: bool,
}

impl SlcanTransport<SerialPort> {
    /// Open `path` at `serial_baud` (commonly [`DEFAULT_SERIAL_BAUD`] 115200)
    /// and initialize the adapter for 500 kbit/s SLCAN (`C\r`, `S6\r`, `O\r`).
    pub fn open(path: &str, serial_baud: u32) -> Result<Self> {
        Self::open_with_bitrate(path, serial_baud, DEFAULT_CAN_BITRATE)
    }

    /// Like [`Self::open`] with an explicit CAN bitrate in bit/s (mapped to a
    /// Lawicel `S<n>` code; see [`slcan_bitrate_code`]).
    pub fn open_with_bitrate(path: &str, serial_baud: u32, can_bitrate: u32) -> Result<Self> {
        Self::open_with_options(
            path,
            serial_baud,
            can_bitrate,
            crate::serial::DEFAULT_OPEN_TIMEOUT,
        )
    }

    /// Like [`Self::open_with_bitrate`] with an explicit serial I/O timeout.
    pub fn open_with_options(
        path: &str,
        serial_baud: u32,
        can_bitrate: u32,
        timeout: Duration,
    ) -> Result<Self> {
        let code = slcan_bitrate_code(can_bitrate).ok_or_else(|| {
            Error::Protocol(format!("unsupported SLCAN CAN bitrate {can_bitrate} bit/s"))
        })?;
        let io = SerialPort::open_with_timeout(path, serial_baud, timeout)?;
        Self::from_io_with_code(io, code)
    }
}

impl SlcanTransport<SerialPort> {
    /// Open `path` in Lawicel hardware listen-only mode (`C\rS<n>\rL\r`).
    /// Used by `sniff-learn`; [`send`](Transport::send) is hard-blocked.
    pub fn open_listen_only(
        path: &str,
        serial_baud: u32,
        can_bitrate: u32,
        timeout: Duration,
    ) -> Result<Self> {
        let code = slcan_bitrate_code(can_bitrate).ok_or_else(|| {
            Error::Protocol(format!("unsupported SLCAN CAN bitrate {can_bitrate} bit/s"))
        })?;
        let io = SerialPort::open_with_timeout(path, serial_baud, timeout)?;
        Self::from_io_listen_only_with_code(io, code)
    }
}

impl<L: Read + Write> SlcanTransport<L> {
    /// Build a transport around an already-open line device, sending the
    /// Lawicel init sequence for `can_bitrate` bit/s.
    pub fn from_io(io: L, can_bitrate: u32) -> Result<Self> {
        let code = slcan_bitrate_code(can_bitrate).ok_or_else(|| {
            Error::Protocol(format!("unsupported SLCAN CAN bitrate {can_bitrate} bit/s"))
        })?;
        Self::from_io_with_code(io, code)
    }

    /// Build a transport around an already-open line device using an explicit
    /// Lawicel bitrate code `0..=8` (`6` = 500 kbit/s).
    pub fn from_io_with_code(mut io: L, bitrate_code: u8) -> Result<Self> {
        let init = init_sequence(bitrate_code)?;
        io.write_all(&init)
            .map_err(|e| Error::Io(format!("SLCAN init write: {e}")))?;
        io.flush()
            .map_err(|e| Error::Io(format!("SLCAN init flush: {e}")))?;
        Ok(Self {
            io,
            buf: Vec::new(),
            discarding_long_line: false,
            closed: false,
            listen_only: false,
        })
    }

    /// Build a transport around an already-open line device in Lawicel
    /// listen-only mode (`C\rS<n>\rL\r`). [`Transport::send`] refuses every
    /// frame so this passive path cannot transmit on the bus.
    pub fn from_io_listen_only_with_code(mut io: L, bitrate_code: u8) -> Result<Self> {
        let init = listen_only_init_sequence(bitrate_code)?;
        io.write_all(&init)
            .map_err(|e| Error::Io(format!("SLCAN listen-only init write: {e}")))?;
        io.flush()
            .map_err(|e| Error::Io(format!("SLCAN listen-only init flush: {e}")))?;
        Ok(Self {
            io,
            buf: Vec::new(),
            discarding_long_line: false,
            closed: false,
            listen_only: true,
        })
    }

    /// Build a listen-only transport around an already-open line device for
    /// `can_bitrate` bit/s.
    pub fn from_io_listen_only(io: L, can_bitrate: u32) -> Result<Self> {
        let code = slcan_bitrate_code(can_bitrate).ok_or_else(|| {
            Error::Protocol(format!("unsupported SLCAN CAN bitrate {can_bitrate} bit/s"))
        })?;
        Self::from_io_listen_only_with_code(io, code)
    }

    /// Whether this transport was opened in hardware listen-only mode.
    pub fn is_listen_only(&self) -> bool {
        self.listen_only
    }

    /// Send `C\r` to close/reset the SLCAN channel. Idempotent; returns the
    /// write error if the close command cannot be transmitted.
    pub fn close(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.write_raw(EXIT_SEQUENCE)?;
        self.closed = true;
        Ok(())
    }

    /// Whether [`Self::close`] completed (or the transport was dropped).
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    fn write_raw(&mut self, bytes: &[u8]) -> Result<()> {
        self.io
            .write_all(bytes)
            .map_err(|e| Error::Io(format!("SLCAN write: {e}")))?;
        self.io
            .flush()
            .map_err(|e| Error::Io(format!("SLCAN flush: {e}")))?;
        Ok(())
    }

    fn ingest(&mut self, bytes: &[u8]) {
        if self.discarding_long_line {
            if let Some(pos) = bytes.iter().position(|&b| b == b'\r' || b == b'\n') {
                self.discarding_long_line = false;
                self.buf.extend_from_slice(&bytes[pos + 1..]);
            }
            return;
        }
        self.buf.extend_from_slice(bytes);
    }

    fn next_frame_in_buffer(&mut self) -> Option<Frame> {
        loop {
            let Some(pos) = self.buf.iter().position(|&b| b == b'\r' || b == b'\n') else {
                if self.buf.len() > MAX_LINE_LEN {
                    self.buf.clear();
                    self.discarding_long_line = true;
                }
                return None;
            };
            let line_bytes: Vec<u8> = self.buf.drain(..=pos).collect();
            if self.discarding_long_line {
                self.discarding_long_line = false;
                continue;
            }
            if pos > MAX_LINE_LEN {
                continue;
            }
            let line = String::from_utf8_lossy(&line_bytes[..pos]);
            match SlcanCodec::decode_line(&line) {
                DecodedLine::Frame(frame) => return Some(frame),
                DecodedLine::Ignored | DecodedLine::Malformed(_) => continue,
            }
        }
    }
}

impl<L: Read + Write> std::fmt::Debug for SlcanTransport<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlcanTransport")
            .field("buffered_bytes", &self.buf.len())
            .field("discarding_long_line", &self.discarding_long_line)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

impl<L: Read + Write> Drop for SlcanTransport<L> {
    fn drop(&mut self) {
        if !self.closed {
            self.closed = true;
            let _ = self.io.write_all(EXIT_SEQUENCE);
            let _ = self.io.flush();
        }
    }
}

impl<L: Read + Write> Transport for SlcanTransport<L> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        if self.listen_only {
            return Err(Error::Blocked(
                "SLCAN listen-only mode (L): refusing to transmit any CAN frame".into(),
            ));
        }
        if self.closed {
            return Err(Error::Io("SLCAN transport is closed".into()));
        }
        let bytes = SlcanCodec::encode(frame)?;
        self.write_raw(&bytes)
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        if self.closed {
            return Err(Error::Io("SLCAN transport is closed".into()));
        }
        let mut chunk = [0u8; 64];
        loop {
            if let Some(frame) = self.next_frame_in_buffer() {
                return Ok(Some(frame));
            }
            match self.io.read(&mut chunk) {
                Ok(0) => return Ok(None),
                Ok(n) => self.ingest(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                    return Ok(None)
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::Io(format!("SLCAN read: {e}"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::io;
    use std::rc::Rc;

    #[derive(Clone, Copy, Debug)]
    enum EmptyRead {
        Timeout,
        Eof,
        Error,
    }

    struct FakeState {
        rx: VecDeque<u8>,
        tx: Vec<u8>,
        chunk_size: usize,
        empty_read: EmptyRead,
        write_error: bool,
    }

    #[derive(Clone)]
    struct FakeHandle(Rc<RefCell<FakeState>>);

    impl FakeHandle {
        fn new(rx: &[u8], chunk_size: usize, empty_read: EmptyRead) -> Self {
            FakeHandle(Rc::new(RefCell::new(FakeState {
                rx: rx.iter().copied().collect(),
                tx: Vec::new(),
                chunk_size,
                empty_read,
                write_error: false,
            })))
        }

        fn io(&self) -> FakeLineIo {
            FakeLineIo {
                state: Rc::clone(&self.0),
            }
        }

        fn push_rx(&self, bytes: &[u8]) {
            self.0.borrow_mut().rx.extend(bytes.iter().copied());
        }

        fn set_write_error(&self, fail: bool) {
            self.0.borrow_mut().write_error = fail;
        }

        fn tx(&self) -> Vec<u8> {
            self.0.borrow().tx.clone()
        }

        fn clear_tx(&self) {
            self.0.borrow_mut().tx.clear();
        }
    }

    struct FakeLineIo {
        state: Rc<RefCell<FakeState>>,
    }

    impl Read for FakeLineIo {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut state = self.state.borrow_mut();
            if state.rx.is_empty() {
                return match state.empty_read {
                    EmptyRead::Timeout => Err(io::Error::new(
                        ErrorKind::TimedOut,
                        "fake serial read timeout",
                    )),
                    EmptyRead::Eof => Ok(0),
                    EmptyRead::Error => Err(io::Error::other("fake serial read error")),
                };
            }
            let n = buf.len().min(state.chunk_size).min(state.rx.len());
            for slot in buf.iter_mut().take(n) {
                *slot = state.rx.pop_front().unwrap_or(0);
            }
            Ok(n)
        }
    }

    impl Write for FakeLineIo {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut state = self.state.borrow_mut();
            if state.write_error {
                return Err(io::Error::other("fake serial write error"));
            }
            state.tx.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn init_sequence_and_open_send_expected_lawicel_bytes() {
        assert_eq!(slcan_bitrate_code(500_000), Some(6));
        assert_eq!(slcan_bitrate_code(125_000), Some(4));
        assert_eq!(slcan_bitrate_code(1_000_000), Some(8));
        assert_eq!(slcan_bitrate_code(123_456), None);
        assert_eq!(init_sequence(6).unwrap(), b"C\rS6\rO\r");
        assert_eq!(init_sequence(4).unwrap(), b"C\rS4\rO\r");
        assert!(init_sequence(9).is_err());

        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        let transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        // Init bytes must be on the wire before the transport is returned.
        assert_eq!(handle.tx(), b"C\rS6\rO\r");
        drop(transport);
        // Dropping closes the channel best-effort.
        assert_eq!(handle.tx(), b"C\rS6\rO\rC\r");
    }

    #[test]
    fn open_with_bitrate_emits_matching_lawicel_sequence() {
        for (bitrate, init) in [
            (125_000u32, &b"C\rS4\rO\r"[..]),
            (250_000, b"C\rS5\rO\r"),
            (500_000, b"C\rS6\rO\r"),
        ] {
            assert_eq!(slcan_bitrate_code(bitrate), Some(init[3] - b'0'));
            let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
            let transport =
                SlcanTransport::from_io(handle.io(), bitrate).expect("construct fake slcan");
            assert_eq!(handle.tx(), init);
            drop(transport);
            let mut expected = init.to_vec();
            expected.extend_from_slice(b"C\r");
            assert_eq!(handle.tx(), expected);
        }
        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        assert!(SlcanTransport::from_io(handle.io(), 125_001).is_err());
        assert!(handle.tx().is_empty());
    }

    #[test]
    fn rejects_invalid_bitrate_code_and_unsupported_bitrate() {
        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        assert!(SlcanTransport::from_io_with_code(handle.io(), 9).is_err());
        assert!(handle.tx().is_empty());

        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        match SlcanTransport::from_io(handle.io(), 333_333) {
            Err(Error::Protocol(msg)) => assert!(msg.contains("333333"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
        assert!(handle.tx().is_empty());
    }

    #[test]
    fn encodes_standard_and_extended_frames_exactly() {
        let std_frame = Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]);
        assert_eq!(SlcanCodec::encode(&std_frame).unwrap(), b"t7E03023E80\r");
        let ext_frame = Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x80]);
        assert_eq!(
            SlcanCodec::encode(&ext_frame).unwrap(),
            b"T18DA10F13023E80\r"
        );
        assert_eq!(
            SlcanCodec::encode(&Frame::standard(0x123, vec![])).unwrap(),
            b"t1230\r"
        );
        // Extended flag is preserved even for an id that fits in 11 bits.
        assert_eq!(
            SlcanCodec::encode(&Frame::extended(0x123, vec![0xAA])).unwrap(),
            b"T000001231AA\r"
        );
        // Boundary ids and maximum payload length.
        assert!(SlcanCodec::encode(&Frame::standard(0x7FF, vec![0x55; 8])).is_ok());
        assert!(SlcanCodec::encode(&Frame::extended(0x1FFF_FFFF, vec![0x55; 8])).is_ok());
    }

    #[test]
    fn decodes_and_roundtrips_standard_and_extended_frames() {
        let frames = [
            Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]),
            Frame::standard(0x000, vec![]),
            Frame::standard(0x7FF, vec![0x00, 0xFF, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60]),
            Frame::extended(0x18DA10F1, vec![0x02, 0x10, 0x03]),
            Frame::extended(0x0000_0123, vec![0xAA]),
            Frame::extended(0x1FFF_FFFF, vec![0x55; 8]),
        ];
        for frame in frames {
            let encoded = SlcanCodec::encode(&frame).unwrap();
            let text = String::from_utf8(encoded).unwrap();
            assert_eq!(
                SlcanCodec::decode_line(&text),
                DecodedLine::Frame(frame.clone()),
                "roundtrip failed for {frame:?}"
            );
        }
        // Lowercase hex and surrounding whitespace are accepted on RX.
        assert_eq!(
            SlcanCodec::decode_line("  t7e03023e80\r\n"),
            DecodedLine::Frame(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
        assert_eq!(
            SlcanCodec::decode_line("T18da10f11ff"),
            DecodedLine::Frame(Frame::extended(0x18DA10F1, vec![0xFF]))
        );
    }

    #[test]
    fn ignores_status_echo_blank_and_malformed_lines() {
        for ignored in [
            "",
            "   ",
            "\r",
            "z",
            "Z",
            "C",
            "S6",
            "O",
            "OK",
            "echo",
            "r7E003023E80",
        ] {
            assert_eq!(
                SlcanCodec::decode_line(ignored),
                DecodedLine::Ignored,
                "line {ignored:?} should be ignored"
            );
        }
        for malformed in [
            "t",
            "t7E0",
            "t7E001",
            "t7E03023E",             // truncated data
            "t7E03023E80extra",      // trailing junk / length mismatch
            "t7G03023E80",           // bad id hex
            "t7E010G",               // bad data hex
            "t7E090011223344556677", // DLC 9
            "t8000",                 // 11-bit id out of range
            "T200000001AA",          // 29-bit id out of range
            "t7E03023E80é",          // non-ASCII
        ] {
            match SlcanCodec::decode_line(malformed) {
                DecodedLine::Malformed(_) => {}
                other => panic!("expected malformed for {malformed:?}, got {other:?}"),
            }
        }
    }

    #[test]
    fn rejects_out_of_range_ids_and_oversize_payloads_on_tx() {
        match SlcanCodec::encode(&Frame::standard(0x800, vec![])) {
            Err(Error::Protocol(msg)) => assert!(msg.contains("11-bit"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
        match SlcanCodec::encode(&Frame::extended(0x2000_0000, vec![])) {
            Err(Error::Protocol(msg)) => assert!(msg.contains("29-bit"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
        match SlcanCodec::encode(&Frame::standard(0x7E0, vec![0; 9])) {
            Err(Error::Protocol(msg)) => assert!(msg.contains("exceeds 8"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
    }

    #[test]
    fn recv_skips_noise_and_malformed_lines_until_valid_frame() {
        let stream = concat!(
            "\r\n",
            "z\r",
            "Z\r",
            "C\r",  // command echo
            "S6\r", // command echo
            "O\r",  // command echo
            "OK\r",
            "t7E0\r",                  // truncated
            "t7E090011223344556677\r", // DLC > 8
            "t7G03023E80\r",           // bad hex
            "t7E0302\r",               // wrong data length
            "t8000\r",                 // 11-bit id out of range
            "r7E00200\r",              // remote frame ignored
            "t7E03023E80\r"
        );
        let handle = FakeHandle::new(stream.as_bytes(), 1, EmptyRead::Timeout);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        let frame = transport.recv().expect("recv should succeed");
        assert_eq!(frame, Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80])));
        // No more data: serial timeout is reported as Ok(None), not an error.
        assert_eq!(transport.recv().expect("timeout is not an error"), None);
    }

    #[test]
    fn transport_send_and_recv_roundtrip_and_timeout() {
        let handle = FakeHandle::new(b"", 2, EmptyRead::Timeout);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        handle.clear_tx();

        let tx_frame = Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x80]);
        transport.send(&tx_frame).expect("send");
        assert_eq!(handle.tx(), b"T18DA10F13023E80\r");

        // Feed the encoded TX line back as fragmented RX and decode it.
        let rx_line = SlcanCodec::encode(&tx_frame).unwrap();
        handle.push_rx(&rx_line);
        assert_eq!(transport.recv().unwrap(), Some(tx_frame));
        // Empty fake serial returns TimedOut, mapped to Ok(None).
        assert_eq!(transport.recv().unwrap(), None);
    }

    #[test]
    fn recv_surfaces_io_errors_and_send_surfaces_write_errors() {
        let handle = FakeHandle::new(b"", 4, EmptyRead::Error);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        match transport.recv() {
            Err(Error::Io(msg)) => assert!(msg.contains("SLCAN read"), "{msg}"),
            other => panic!("expected Io error, got {other:?}"),
        }
        handle.set_write_error(true);
        match transport.send(&Frame::standard(0x7E0, vec![0x02, 0x3E, 0x00])) {
            Err(Error::Io(msg)) => assert!(msg.contains("SLCAN write"), "{msg}"),
            other => panic!("expected Io error, got {other:?}"),
        }
        // Protocol validation happens before touching the device.
        handle.set_write_error(false);
        handle.clear_tx();
        match transport.send(&Frame::standard(0x800, vec![0x00])) {
            Err(Error::Protocol(msg)) => assert!(msg.contains("11-bit"), "{msg}"),
            other => panic!("expected protocol error, got {other:?}"),
        }
        assert!(handle.tx().is_empty());
    }

    #[test]
    fn eof_and_long_noise_lines_are_handled_safely() {
        let handle = FakeHandle::new(b"", 4, EmptyRead::Eof);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        assert_eq!(transport.recv().unwrap(), None);

        // Overlong garbage without terminator is discarded; a following valid
        // line after the newline is still decoded.
        let mut stream = vec![b'x'; MAX_LINE_LEN + 32];
        stream.extend_from_slice(b"\r\nt7E03023E80\r");
        let handle = FakeHandle::new(&stream, 7, EmptyRead::Timeout);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        assert_eq!(
            transport.recv().unwrap(),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn close_and_drop_send_exit_command_best_effort() {
        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        let mut transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        handle.clear_tx();
        transport.close().expect("close");
        assert_eq!(handle.tx(), b"C\r");
        assert!(transport.is_closed());
        // Idempotent close does not send a second C\r.
        transport.close().expect("second close");
        assert_eq!(handle.tx(), b"C\r");
        // Send/recv fail explicitly after close.
        assert!(matches!(
            transport.send(&Frame::standard(0x7E0, vec![])),
            Err(Error::Io(_))
        ));
        assert!(matches!(transport.recv(), Err(Error::Io(_))));
        drop(transport);
        assert_eq!(handle.tx(), b"C\r");

        // Drop without explicit close still sends C\r best-effort, even if the
        // device write fails during drop (must not panic).
        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        let transport =
            SlcanTransport::from_io_with_code(handle.io(), 6).expect("construct fake slcan");
        handle.clear_tx();
        handle.set_write_error(true);
        drop(transport);
        assert!(handle.tx().is_empty());
    }

    #[test]
    fn slcan_fd_dlc_mapping_and_bitrate_helpers() {
        for (code, len) in [
            (0u8, 0usize),
            (1, 1),
            (8, 8),
            (9, 12),
            (10, 16),
            (11, 20),
            (12, 24),
            (13, 32),
            (14, 48),
            (15, 64),
        ] {
            assert_eq!(slcan_fd_dlc_len(code), Some(len));
            assert_eq!(slcan_fd_dlc_code(len), Some(code));
        }
        for bad_len in [9usize, 10, 11, 13, 15, 17, 25, 33, 49, 65, 100] {
            assert_eq!(slcan_fd_dlc_code(bad_len), None, "len {bad_len}");
        }
        assert_eq!(slcan_fd_dlc_len(16), None);
        assert_eq!(slcan_fd_data_bitrate_code(1_000_000), Some(0));
        assert_eq!(slcan_fd_data_bitrate_code(2_000_000), Some(1));
        assert_eq!(slcan_fd_data_bitrate_code(4_000_000), Some(2));
        assert_eq!(slcan_fd_data_bitrate_code(5_000_000), Some(3));
        assert_eq!(slcan_fd_data_bitrate_code(8_000_000), Some(4));
        assert_eq!(slcan_fd_data_bitrate_code(3_000_000), None);
        assert_eq!(
            slcan_fd_init_sequence(6, Some(1)).unwrap(),
            b"C\rS6\rY1\rO\r"
        );
        assert_eq!(slcan_fd_init_sequence(6, None).unwrap(), b"C\rS6\rO\r");
        assert!(slcan_fd_init_sequence(9, Some(0)).is_err());
        assert!(slcan_fd_init_sequence(6, Some(5)).is_err());
    }

    #[test]
    fn slcan_fd_roundtrips_all_dlc_lengths_and_ids() {
        for len in [0usize, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64] {
            let data: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(7).wrapping_add(3)).collect();
            for frame in [
                Frame::standard(0x123, data.clone()),
                Frame::extended(0x18DA00F1, data.clone()),
            ] {
                let line = encode_fd_line(&frame).unwrap();
                assert!(line.ends_with('\r'));
                assert!(line.len() <= SLCAN_FD_MAX_LINE_LEN);
                assert_eq!(
                    line.as_bytes()[0],
                    if frame.extended { b'D' } else { b'd' }
                );
                match decode_fd_line(&line) {
                    DecodedLine::Frame(decoded) => assert_eq!(decoded, frame, "len {len}"),
                    other => panic!("roundtrip failed for len {len}: {other:?}"),
                }
            }
        }
        // Exact known encodings with DLC nibble mapping.
        assert_eq!(
            SlcanFdCodec::encode(&Frame::standard(0x123, vec![0xAA; 8])).unwrap(),
            b"d1238AAAAAAAAAAAAAAAA\r"
        );
        let line12 = SlcanFdCodec::encode_line(&Frame::standard(0x123, vec![0x11; 12])).unwrap();
        assert_eq!(line12.as_bytes()[4], b'9');
        let line64 =
            SlcanFdCodec::encode_line(&Frame::extended(0x1FFF_FFFF, vec![0x22; 64])).unwrap();
        assert_eq!(line64.as_bytes()[9], b'F');
        // BRS prefixes b/B decode identically to d/D.
        let brs = format!("d1238{}", "AA".repeat(8));
        assert_eq!(
            decode_fd_line(&brs),
            DecodedLine::Frame(Frame::standard(0x123, vec![0xAA; 8]))
        );
        let brs_ext = format!("b1238{}", "BB".repeat(8));
        assert_eq!(
            decode_fd_line(&brs_ext),
            DecodedLine::Frame(Frame::standard(0x123, vec![0xBB; 8]))
        );
        let brs_ext = format!("B000001238{}", "CC".repeat(8));
        assert_eq!(
            decode_fd_line(&brs_ext),
            DecodedLine::Frame(Frame::extended(0x123, vec![0xCC; 8]))
        );
        // Classical and command lines are ignored by the FD codec.
        for ignored in ["", "t1230", "T000001230", "C", "S6", "r7E00200"] {
            assert_eq!(SlcanFdCodec::decode_line(ignored), DecodedLine::Ignored);
        }
    }

    #[test]
    fn listen_only_sequence_uses_l_and_blocks_send() {
        assert_eq!(listen_only_init_sequence(6).unwrap(), b"C\rS6\rL\r");
        assert_eq!(listen_only_init_sequence(4).unwrap(), b"C\rS4\rL\r");
        assert!(listen_only_init_sequence(9).is_err());
        let handle = FakeHandle::new(b"", 4, EmptyRead::Timeout);
        let mut transport =
            SlcanTransport::from_io_listen_only_with_code(handle.io(), 6).unwrap();
        assert!(transport.is_listen_only());
        assert_eq!(handle.tx(), b"C\rS6\rL\r");
        let err = transport
            .send(&Frame::standard(0x7E0, vec![0x03, 0x22, 0xF1, 0x90]))
            .unwrap_err();
        assert!(matches!(err, Error::Blocked(_)), "{err}");
        // Refused TX must never write a `t`/`T` CAN frame line.
        assert_eq!(handle.tx(), b"C\rS6\rL\r");
        drop(transport);
        assert_eq!(handle.tx(), b"C\rS6\rL\rC\r");
    }

    #[test]
    fn slcan_fd_rejects_invalid_lengths_ids_and_malformed_lines() {
        for bad_len in [9usize, 10, 11, 13, 15, 17, 25, 33, 49, 65, 100] {
            match SlcanFdCodec::encode(&Frame::standard(0x123, vec![0; bad_len])) {
                Err(Error::Protocol(msg)) => assert!(msg.contains("CAN-FD"), "{msg}"),
                other => panic!("expected protocol error for len {bad_len}, got {other:?}"),
            }
        }
        assert!(SlcanFdCodec::encode(&Frame::standard(0x800, vec![0])).is_err());
        assert!(SlcanFdCodec::encode(&Frame::extended(0x2000_0000, vec![0])).is_err());
        for malformed in [
            "d",
            "d123",
            "d1239AA",        // DLC says 12 bytes but only 1 present
            "d1239AABBCCDDEEFF00112233", // 12? 11 bytes actually -> mismatch
            "d1231AABB",      // DLC 1 but two data bytes
            "d12G0",          // bad id hex
            "d1232GG",        // bad data hex
            "d8000",          // 11-bit id out of range
            "D200000001AA",   // 29-bit id out of range
            "d1230AA",        // DLC 0 must have no data
            "d1238AAé",       // non-ASCII
            "d123G",          // bad DLC nibble
        ] {
            match SlcanFdCodec::decode_line(malformed) {
                DecodedLine::Malformed(_) => {}
                other => panic!("expected malformed for {malformed:?}, got {other:?}"),
            }
        }
        // Fuzz-ish deterministic noise never panics for either codec.
        let mut state: u32 = 0x9E37_79B9;
        for _ in 0..2000 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let len = (state % 48) as usize;
            let mut text = String::new();
            for i in 0..len {
                let b = ((state >> ((i % 4) * 8)) & 0xFF) as u8;
                text.push(b as char);
            }
            let _ = SlcanFdCodec::decode_line(&text);
            let _ = SlcanCodec::decode_line(&text);
        }
    }
}
