//! KWP1281 (legacy VAG KKL) — protocol subset, std-only.
//!
//! Protocol facts (block layout `[length][counter][title][body…][0x03]`,
//! per-byte complement acknowledge, 5-baud wake-up with ECU address,
//! `0x55` sync + keyword bytes → protocol version, shared block counter,
//! fault-code records `[hi, lo, status]`, group-read triplets
//! `[sensor_type, A, B]`) follow the public protocol documentation and
//! the MIT-licensed `gmenounos/kw1281test` implementation; the sensor
//! decode formulas are a port of its `SensorValue` table (MIT).
//!
//! **`vehicle_verified: false`**: unverified against a real KKL
//! adapter/vehicle; the dialog is exercised through the in-memory
//! [`Kwp1281Sim`] line and [`SerialKklLine`] over a pseudo-terminal only.

use crate::kline_hal::{
    self, KLineClock, KLineLine, SerialKLine, SlowInitConfig, SystemClock, KLINE_BAUD_RATE,
};
use crate::transport::{Error, Result, SafetyMode};
use std::collections::VecDeque;
use std::time::Duration;

pub const SYNC: u8 = 0x55;
/// Keyword bytes of a KWP1281 ECU (`0x01 0x8A` → version 1281).
pub const KEYWORD_LSB: u8 = 0x01;
pub const KEYWORD_MSB: u8 = 0x8A;
pub const KWP1281_VERSION: u16 = 1281;

/// Common VAG K-Line ECU addresses for the 5-baud wake-up byte.
pub const ADDR_ENGINE: u8 = 0x01;
pub const ADDR_GEARBOX: u8 = 0x02;
pub const ADDR_ABS: u8 = 0x03;
pub const ADDR_CLIMATE: u8 = 0x08;
pub const ADDR_AIRBAG: u8 = 0x15;
pub const ADDR_INSTRUMENTS: u8 = 0x17;
pub const ADDR_COMFORT: u8 = 0x46;

/// KWP1281 block titles (subset used by this module).
pub const TITLE_READ_IDENT: u8 = 0x00;
pub const TITLE_FAULT_CODES_DELETE: u8 = 0x05;
pub const TITLE_END: u8 = 0x06;
pub const TITLE_FAULT_CODES_READ: u8 = 0x07;
pub const TITLE_ACK: u8 = 0x09;
pub const TITLE_NAK: u8 = 0x0A;
pub const TITLE_RAW_DATA_READ: u8 = 0x12;
pub const TITLE_GROUP_READ: u8 = 0x29;
pub const TITLE_GROUP_READ_RESPONSE: u8 = 0xE7;
pub const TITLE_ASCII_DATA: u8 = 0xF6;
pub const TITLE_FAULT_CODES_RESPONSE: u8 = 0xFC;

/// Safety gate for KWP1281 block titles. Every real tier permits the read
/// requests (ident, fault codes, raw data, group read) plus the protocol
/// control blocks (ACK, end). `RealClearDtc`/`RealWrite` additionally permit
/// the fault-code delete block (`0x05`).
pub fn kwp1281_allows(mode: SafetyMode, title: u8) -> bool {
    match mode {
        SafetyMode::Simulation => true,
        SafetyMode::RealReadOnly => matches!(
            title,
            TITLE_READ_IDENT
                | TITLE_END
                | TITLE_FAULT_CODES_READ
                | TITLE_ACK
                | TITLE_RAW_DATA_READ
                | TITLE_GROUP_READ
        ),
        SafetyMode::RealClearDtc | SafetyMode::RealWrite => {
            kwp1281_allows(SafetyMode::RealReadOnly, title) || title == TITLE_FAULT_CODES_DELETE
        }
    }
}

/// Protocol version from the two keyword bytes: `((msb & 0x7F) << 7) +
/// (lsb & 0x7F)` (0x01/0x8A → 1281).
pub fn protocol_version(keyword_lsb: u8, keyword_msb: u8) -> u16 {
    (((keyword_msb & 0x7F) as u16) << 7) + (keyword_lsb & 0x7F) as u16
}

/// Tester's reply to the keyword handshake: complement of the MSB.
pub fn init_reply(keyword_msb: u8) -> u8 {
    !keyword_msb
}

/// One decoded KWP1281 block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kwp1281Block {
    pub counter: u8,
    pub title: u8,
    pub body: Vec<u8>,
}

impl Kwp1281Block {
    pub fn is_ack(&self) -> bool {
        self.title == TITLE_ACK
    }

    pub fn is_nak(&self) -> bool {
        self.title == TITLE_NAK
    }

    /// ASCII payload of an AsciiData block (7-bit characters).
    pub fn ascii_text(&self) -> String {
        self.body.iter().map(|b| (b & 0x7F) as char).collect()
    }
}

/// Encode a block: `[length][counter][title][body…][0x03]` where
/// `length = body.len() + 3` (counter + title + body + end byte).
pub fn encode_block(counter: u8, title: u8, body: &[u8]) -> Result<Vec<u8>> {
    let length = body.len() + 3;
    if length > 0xFF {
        return Err(Error::Protocol(format!(
            "KWP1281 block body too long ({} bytes)",
            body.len()
        )));
    }
    let mut bytes = Vec::with_capacity(body.len() + 4);
    bytes.push(length as u8);
    bytes.push(counter);
    bytes.push(title);
    bytes.extend_from_slice(body);
    bytes.push(0x03);
    Ok(bytes)
}

/// Parse a complete encoded block, validating length and end byte.
pub fn parse_block(bytes: &[u8]) -> Result<Kwp1281Block> {
    if bytes.len() < 4 {
        return Err(Error::Protocol(format!(
            "KWP1281 block too short ({} bytes)",
            bytes.len()
        )));
    }
    let length = bytes[0] as usize;
    if bytes.len() != length + 1 {
        return Err(Error::Protocol(format!(
            "KWP1281 block length field {length} does not match {} bytes",
            bytes.len()
        )));
    }
    if bytes[bytes.len() - 1] != 0x03 {
        return Err(Error::Protocol(format!(
            "KWP1281 block end byte 0x{:02X} is not 0x03",
            bytes[bytes.len() - 1]
        )));
    }
    Ok(Kwp1281Block {
        counter: bytes[1],
        title: bytes[2],
        body: bytes[3..bytes.len() - 1].to_vec(),
    })
}

/// One VAG fault code record: 16-bit DTC number + status byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VwFaultCode {
    pub number: u16,
    pub status: u8,
}

impl VwFaultCode {
    /// Five-digit VAG fault code string (e.g. `00515`).
    pub fn code(&self) -> String {
        format!("{:05}", self.number)
    }

    /// Status pair as in VAG tools: low 7 bits and bit-7 decade.
    pub fn status_text(&self) -> String {
        format!("{:02}-{:02}", self.status & 0x7F, (self.status >> 7) * 10)
    }
}

/// Parse a FaultCodesResponse body: 3-byte records `[hi, lo, status]`;
/// `0xFFFF` records (no fault sentinel `FF FF 88`) are skipped.
pub fn parse_fault_codes(body: &[u8]) -> Result<Vec<VwFaultCode>> {
    if !body.len().is_multiple_of(3) {
        return Err(Error::Protocol(format!(
            "KWP1281 fault-code body length {} is not a multiple of 3",
            body.len()
        )));
    }
    let mut out = Vec::new();
    for chunk in body.as_chunks::<3>().0 {
        let number = u16::from_be_bytes([chunk[0], chunk[1]]);
        if number == 0xFFFF {
            continue;
        }
        out.push(VwFaultCode {
            number,
            status: chunk[2],
        });
    }
    Ok(out)
}

/// One measurement-group value: `[sensor_type, A, B]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SensorValue {
    pub sensor_type: u8,
    pub a: u8,
    pub b: u8,
}

/// Decoded measurement value (port of kw1281test `SensorValue` formulas).
#[derive(Clone, Debug, PartialEq)]
pub struct SensorReading {
    pub value: Option<f64>,
    pub unit: &'static str,
    pub text: String,
}

fn num(v: f64, unit: &'static str) -> SensorReading {
    let text = if unit.is_empty() {
        format!("{v:.1}")
    } else {
        format!("{v:.1} {unit}")
    };
    SensorReading {
        value: Some(v),
        unit,
        text,
    }
}

fn label(text: String) -> SensorReading {
    SensorReading {
        value: None,
        unit: "",
        text,
    }
}

fn fixed(value: f64, decimals: usize, unit: &'static str) -> SensorReading {
    let text = if unit.is_empty() {
        format!("{value:.decimals$}")
    } else {
        format!("{value:.decimals$} {unit}")
    };
    SensorReading {
        value: Some(value),
        unit,
        text,
    }
}

impl SensorValue {
    /// Decode the value by sensor type (types 1..=56 plus EDC15/KWP2000
    /// signed formulas 58/67..=70/78/81/83/99/116/127/171; anything else is
    /// reported as `(N A B)` like upstream `SensorValue.ToString`).
    pub fn decode(&self) -> SensorReading {
        let a = self.a as f64;
        let b = self.b as f64;
        let ai = self.a as i32;
        let bi = self.b as i32;
        let u16 = ((self.a as i32) << 8) | self.b as i32;
        let s16 = if u16 >= 0x8000 { u16 - 0x10000 } else { u16 };
        match self.sensor_type {
            1 => num(0.2 * a * b, "rpm"),
            2 => num(a * 0.002 * b, "%"),
            3 => num(0.002 * a * b, "Deg"),
            4 => {
                let v = (b - 127.0).abs() * 0.01 * a;
                SensorReading {
                    value: Some(v),
                    unit: "Deg",
                    text: format!("{v:.1} °{}", if self.b > 127 { "ATDC" } else { "BTDC" }),
                }
            }
            5 => num(a * (bi - 100) as f64 * 0.1, "°C"),
            6 => num(0.001 * a * b, "V"),
            7 => num(0.01 * a * b, "km/h"),
            8 => num(0.1 * a * b, ""),
            9 => num((bi - 127) as f64 * 0.02 * a, "Deg"),
            10 => label(if self.b == 0 { "Cold" } else { "Warm" }.to_string()),
            11 => num(0.0001 * a * (bi - 128) as f64 + 1.0, ""),
            12 => num(0.001 * a * b, "Ohm"),
            13 => num((bi - 127) as f64 * 0.001 * a, "mm"),
            14 => num(0.005 * a * b, "bar"),
            15 => num(0.01 * a * b, "ms"),
            16 => label(format!("{:08b} {:08b}", self.a, self.b)),
            17 => label(format!("\"{}{}\"", self.a as char, self.b as char)),
            18 => num(0.04 * a * b, "mbar"),
            19 => num(a * b * 0.01, "l"),
            20 => num(a * (bi - 128) as f64 / 128.0, "%"),
            21 => num(0.001 * a * b, "V"),
            22 => num(0.001 * a * b, "ms"),
            23 => num((b / 256.0) * a, "%"),
            24 => num(0.001 * a * b, "A"),
            25 => num(b * 1.421 + a / 182.0, "g/s"),
            26 => num((bi - ai) as f64, "C"),
            27 => {
                let v = (b - 128.0).abs() * 0.01 * a;
                SensorReading {
                    value: Some(v),
                    unit: "Deg",
                    text: format!("{v:.1} °{}", if self.b < 128 { "ATDC" } else { "BTDC" }),
                }
            }
            28 => num((bi - ai) as f64, ""),
            29 => label(if self.b < self.a { "Map 1" } else { "Map 2" }.to_string()),
            30 => num(b / 12.0 * a, "Deg k/w"),
            31 => num(b / 2560.0 * a, ""),
            32 => num(if bi > 128 { bi - 256 } else { bi } as f64, ""),
            33 => num(
                if self.a == 0 {
                    100.0 * b
                } else {
                    100.0 * b / a
                },
                "%",
            ),
            34 => num((bi - 128) as f64 * 0.01 * a, "Deg k/w"),
            35 => num(0.01 * a * b, "l/h"),
            36 => num(a * 2560.0 + b * 10.0, "km"),
            38 => num((bi - 128) as f64 * 0.001 * a, "Deg k/w"),
            39 => num(b / 256.0 * a, "mg/h"),
            40 => num(b * 0.1 + 25.5 * a - 400.0, "A"),
            41 => num(b + a * 255.0, "Ah"),
            42 => num(b * 0.1 + 25.5 * a - 400.0, "kW"),
            43 => num(b * 0.1 + 25.5 * a, "V"),
            44 => label(format!("{:02}:{:02}", self.a, self.b)),
            45 => num(0.1 * a * b / 100.0, ""),
            46 => num((a * 256.0 + b - 32768.0) * 0.00275, "Deg k/w"),
            47 => num((bi - 128) as f64 * a, "ms"),
            48 => num(b + a * 255.0, ""),
            49 => num(b / 4.0 * a * 0.1, "mg/h"),
            50 => num(
                if self.a == 0 {
                    (bi - 128) as f64 / 0.01
                } else {
                    (bi - 128) as f64 / (0.01 * a)
                },
                "mbar",
            ),
            51 => num(((b - 128.0) / 255.0) * a, "mg/h"),
            52 => num(b * 0.02 * a - a, "Nm"),
            53 => num((b - 128.0) * 1.4222 + 0.006 * a, "g/s"),
            54 => num(a * 256.0 + b, ""),
            55 => num(a * b / 200.0, "s"),
            56 => num(a * 256.0 + b, "WSC"),
            58 => {
                let v = ((self.b as i32 - if self.b >= 0x80 { 0x100 } else { 0 }) as f64) * 1.023;
                fixed(v, 1, "/s")
            }
            67 => fixed(s16 as f64 * 2.5, 1, "Deg"),
            68 => fixed(s16 as f64 * 0.1358, 1, "deg/s"),
            69 => fixed(s16 as f64 * 0.3255, 1, "bar"),
            70 => fixed(s16 as f64 * 0.192, 1, "m/s²"),
            78 => {
                let v = ((self.b as i32 - if self.b >= 0x80 { 0x100 } else { 0 }) as f64) * 1.819;
                fixed(v, 1, "/s")
            }
            81 => fixed(s16 as f64 * 0.04375, 1, "Deg"),
            83 => fixed(s16 as f64 * 0.01, 2, "bar"),
            99 => fixed(s16 as f64, 0, ""),
            116 => fixed(s16 as f64, 0, "rpm"),
            127 => label(format!(
                "{:04}.{:02}.{:02}",
                2000u32 + (self.b & 0x7F) as u32,
                (((self.a & 7) << 1) | (self.b >> 7)) as u32,
                (self.a >> 3) as u32
            )),
            171 => fixed(a * b / 2560.0, 2, "g"),
            other => label(format!("({other} {} {})", self.a, self.b)),
        }
    }
}

/// Parse a GroupReadResponse body: 3 bytes per sensor value.
pub fn parse_group_values(body: &[u8]) -> Result<Vec<SensorValue>> {
    if !body.len().is_multiple_of(3) {
        return Err(Error::Protocol(format!(
            "KWP1281 group body length {} is not a multiple of 3",
            body.len()
        )));
    }
    Ok(body
        .as_chunks::<3>().0.iter()
        .map(|c| SensorValue {
            sensor_type: c[0],
            a: c[1],
            b: c[2],
        })
        .collect())
}

/// Byte-level K-line link used by the dialog (a KKL serial adapter in
/// hardware, or the in-memory [`Kwp1281Sim`] in tests).
pub trait Kwp1281Line {
    /// Perform the 5-baud wake-up with the ECU address (slow init).
    fn wake_up(&mut self, address: u8) -> Result<()>;
    fn write_byte(&mut self, byte: u8) -> Result<()>;
    fn read_byte(&mut self) -> Result<u8>;
}

/// Real serial K-Line link for KWP1281, wrapping
/// [`crate::kline_hal::SerialKLine`] with an injectable [`KLineClock`].
///
/// [`Kwp1281Line::wake_up`] calls only
/// [`crate::kline_hal::slow_init_address`] (the 9-bit 5-baud address); the
/// `0x55` sync byte, keyword bytes and tester complement reply are exchanged
/// by [`Kwp1281Client::connect`] through `read_byte`/`write_byte`, so the
/// handshake is not duplicated.
///
/// **`vehicle_verified: false`**: exercised only against a pseudo-terminal
/// and simulated clocks; no physical KKL adapter or vehicle ECU was used.
/// Real serial driver timing jitter is why [`SerialKklLine::open`] defaults
/// to non-strict slow-init timing validation.
pub struct SerialKklLine<C: KLineClock = SystemClock> {
    line: SerialKLine,
    clock: C,
    strict_timing: bool,
    /// Bytes written to the half-duplex K-Line that have not yet been
    /// matched with their adapter echo (normally one byte: KWP1281 is
    /// byte-acknowledged, but a queue keeps direct callers safe too).
    echo_pending: VecDeque<u8>,
    /// Bytes read ahead while distinguishing an echoed byte from a real
    /// response byte with the same value.
    rx_pending: VecDeque<u8>,
}

impl SerialKklLine<SystemClock> {
    /// Open `path` at [`KLINE_BAUD_RATE`] with the wall clock and non-strict
    /// slow-init timing (tolerates real driver scheduling jitter).
    pub fn open(path: &str, timeout: Duration) -> Result<Self> {
        Self::open_with_clock(path, timeout, SystemClock::new(), false)
    }
}

impl<C: KLineClock> SerialKklLine<C> {
    /// Open `path` at [`KLINE_BAUD_RATE`] with an injected clock and explicit
    /// slow-init timing strictness (deterministic tests use `SimClock` and can
    /// enable strict timing).
    pub fn open_with_clock(
        path: &str,
        timeout: Duration,
        clock: C,
        strict_timing: bool,
    ) -> Result<Self> {
        let line = SerialKLine::open(path, KLINE_BAUD_RATE, timeout)?;
        Ok(Self {
            line,
            clock,
            strict_timing,
            echo_pending: VecDeque::new(),
            rx_pending: VecDeque::new(),
        })
    }

    pub fn strict_timing(&self) -> bool {
        self.strict_timing
    }

    pub fn set_strict_timing(&mut self, strict_timing: bool) {
        self.strict_timing = strict_timing;
    }

    pub fn line(&self) -> &SerialKLine {
        &self.line
    }

    pub fn line_mut(&mut self) -> &mut SerialKLine {
        &mut self.line
    }

    pub fn clock(&self) -> &C {
        &self.clock
    }
}

/// Bounded wait used to tell an echoed tester byte from an actual response
/// byte that happens to have the same value. On KWP1281 the ECU waits for the
/// tester's complement after every byte, so a byte that is immediately
/// followed by another byte without a tester write must be the echo.
const KWP1281_ECHO_PROBE_TIMEOUT: Duration = Duration::from_millis(200);

impl<C: KLineClock> SerialKklLine<C> {
    fn read_line_byte(&mut self, probe_timeout: Option<Duration>) -> Result<u8> {
        let Some(probe) = probe_timeout else {
            return KLineLine::read_byte(&mut self.line);
        };
        let original = self.line.port().timeout();
        let bounded = if original.is_zero() {
            probe
        } else {
            original.min(probe)
        };
        if self.line.port_mut().set_timeout(bounded).is_err() {
            return KLineLine::read_byte(&mut self.line);
        }
        let read = KLineLine::read_byte(&mut self.line);
        let restore = self.line.port_mut().set_timeout(original);
        match (read, restore) {
            (Ok(byte), Ok(())) => Ok(byte),
            (Ok(_), Err(e)) => Err(e),
            (Err(e), _) => Err(e),
        }
    }

    fn next_raw_byte(&mut self, probe_timeout: Option<Duration>) -> Result<u8> {
        self.read_line_byte(probe_timeout)
    }
}

impl<C: KLineClock> Kwp1281Line for SerialKklLine<C> {
    fn wake_up(&mut self, address: u8) -> Result<()> {
        self.echo_pending.clear();
        self.rx_pending.clear();
        let config = SlowInitConfig {
            strict_timing: self.strict_timing,
        };
        kline_hal::slow_init_address(&mut self.line, &mut self.clock, address, &config)?;
        Ok(())
    }

    fn write_byte(&mut self, byte: u8) -> Result<()> {
        KLineLine::write_byte(&mut self.line, byte)?;
        self.echo_pending.push_back(byte);
        Ok(())
    }

    /// Read the next ECU byte, stripping an exact adapter echo when present.
    ///
    /// Some K-Line adapters (and ELM327-emulator `-K`) echo every transmitted
    /// byte before the ECU answer; others do not. Echo bytes are matched
    /// against the exact byte(s) written by this link. If the candidate byte
    /// equals the expected echo, a bounded probe checks whether another byte
    /// follows immediately: KWP1281 ECUs wait for the tester's complement
    /// after each response byte, so a following byte proves the candidate was
    /// only the echo. If the probe times out, the candidate is the real
    /// response byte and is returned unchanged.
    fn read_byte(&mut self) -> Result<u8> {
        loop {
            if let Some(expected) = self.echo_pending.front().copied() {
                let candidate = match self.rx_pending.pop_front() {
                    Some(byte) => byte,
                    None => self.next_raw_byte(None)?,
                };
                if candidate != expected {
                    // The adapter did not echo this write; the byte is a real
                    // response byte.
                    self.echo_pending.clear();
                    return Ok(candidate);
                }
                // Ambiguous: echo and response byte can share the same value.
                // Wait briefly for a following byte. If one arrives without a
                // tester write, the candidate was the echo.
                if let Some(next) = self.rx_pending.pop_front() {
                    self.echo_pending.pop_front();
                    self.rx_pending.push_front(next);
                    continue;
                }
                match self.next_raw_byte(Some(KWP1281_ECHO_PROBE_TIMEOUT)) {
                    Ok(next) => {
                        self.echo_pending.pop_front();
                        self.rx_pending.push_front(next);
                        continue;
                    }
                    Err(Error::Timeout) => {
                        // No echo followed: keep the candidate as the response.
                        self.echo_pending.clear();
                        return Ok(candidate);
                    }
                    Err(e) => return Err(e),
                }
            } else if let Some(byte) = self.rx_pending.pop_front() {
                return Ok(byte);
            } else {
                return self.next_raw_byte(None);
            }
        }
    }
}

/// Result of [`Kwp1281Client::connect`]: protocol version, address and
/// the ECU's identification blocks sent after the keyword handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kwp1281Session {
    pub protocol_version: u16,
    pub address: u8,
    pub blocks: Vec<Kwp1281Block>,
}

impl Kwp1281Session {
    /// Joined ASCII text of the AsciiData identification blocks.
    pub fn ident_text(&self) -> String {
        self.blocks
            .iter()
            .filter(|b| b.title == TITLE_ASCII_DATA)
            .map(|b| b.ascii_text())
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    }
}

/// KWP1281 dialog client (subset: ident, fault codes read/clear, group
/// read, end). Every block title passes the [`SafetyMode`] gate.
pub struct Kwp1281Client<'a, L: Kwp1281Line> {
    line: &'a mut L,
    mode: SafetyMode,
    counter: Option<u8>,
    protocol_version: u16,
    address: u8,
}

impl<'a, L: Kwp1281Line> Kwp1281Client<'a, L> {
    pub fn new(line: &'a mut L, mode: SafetyMode) -> Self {
        Kwp1281Client {
            line,
            mode,
            counter: None,
            protocol_version: 0,
            address: 0,
        }
    }

    pub fn mode(&self) -> SafetyMode {
        self.mode
    }

    pub fn protocol_version(&self) -> u16 {
        self.protocol_version
    }

    pub fn address(&self) -> u8 {
        self.address
    }

    fn read_ack_byte(&mut self) -> Result<u8> {
        let b = self.line.read_byte()?;
        self.line.write_byte(!b)?;
        Ok(b)
    }

    fn write_ack_byte(&mut self, b: u8) -> Result<()> {
        self.line.write_byte(b)?;
        let c = self.line.read_byte()?;
        if c != !b {
            return Err(Error::Protocol(format!(
                "KWP1281 complement mismatch: sent 0x{b:02X}, expected 0x{:02X}, got 0x{c:02X}",
                !b
            )));
        }
        Ok(())
    }

    /// Slow (5-baud) init with the ECU address, keyword handshake, and
    /// reception of the ECU's spontaneous identification blocks.
    pub fn connect(&mut self, address: u8) -> Result<Kwp1281Session> {
        self.address = address;
        self.counter = None;
        self.line.wake_up(address)?;
        let sync = self.line.read_byte()?;
        if sync != SYNC {
            return Err(Error::Protocol(format!(
                "KWP1281: expected sync 0x55, got 0x{sync:02X}"
            )));
        }
        let lsb = self.line.read_byte()?;
        let msb = self.line.read_byte()?;
        self.protocol_version = protocol_version(lsb, msb);
        self.line.write_byte(init_reply(msb))?;
        let blocks = self.receive_blocks()?;
        Ok(Kwp1281Session {
            protocol_version: self.protocol_version,
            address,
            blocks,
        })
    }

    fn send_block(&mut self, title: u8, body: &[u8]) -> Result<()> {
        if !kwp1281_allows(self.mode, title) {
            return Err(Error::Blocked(format!(
                "KWP1281 block 0x{title:02X} is blocked in {:?} mode (read-only: ident/fault-read/raw/group-read allowed)",
                self.mode
            )));
        }
        let counter = self.counter.unwrap_or(0);
        let bytes = encode_block(counter, title, body)?;
        self.counter = Some(counter.wrapping_add(1));
        for (i, &b) in bytes.iter().enumerate() {
            if i == bytes.len() - 1 {
                // Block end 0x03 is not acknowledged.
                self.line.write_byte(b)?;
            } else {
                self.write_ack_byte(b)?;
            }
        }
        Ok(())
    }

    fn read_block(&mut self) -> Result<Kwp1281Block> {
        // First byte: tolerate a repeated 0x55 + keyword burst.
        let mut length = self.read_ack_byte()?;
        for _ in 0..3 {
            if length != SYNC {
                break;
            }
            let _lsb = self.line.read_byte()?;
            let msb = self.line.read_byte()?;
            self.line.write_byte(init_reply(msb))?;
            length = self.read_ack_byte()?;
        }
        if length == SYNC {
            return Err(Error::Protocol("KWP1281: repeated sync without block".into()));
        }
        let total = length as usize + 1;
        if total < 4 {
            return Err(Error::Protocol(format!(
                "KWP1281: invalid block length {length}"
            )));
        }
        let counter = self.read_ack_byte()?;
        match self.counter {
            None => self.counter = Some(counter.wrapping_add(1)),
            Some(expected) => {
                if counter != expected {
                    return Err(Error::Protocol(format!(
                        "KWP1281 block counter 0x{counter:02X}, expected 0x{expected:02X}"
                    )));
                }
                self.counter = Some(expected.wrapping_add(1));
            }
        }
        let title = self.read_ack_byte()?;
        let body_len = total - 4;
        let mut body = Vec::with_capacity(body_len);
        for _ in 0..body_len {
            body.push(self.read_ack_byte()?);
        }
        let end = self.line.read_byte()?;
        if end != 0x03 {
            return Err(Error::Protocol(format!(
                "KWP1281: expected block end 0x03, got 0x{end:02X}"
            )));
        }
        Ok(Kwp1281Block {
            counter,
            title,
            body,
        })
    }

    fn receive_blocks(&mut self) -> Result<Vec<Kwp1281Block>> {
        let mut blocks = Vec::new();
        for _ in 0..32 {
            let block = self.read_block()?;
            let stop = block.is_ack() || block.is_nak();
            blocks.push(block);
            if stop {
                break;
            }
            self.send_block(TITLE_ACK, &[])?;
        }
        Ok(blocks)
    }

    /// Request identification blocks (title 0x00).
    pub fn read_ident(&mut self) -> Result<Vec<Kwp1281Block>> {
        self.send_block(TITLE_READ_IDENT, &[])?;
        self.receive_blocks()
    }

    fn collect_faults(&self, blocks: &[Kwp1281Block]) -> Result<Vec<VwFaultCode>> {
        let mut out = Vec::new();
        for block in blocks {
            if block.is_nak() {
                return Err(Error::Protocol("KWP1281 request rejected (NAK)".into()));
            }
            if block.title == TITLE_FAULT_CODES_RESPONSE {
                out.extend(parse_fault_codes(&block.body)?);
            }
        }
        Ok(out)
    }

    /// Read fault codes (title 0x07).
    pub fn read_fault_codes(&mut self) -> Result<Vec<VwFaultCode>> {
        self.send_block(TITLE_FAULT_CODES_READ, &[])?;
        let blocks = self.receive_blocks()?;
        self.collect_faults(&blocks)
    }

    /// Delete fault codes (title 0x05); returns the remaining list.
    /// Blocked in real-vehicle read-only mode.
    pub fn clear_fault_codes(&mut self) -> Result<Vec<VwFaultCode>> {
        self.send_block(TITLE_FAULT_CODES_DELETE, &[])?;
        let blocks = self.receive_blocks()?;
        self.collect_faults(&blocks)
    }

    /// Read one measurement group (title 0x29, response 0xE7).
    pub fn group_read(&mut self, group: u8) -> Result<Vec<SensorValue>> {
        self.send_block(TITLE_GROUP_READ, &[group])?;
        let blocks = self.receive_blocks()?;
        for block in &blocks {
            if block.is_nak() {
                return Err(Error::Protocol(format!(
                    "KWP1281 group {group} not available (NAK)"
                )));
            }
        }
        let Some(resp) = blocks
            .iter()
            .find(|b| b.title == TITLE_GROUP_READ_RESPONSE)
        else {
            return Err(Error::Protocol("KWP1281: no group-read response block".into()));
        };
        parse_group_values(&resp.body)
    }

    /// End communication block (title 0x06).
    pub fn end_communication(&mut self) -> Result<()> {
        self.send_block(TITLE_END, &[])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SimState {
    /// Not connected (reset after end-communication).
    Idle,
    /// Keyword reply expected from the tester (~keyword MSB); init bytes
    /// (`0x55`, keyword LSB, keyword MSB) are queued for reading.
    WaitKeywordReply,
    /// Collecting a block written by the tester.
    Receiving { buf: Vec<u8> },
    /// Sending a response block; each non-final byte needs the tester's
    /// complement before the next byte is released.
    Sending {
        bytes: Vec<u8>,
        pos: usize,
        ack_pending: bool,
    },
}

/// In-memory KWP1281 ECU simulator (legacy VAG KKL lab, no hardware):
/// answers the 5-baud init with `0x55 0x01 0x8A`, speaks the complement-
/// acknowledged block protocol and serves ident, fault codes (default
/// 00515 and 00513) and two measurement groups.
pub struct Kwp1281Sim {
    state: SimState,
    out: VecDeque<u8>,
    pending: VecDeque<(u8, Vec<u8>)>,
    counter: Option<u8>,
    faults: Vec<(u16, u8)>,
    ident: String,
    address: u8,
}

impl Default for Kwp1281Sim {
    fn default() -> Self {
        Self::new()
    }
}

impl Kwp1281Sim {
    pub fn new() -> Self {
        Self::with_faults(vec![(0x0203, 0x05), (0x0201, 0x05)])
    }

    pub fn with_faults(faults: Vec<(u16, u8)>) -> Self {
        Kwp1281Sim {
            state: SimState::Idle,
            out: VecDeque::new(),
            pending: VecDeque::new(),
            counter: None,
            faults,
            ident: "OPENLAUNCH KWP1281 SIM ECU".to_string(),
            address: 0,
        }
    }

    pub fn fault_count(&self) -> usize {
        self.faults.len()
    }

    pub fn ident_text(&self) -> &str {
        &self.ident
    }

    pub fn address(&self) -> u8 {
        self.address
    }

    fn faults_body(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for (number, status) in &self.faults {
            body.push((number >> 8) as u8);
            body.push((*number & 0xFF) as u8);
            body.push(*status);
        }
        // No-more-faults sentinel record.
        body.extend_from_slice(&[0xFF, 0xFF, 0x88]);
        body
    }

    fn start_next_block(&mut self) {
        let Some((title, body)) = self.pending.pop_front() else {
            return;
        };
        let counter = self.counter.unwrap_or(0);
        if let Ok(bytes) = encode_block(counter, title, &body) {
            self.counter = Some(counter.wrapping_add(1));
            self.state = SimState::Sending {
                bytes,
                pos: 0,
                ack_pending: false,
            };
        }
    }

    fn handle_block(&mut self, raw: &[u8]) -> Result<()> {
        let block = parse_block(raw)?;
        match self.counter {
            None => self.counter = Some(block.counter.wrapping_add(1)),
            Some(expected) => {
                if block.counter != expected {
                    return Err(Error::Protocol(format!(
                        "KWP1281 sim: block counter 0x{:02X}, expected 0x{:02X}",
                        block.counter, expected
                    )));
                }
                self.counter = Some(expected.wrapping_add(1));
            }
        }
        match block.title {
            TITLE_ACK => {
                // Tester acknowledged a data block: send the next queued
                // block (trailing ACK or continuation).
                self.start_next_block();
            }
            TITLE_READ_IDENT => {
                self.pending
                    .push_back((TITLE_ASCII_DATA, self.ident.as_bytes().to_vec()));
                self.pending.push_back((TITLE_ACK, Vec::new()));
                self.start_next_block();
            }
            TITLE_FAULT_CODES_READ => {
                let body = self.faults_body();
                self.pending
                    .push_back((TITLE_FAULT_CODES_RESPONSE, body));
                self.pending.push_back((TITLE_ACK, Vec::new()));
                self.start_next_block();
            }
            TITLE_FAULT_CODES_DELETE => {
                self.faults.clear();
                let body = self.faults_body();
                self.pending
                    .push_back((TITLE_FAULT_CODES_RESPONSE, body));
                self.pending.push_back((TITLE_ACK, Vec::new()));
                self.start_next_block();
            }
            TITLE_GROUP_READ => {
                let group = block.body.first().copied().unwrap_or(0xFF);
                match sim_group(group) {
                    Some(body) => {
                        self.pending
                            .push_back((TITLE_GROUP_READ_RESPONSE, body));
                        self.pending.push_back((TITLE_ACK, Vec::new()));
                        self.start_next_block();
                    }
                    None => {
                        self.pending.push_back((TITLE_NAK, Vec::new()));
                        self.start_next_block();
                    }
                }
            }
            TITLE_END => {
                self.pending.push_back((TITLE_ACK, Vec::new()));
                self.start_next_block();
            }
            _ => {
                self.pending.push_back((TITLE_NAK, Vec::new()));
                self.start_next_block();
            }
        }
        Ok(())
    }
}

/// Simulator measurement groups: group 1 → 780 rpm, 90 °C, 14.2 V, 2.5 %;
/// group 2 → 840 rpm, 108 °C, 14.0 V, 6.0.
fn sim_group(group: u8) -> Option<Vec<u8>> {
    match group {
        1 => Some(vec![
            1, 39, 100, // 0.2 * 39 * 100 = 780 rpm
            5, 10, 190, // 10 * (190 - 100) * 0.1 = 90.0 °C
            6, 142, 100, // 0.001 * 142 * 100 = 14.2 V
            2, 25, 50, // 0.002 * 25 * 50 = 2.5 %
        ]),
        2 => Some(vec![
            1, 40, 105, // 840 rpm
            5, 12, 190, // 108.0 °C
            6, 140, 100, // 14.0 V
            8, 2, 30, // 6.0
        ]),
        _ => None,
    }
}

impl Kwp1281Line for Kwp1281Sim {
    fn wake_up(&mut self, address: u8) -> Result<()> {
        if address == 0 {
            return Err(Error::Protocol("KWP1281: invalid ECU address 0x00".into()));
        }
        self.address = address;
        self.out.clear();
        self.pending.clear();
        self.counter = None;
        self.out.push_back(SYNC);
        self.out.push_back(KEYWORD_LSB);
        self.out.push_back(KEYWORD_MSB);
        self.state = SimState::WaitKeywordReply;
        Ok(())
    }

    fn write_byte(&mut self, b: u8) -> Result<()> {
        let state = std::mem::replace(&mut self.state, SimState::Idle);
        match state {
            SimState::Idle => Err(Error::Protocol("KWP1281 sim: not connected".into())),
            SimState::WaitKeywordReply => {
                let expected = init_reply(KEYWORD_MSB);
                if b != expected {
                    self.state = SimState::WaitKeywordReply;
                    return Err(Error::Protocol(format!(
                        "KWP1281 sim: expected keyword complement 0x{expected:02X}, got 0x{b:02X}"
                    )));
                }
                self.state = SimState::Receiving { buf: Vec::new() };
                self.counter = Some(0);
                self.pending
                    .push_back((TITLE_ASCII_DATA, self.ident.as_bytes().to_vec()));
                self.pending.push_back((TITLE_ACK, Vec::new()));
                self.start_next_block();
                Ok(())
            }
            SimState::Sending {
                bytes,
                pos,
                ack_pending,
            } => {
                if !ack_pending || pos == 0 {
                    self.state = SimState::Sending {
                        bytes,
                        pos,
                        ack_pending,
                    };
                    return Err(Error::Protocol(
                        "KWP1281 sim: unexpected write during send".into(),
                    ));
                }
                let expected = !bytes[pos - 1];
                if b != expected {
                    self.state = SimState::Sending {
                        bytes,
                        pos,
                        ack_pending,
                    };
                    return Err(Error::Protocol(format!(
                        "KWP1281 sim: complement mismatch (expected 0x{expected:02X}, got 0x{b:02X})"
                    )));
                }
                self.state = SimState::Sending {
                    bytes,
                    pos,
                    ack_pending: false,
                };
                Ok(())
            }
            SimState::Receiving { mut buf } => {
                buf.push(b);
                let total = buf[0] as usize + 1;
                if total < 4 {
                    self.state = SimState::Receiving { buf };
                    return Err(Error::Protocol("KWP1281 sim: block too short".into()));
                }
                if buf.len() < total {
                    // Every non-final tester byte is answered with its
                    // complement.
                    self.out.push_back(!b);
                    self.state = SimState::Receiving { buf };
                    Ok(())
                } else if b != 0x03 {
                    self.state = SimState::Receiving { buf };
                    Err(Error::Protocol(format!(
                        "KWP1281 sim: bad block end 0x{b:02X}"
                    )))
                } else {
                    self.state = SimState::Receiving { buf: Vec::new() };
                    self.handle_block(&buf)
                }
            }
        }
    }

    fn read_byte(&mut self) -> Result<u8> {
        let state = std::mem::replace(&mut self.state, SimState::Idle);
        match state {
            SimState::WaitKeywordReply => {
                self.state = SimState::WaitKeywordReply;
                self.out.pop_front().ok_or(Error::Timeout)
            }
            SimState::Receiving { buf } => {
                self.state = SimState::Receiving { buf };
                self.out.pop_front().ok_or(Error::Timeout)
            }
            SimState::Sending {
                bytes,
                pos,
                ack_pending,
            } => {
                if ack_pending {
                    self.state = SimState::Sending {
                        bytes,
                        pos,
                        ack_pending,
                    };
                    return Err(Error::Protocol(
                        "KWP1281 sim: tester read before acknowledging byte".into(),
                    ));
                }
                if pos >= bytes.len() {
                    self.state = SimState::Receiving { buf: Vec::new() };
                    return Err(Error::Timeout);
                }
                let b = bytes[pos];
                let next = pos + 1;
                if next >= bytes.len() {
                    // The final 0x03 byte is not acknowledged.
                    self.state = SimState::Receiving { buf: Vec::new() };
                } else {
                    self.state = SimState::Sending {
                        bytes,
                        pos: next,
                        ack_pending: true,
                    };
                }
                Ok(b)
            }
            SimState::Idle => Err(Error::Timeout),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Error, SafetyMode};

    #[test]
    fn block_encoding_and_parsing_roundtrip() {
        assert_eq!(
            encode_block(0, TITLE_ACK, &[]).unwrap(),
            vec![0x03, 0x00, 0x09, 0x03]
        );
        let bytes = encode_block(5, TITLE_FAULT_CODES_READ, &[0x29, 0x01]).unwrap();
        assert_eq!(bytes, vec![0x05, 0x05, 0x07, 0x29, 0x01, 0x03]);
        let block = parse_block(&bytes).unwrap();
        assert_eq!(block.counter, 5);
        assert_eq!(block.title, TITLE_FAULT_CODES_READ);
        assert_eq!(block.body, vec![0x29, 0x01]);
        assert!(!block.is_ack() && !block.is_nak());

        assert!(parse_block(&[0x05, 0x05, 0x07, 0x29, 0x01]).is_err()); // no end byte
        assert!(parse_block(&[0x05, 0x05, 0x07, 0x29, 0x01, 0x04]).is_err()); // bad end
        assert!(parse_block(&[0x09, 0x05, 0x07, 0x03]).is_err()); // short
        assert!(parse_block(&[]).is_err());
        assert!(encode_block(0, 0x07, &vec![0u8; 253]).is_err());
    }

    #[test]
    fn init_keyword_and_protocol_version() {
        assert_eq!(protocol_version(KEYWORD_LSB, KEYWORD_MSB), 1281);
        assert_eq!(init_reply(KEYWORD_MSB), 0x75); // ~0x8A
        assert_eq!(protocol_version(0x0A, 0x8F), 1930);
    }

    #[test]
    fn fault_code_body_parsing() {
        let body = [0x02, 0x03, 0x05, 0x02, 0x01, 0x25, 0xFF, 0xFF, 0x88];
        let codes = parse_fault_codes(&body).unwrap();
        assert_eq!(codes.len(), 2);
        assert_eq!(codes[0].number, 515);
        assert_eq!(codes[0].code(), "00515");
        assert_eq!(codes[0].status, 0x05);
        assert_eq!(codes[0].status_text(), "05-00");
        assert_eq!(codes[1].number, 513);
        assert_eq!(codes[1].code(), "00513");
        assert_eq!(codes[1].status_text(), "37-00");
        assert!(parse_fault_codes(&[0x02, 0x03]).is_err());
        assert!(parse_fault_codes(&[]).unwrap().is_empty());
    }

    #[test]
    fn sensor_value_decoding() {
        let rpm = SensorValue {
            sensor_type: 1,
            a: 39,
            b: 100,
        }
        .decode();
        assert_eq!(rpm.unit, "rpm");
        assert!((rpm.value.unwrap() - 780.0).abs() < 1e-9);
        assert_eq!(rpm.text, "780.0 rpm");

        let temp = SensorValue {
            sensor_type: 5,
            a: 10,
            b: 190,
        }
        .decode();
        assert_eq!(temp.unit, "°C");
        assert!((temp.value.unwrap() - 90.0).abs() < 1e-9);

        let volt = SensorValue {
            sensor_type: 6,
            a: 142,
            b: 100,
        }
        .decode();
        assert_eq!(volt.unit, "V");
        assert!((volt.value.unwrap() - 14.2).abs() < 1e-9);
        assert_eq!(volt.text, "14.2 V");

        let pct = SensorValue {
            sensor_type: 2,
            a: 25,
            b: 50,
        }
        .decode();
        assert_eq!(pct.unit, "%");
        assert!((pct.value.unwrap() - 2.5).abs() < 1e-9);

        let cold = SensorValue {
            sensor_type: 10,
            a: 0,
            b: 0,
        }
        .decode();
        assert_eq!(cold.text, "Cold");
        assert!(cold.value.is_none());

        let bits = SensorValue {
            sensor_type: 16,
            a: 0b1010,
            b: 0b00000001,
        }
        .decode();
        assert_eq!(bits.text, "00001010 00000001");

        let clock = SensorValue {
            sensor_type: 44,
            a: 3,
            b: 15,
        }
        .decode();
        assert_eq!(clock.text, "03:15");

        let unknown = SensorValue {
            sensor_type: 250,
            a: 1,
            b: 2,
        }
        .decode();
        assert!(unknown.text.contains("250"));
        assert!(unknown.value.is_none());
    }

    #[test]
    fn sim_dialog_reads_ident_faults_and_groups() {
        let mut sim = Kwp1281Sim::new();
        let mut client = Kwp1281Client::new(&mut sim, SafetyMode::Simulation);
        let session = client.connect(ADDR_ENGINE).unwrap();
        assert_eq!(session.protocol_version, 1281);
        assert_eq!(session.address, ADDR_ENGINE);
        assert_eq!(client.protocol_version(), 1281);
        assert!(session.ident_text().contains("OPENLAUNCH KWP1281"));

        let faults = client.read_fault_codes().unwrap();
        assert_eq!(faults.len(), 2);
        assert_eq!(faults[0].code(), "00515");
        assert_eq!(faults[1].code(), "00513");

        let values = client.group_read(1).unwrap();
        assert_eq!(values.len(), 4);
        let texts: Vec<String> = values.iter().map(|v| v.decode().text).collect();
        assert_eq!(texts[0], "780.0 rpm");
        assert!(texts[1].contains("90.0 °C"), "{}", texts[1]);
        assert_eq!(texts[2], "14.2 V");
        assert!(texts[3].ends_with('%'), "{}", texts[3]);

        assert!(client.group_read(99).is_err());

        let remaining = client.clear_fault_codes().unwrap();
        assert!(remaining.is_empty());
        assert!(client.read_fault_codes().unwrap().is_empty());
        client.end_communication().unwrap();
    }

    #[test]
    fn real_mode_blocks_clear_but_allows_reads() {
        let mut sim = Kwp1281Sim::new();
        {
            let mut client = Kwp1281Client::new(&mut sim, SafetyMode::RealReadOnly);
            client.connect(ADDR_ENGINE).unwrap();
            assert_eq!(client.read_fault_codes().unwrap().len(), 2);
            assert_eq!(client.group_read(1).unwrap().len(), 4);
            assert!(matches!(
                client.clear_fault_codes(),
                Err(Error::Blocked(_))
            ));
            client.end_communication().unwrap();
        }
        assert_eq!(sim.fault_count(), 2);
        {
            let mut client = Kwp1281Client::new(&mut sim, SafetyMode::Simulation);
            client.connect(ADDR_ENGINE).unwrap();
            assert!(client.clear_fault_codes().unwrap().is_empty());
            client.end_communication().unwrap();
        }
        assert_eq!(sim.fault_count(), 0);
        assert!(kwp1281_allows(
            SafetyMode::RealClearDtc,
            TITLE_FAULT_CODES_DELETE
        ));
        assert!(kwp1281_allows(
            SafetyMode::RealWrite,
            TITLE_FAULT_CODES_DELETE
        ));
        assert!(!kwp1281_allows(
            SafetyMode::RealReadOnly,
            TITLE_FAULT_CODES_DELETE
        ));
    }

    #[test]
    fn complement_mismatch_is_reported() {
        struct BadLine {
            reads: usize,
        }
        impl Kwp1281Line for BadLine {
            fn wake_up(&mut self, _address: u8) -> crate::transport::Result<()> {
                self.reads = 0;
                Ok(())
            }
            fn write_byte(&mut self, _byte: u8) -> crate::transport::Result<()> {
                Ok(())
            }
            fn read_byte(&mut self) -> crate::transport::Result<u8> {
                self.reads += 1;
                Ok(match self.reads {
                    1 => 0x55,
                    2 => 0x01,
                    3 => 0x8A,
                    4 => 0x03, // block length: empty-body ident block
                    5 => 0x00, // counter
                    6 => 0x00, // title (ReadIdent)
                    7 => 0x03, // block end
                    _ => 0x00, // wrong complement for the tester's ACK byte
                })
            }
        }
        let mut line = BadLine { reads: 0 };
        let mut client = Kwp1281Client::new(&mut line, SafetyMode::Simulation);
        let err = client.connect(ADDR_ENGINE).unwrap_err();
        assert!(err.to_string().contains("complement"), "{err}");
    }

    #[cfg(unix)]
    struct PtyPair {
        master: serialport::TTYPort,
        _slave: serialport::TTYPort,
        path: String,
    }

    #[cfg(unix)]
    fn pty_pair() -> Option<PtyPair> {
        use serialport::SerialPort as _;
        let (master, slave) = serialport::TTYPort::pair().ok()?;
        let path = slave.name()?;
        Some(PtyPair {
            master,
            _slave: slave,
            path,
        })
    }

    #[cfg(unix)]
    fn pty_write_all(port: &mut serialport::TTYPort, bytes: &[u8]) {
        use std::io::Write as _;
        port.write_all(bytes).expect("PTY write");
        port.flush().expect("PTY flush");
    }

    #[cfg(unix)]
    fn pty_read_exact(port: &mut serialport::TTYPort, buf: &mut [u8]) {
        use std::io::Read as _;
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut filled = 0;
        while filled < buf.len() {
            match port.read(&mut buf[filled..]) {
                Ok(0) => panic!("PTY EOF at byte {filled}/{}", buf.len()),
                Ok(n) => filled += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "PTY read timed out at byte {filled}/{}",
                        buf.len()
                    );
                }
                Err(e) => panic!("PTY read failed: {e}"),
            }
        }
    }

    /// Server side of one ECU→tester block: send each byte and wait for the
    /// tester's complement ACK on every byte except the final `0x03`.
    #[cfg(unix)]
    fn pty_send_block(port: &mut serialport::TTYPort, block: &[u8]) {
        for (i, &byte) in block.iter().enumerate() {
            pty_write_all(port, &[byte]);
            if i + 1 < block.len() {
                let mut ack = [0u8; 1];
                pty_read_exact(port, &mut ack);
                assert_eq!(ack[0], !byte, "tester complement for 0x{byte:02X}");
            }
        }
    }

    /// Server side of one tester→ECU block: read the full block, sending the
    /// complement ACK for every non-final byte.
    #[cfg(unix)]
    fn pty_recv_block(port: &mut serialport::TTYPort) -> Vec<u8> {
        let mut first = [0u8; 1];
        pty_read_exact(port, &mut first);
        let length = first[0] as usize;
        let total = length + 1;
        assert!(total >= 4, "short tester block length {length}");
        let mut block = vec![first[0]];
        pty_write_all(port, &[!first[0]]);
        while block.len() < total {
            let mut byte = [0u8; 1];
            pty_read_exact(port, &mut byte);
            block.push(byte[0]);
            if block.len() < total {
                pty_write_all(port, &[!byte[0]]);
            }
        }
        block
    }

    #[cfg(unix)]
    #[test]
    fn serial_kkl_line_connect_handshake_over_pty() {
        use crate::kline_hal::SimClock;
        use crate::transport::Error;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP1281 PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let ident = "OPENLAUNCH PTY KWP1281 ECU";
        let server_ident = ident.to_string();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;
            // Keyword handshake after the 5-baud wake-up.
            pty_write_all(&mut master, &[SYNC, KEYWORD_LSB, KEYWORD_MSB]);
            let mut reply = [0u8; 1];
            pty_read_exact(&mut master, &mut reply);
            assert_eq!(reply[0], init_reply(KEYWORD_MSB));

            // Spontaneous ident block after the keyword reply, then the
            // trailing ACK block after the tester's ACK (shared block counter:
            // ECU ident counter 0, tester ACK counter 1, ECU ACK counter 2).
            let ident_block = encode_block(0, TITLE_ASCII_DATA, server_ident.as_bytes()).unwrap();
            pty_send_block(&mut master, &ident_block);
            let tester_ack = parse_block(&pty_recv_block(&mut master)).unwrap();
            assert_eq!(tester_ack.counter, 1);
            assert_eq!(tester_ack.title, TITLE_ACK);
            let trailing_ack = encode_block(2, TITLE_ACK, &[]).unwrap();
            pty_send_block(&mut master, &trailing_ack);

            // Explicit ReadIdent request (counter 3) → ident block counter 4,
            // tester ACK counter 5, ECU ACK counter 6.
            let request = parse_block(&pty_recv_block(&mut master)).unwrap();
            assert_eq!(request.counter, 3);
            assert_eq!(request.title, TITLE_READ_IDENT);
            let ident_block = encode_block(4, TITLE_ASCII_DATA, server_ident.as_bytes()).unwrap();
            pty_send_block(&mut master, &ident_block);
            let tester_ack = parse_block(&pty_recv_block(&mut master)).unwrap();
            assert_eq!(tester_ack.counter, 5);
            assert_eq!(tester_ack.title, TITLE_ACK);
            let trailing_ack = encode_block(6, TITLE_ACK, &[]).unwrap();
            pty_send_block(&mut master, &trailing_ack);
            // Keep the PTY master open until the client has drained the final
            // block; dropping it early makes slave reads fail with EIO/EPIPE.
            let _ = done_rx.recv();
        });

        // SimClock makes the 1.8 s 5-baud address instantaneous; strict timing
        // passes exactly 200 ms per bit.
        let mut line = SerialKklLine::open_with_clock(
            &path,
            Duration::from_millis(800),
            SimClock::new(),
            true,
        )
        .expect("open serial KKL PTY line");
        let mut client = Kwp1281Client::new(&mut line, SafetyMode::RealReadOnly);
        let session = client.connect(ADDR_ENGINE).expect("connect over PTY");
        assert_eq!(session.protocol_version, 1281);
        assert_eq!(session.protocol_version, KWP1281_VERSION);
        assert_eq!(session.address, ADDR_ENGINE);
        assert_eq!(session.ident_text(), ident);

        let ident_blocks = client.read_ident().expect("read ident over PTY");
        let joined = ident_blocks
            .iter()
            .filter(|b| b.title == TITLE_ASCII_DATA)
            .map(|b| b.ascii_text())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(joined, ident);
        assert!(matches!(client.clear_fault_codes(), Err(Error::Blocked(_))));

        done_tx.send(()).unwrap();
        server.join().expect("KWP1281 PTY server thread");
    }

    /// Echoing peer helpers: every tester byte is echoed before the ECU
    /// complement/next block byte, matching half-duplex KKL adapters.
    #[cfg(unix)]
    fn pty_send_block_echo(port: &mut serialport::TTYPort, block: &[u8]) {
        for (i, &byte) in block.iter().enumerate() {
            pty_write_all(port, &[byte]);
            if i + 1 < block.len() {
                let mut ack = [0u8; 1];
                pty_read_exact(port, &mut ack);
                assert_eq!(ack[0], !byte, "tester complement for 0x{byte:02X}");
                pty_write_all(port, &ack); // echo the tester's byte
            }
        }
    }

    #[cfg(unix)]
    fn pty_recv_block_echo(port: &mut serialport::TTYPort) -> Vec<u8> {
        let mut first = [0u8; 1];
        pty_read_exact(port, &mut first);
        let length = first[0] as usize;
        let total = length + 1;
        assert!(total >= 4, "short tester block length {length}");
        let mut block = vec![first[0]];
        pty_write_all(port, &first); // echo tester byte
        pty_write_all(port, &[!first[0]]); // ECU complement
        while block.len() < total {
            let mut byte = [0u8; 1];
            pty_read_exact(port, &mut byte);
            block.push(byte[0]);
            pty_write_all(port, &byte); // echo tester byte (including final 0x03)
            if block.len() < total {
                pty_write_all(port, &[!byte[0]]); // ECU complement
            }
        }
        block
    }

    #[cfg(unix)]
    #[test]
    fn serial_kkl_line_strips_half_duplex_echo_over_pty() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP1281 echo PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let ident = "OPENLAUNCH PTY ECHO KPW1281 ECU";
        let server_ident = ident.to_string();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;
            pty_write_all(&mut master, &[SYNC, KEYWORD_LSB, KEYWORD_MSB]);
            let mut reply = [0u8; 1];
            pty_read_exact(&mut master, &mut reply);
            pty_write_all(&mut master, &reply); // echo init reply
            assert_eq!(reply[0], init_reply(KEYWORD_MSB));

            // Spontaneous ident block + trailing ACK, with echo of every
            // tester block byte / complement.
            let ident_block = encode_block(0, TITLE_ASCII_DATA, server_ident.as_bytes()).unwrap();
            pty_send_block_echo(&mut master, &ident_block);
            let tester_ack = parse_block(&pty_recv_block_echo(&mut master)).unwrap();
            assert_eq!(tester_ack.counter, 1);
            assert_eq!(tester_ack.title, TITLE_ACK);
            let trailing_ack = encode_block(2, TITLE_ACK, &[]).unwrap();
            pty_send_block_echo(&mut master, &trailing_ack);

            // Explicit ReadIdent request (counter 3).
            let request = parse_block(&pty_recv_block_echo(&mut master)).unwrap();
            assert_eq!(request.counter, 3);
            assert_eq!(request.title, TITLE_READ_IDENT);
            let ident_block = encode_block(4, TITLE_ASCII_DATA, server_ident.as_bytes()).unwrap();
            pty_send_block_echo(&mut master, &ident_block);
            let tester_ack = parse_block(&pty_recv_block_echo(&mut master)).unwrap();
            assert_eq!(tester_ack.counter, 5);
            assert_eq!(tester_ack.title, TITLE_ACK);
            let trailing_ack = encode_block(6, TITLE_ACK, &[]).unwrap();
            pty_send_block_echo(&mut master, &trailing_ack);
            let _ = done_rx.recv();
        });

        let mut line = SerialKklLine::open_with_clock(
            &path,
            Duration::from_millis(800),
            SimClock::new(),
            true,
        )
        .expect("open serial KKL PTY line");
        let mut client = Kwp1281Client::new(&mut line, SafetyMode::RealReadOnly);
        let session = client.connect(ADDR_ENGINE).expect("echoed connect over PTY");
        assert_eq!(session.protocol_version, 1281);
        assert_eq!(session.address, ADDR_ENGINE);
        assert_eq!(session.ident_text(), ident);

        let ident_blocks = client.read_ident().expect("echoed read ident over PTY");
        let joined = ident_blocks
            .iter()
            .filter(|b| b.title == TITLE_ASCII_DATA)
            .map(|b| b.ascii_text())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(joined, ident);
        assert!(matches!(client.clear_fault_codes(), Err(Error::Blocked(_))));

        done_tx.send(()).unwrap();
        server.join().expect("KWP1281 echo PTY server thread");
    }

    #[cfg(unix)]
    #[test]
    fn serial_kkl_line_no_echo_corrupt_block_end_over_pty() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP1281 corrupt PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;
            pty_write_all(&mut master, &[SYNC, KEYWORD_LSB, KEYWORD_MSB]);
            let mut reply = [0u8; 1];
            pty_read_exact(&mut master, &mut reply);
            assert_eq!(reply[0], init_reply(KEYWORD_MSB));

            // No echo; send an ident block whose end byte is 0x04 instead of
            // 0x03 (checksum/terminator corruption).
            let mut block = encode_block(0, TITLE_ASCII_DATA, b"X").unwrap();
            *block.last_mut().unwrap() = 0x04;
            for (i, &byte) in block.iter().enumerate() {
                pty_write_all(&mut master, &[byte]);
                if i + 1 < block.len() {
                    let mut ack = [0u8; 1];
                    pty_read_exact(&mut master, &mut ack);
                    assert_eq!(ack[0], !byte);
                }
            }
            let _ = done_rx.recv();
        });

        let mut line = SerialKklLine::open_with_clock(
            &path,
            Duration::from_millis(800),
            SimClock::new(),
            false,
        )
        .expect("open serial KKL PTY line");
        let mut client = Kwp1281Client::new(&mut line, SafetyMode::Simulation);
        let err = client.connect(ADDR_ENGINE).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("end 0x03")),
            "expected corrupt block-end protocol error, got {err:?}"
        );

        done_tx.send(()).unwrap();
        server.join().expect("KWP1281 corrupt PTY server thread");
    }

    #[cfg(unix)]
    #[test]
    fn serial_kkl_line_never_strips_real_response_equal_to_written_byte() {
        use crate::kline_hal::SimClock;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping KWP1281 same-byte PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            _slave,
            path,
        } = pty;
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut master = master;

            // Phase 1: no echo; the actual response equals the written byte.
            let mut byte = [0u8; 1];
            pty_read_exact(&mut master, &mut byte);
            assert_eq!(byte[0], 0x75);
            pty_write_all(&mut master, &[0x75]);

            // Phase 2: echo + actual response are both 0x75; strip one only.
            pty_read_exact(&mut master, &mut byte);
            assert_eq!(byte[0], 0x75);
            pty_write_all(&mut master, &[0x75, 0x75]);
            let _ = done_rx.recv();
        });

        let mut line = SerialKklLine::open_with_clock(
            &path,
            Duration::from_millis(800),
            SimClock::new(),
            false,
        )
        .expect("open serial KKL PTY line");
        line.write_byte(0x75).unwrap();
        assert_eq!(line.read_byte().unwrap(), 0x75);
        line.write_byte(0x75).unwrap();
        assert_eq!(line.read_byte().unwrap(), 0x75);

        done_tx.send(()).unwrap();
        server.join().expect("KWP1281 same-byte PTY server thread");
    }
}
