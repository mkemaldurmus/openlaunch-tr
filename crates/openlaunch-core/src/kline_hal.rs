//! K-Line hardware initialization timing layer (ISO 14230 / KWP2000 fast
//! init and KWP1281 5-baud slow init).
//!
//! This module is intentionally independent of wall-clock sleeps for its
//! core logic: every wait goes through the injectable [`KLineClock`] trait
//! and every line operation goes through [`KLineLine`], so unit tests use a
//! deterministic simulated clock and recording mock line. [`SystemClock`]
//! and [`SerialKLine`] are provided for running against a real serial port.
//!
//! * **Fast init (KWP2000 / ISO 14230)**: hold the K-Line low for 25 ms
//!   (TiniL), release it high for 25 ms (TiniH), then send the
//!   `StartCommunication` request (`0x81` payload, ISO 14230; positive
//!   response `0xC1 kb1 kb2`) and read/validate the ECU response. Measured low/high
//!   durations are checked against 25 ms ± 1 ms.
//! * **5-baud slow init (KWP1281)**: send the ECU address at 5 baud
//!   (200 ms per bit, 9 bits: start `0` + 7 data bits LSB-first + stop `1`,
//!   1800 ms total), then read the `0x55` sync byte, the two keyword bytes
//!   and reply with the complement of the keyword MSB (`0x01 0x8A` →
//!   tester reply `0x75`, protocol version `1281`), matching
//!   [`crate::kwp1281`].
//!
//! **`vehicle_verified: false`**: this is a software timing layer validated
//! only against simulated clocks/lines (not a real KKL adapter or ECU). Real
//! serial break/baud timing jitter and vehicle ECU behaviour still require
//! bench verification.

use crate::transport::{Error, Result};
use std::cell::Cell;
use std::io::{Read, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Hardware verification status of this layer (see module docs).
pub const VEHICLE_VERIFIED: bool = false;

/// K-Line diagnostic communication baud rate (ISO 9141 / ISO 14230 / KWP1281).
pub const KLINE_BAUD_RATE: u32 = crate::serial::KLINE_BAUD_RATE;

/// Byte/bit-level K-Line operations needed by the init timing layer.
///
/// `set_break(true)` drives the K-Line low (break asserted); `set_break(false)`
/// releases the line high (idle/mark). `write_byte`/`read_byte` exchange bytes
/// at the normal K-Line baud rate (`10400`).
pub trait KLineLine {
    fn set_break(&mut self, on: bool) -> Result<()>;
    fn write_byte(&mut self, byte: u8) -> Result<()>;
    fn read_byte(&mut self) -> Result<u8>;

    /// Write a byte sequence in order (default: one [`KLineLine::write_byte`]
    /// call per byte).
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        for &byte in bytes {
            self.write_byte(byte)?;
        }
        Ok(())
    }
}

/// Injectable monotonic clock used for init timing.
///
/// Pure timing helpers use [`Duration`] directly; this trait only abstracts
/// "wait for this duration" and "read current time" so tests never sleep.
pub trait KLineClock {
    fn now(&self) -> Duration;
    fn sleep(&mut self, duration: Duration);
}

/// Real wall clock backed by `std::time::Instant` and `std::thread::sleep`.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl KLineClock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

/// Deterministic simulated clock (`Rc<Cell<Duration>>`) for tests. Clones
/// share the same time state, so a mock line and the init function can observe
/// the same simulated timeline.
#[derive(Clone, Debug)]
pub struct SimClock {
    now: Rc<Cell<Duration>>,
}

impl SimClock {
    pub fn new() -> Self {
        Self {
            now: Rc::new(Cell::new(Duration::ZERO)),
        }
    }

    pub fn now(&self) -> Duration {
        self.now.get()
    }

    pub fn advance(&mut self, duration: Duration) {
        self.now.set(self.now.get() + duration);
    }
}

impl Default for SimClock {
    fn default() -> Self {
        Self::new()
    }
}

impl KLineClock for SimClock {
    fn now(&self) -> Duration {
        self.now.get()
    }

    fn sleep(&mut self, duration: Duration) {
        self.advance(duration);
    }
}

fn elapsed_since(now: Duration, since: Duration) -> Duration {
    now.checked_sub(since).unwrap_or(Duration::ZERO)
}

fn duration_within(actual: Duration, expected: Duration, tolerance: Duration) -> bool {
    actual.abs_diff(expected) <= tolerance
}

// ---------------------------------------------------------------------------
// KWP2000 / ISO 14230 fast init (25 ms low + 25 ms high + StartCommunication)
// ---------------------------------------------------------------------------

/// TiniL: K-Line low (W5) time for ISO 14230 fast initialization.
pub const KWP2000_FAST_INIT_LOW: Duration = Duration::from_millis(25);
/// TiniH: K-Line high time after releasing W5 before StartCommunication.
pub const KWP2000_FAST_INIT_HIGH: Duration = Duration::from_millis(25);
/// Allowed deviation for measured fast-init phases (±1 ms around 25 ms).
pub const KWP2000_FAST_INIT_TOLERANCE: Duration = Duration::from_millis(1);
/// StartCommunication request payload used by [`crate::kwp`]: `0x81`
/// (ISO 14230-3).
pub const KWP2000_START_COMMUNICATION: [u8; 1] = [0x81];
/// Positive response service id expected from the ECU (StartCommunication):
/// `0xC1` (positive response to `0x81`, with keyword bytes following).
pub const KWP2000_START_COMMUNICATION_POSITIVE: u8 = 0xC1;
/// Tester logical address used in the request frame.
pub const KWP2000_TESTER_ADDRESS: u8 = crate::kwp::TESTER_ADDRESS;
/// Default ECU logical address used in the request frame.
pub const KWP2000_ECU_ADDRESS: u8 = crate::kwp::DEFAULT_ECU_ADDRESS;

/// Requested fast-init phase durations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FastInitTiming {
    /// TiniL: time to hold the K-Line low.
    pub low: Duration,
    /// TiniH: time to hold the K-Line high before sending the request.
    pub high: Duration,
}

impl Default for FastInitTiming {
    fn default() -> Self {
        Self {
            low: KWP2000_FAST_INIT_LOW,
            high: KWP2000_FAST_INIT_HIGH,
        }
    }
}

impl FastInitTiming {
    /// Whether both phases are within the ISO 14230 25 ms ± 1 ms window.
    pub fn is_within_tolerance(&self) -> bool {
        duration_within(self.low, KWP2000_FAST_INIT_LOW, KWP2000_FAST_INIT_TOLERANCE)
            && duration_within(self.high, KWP2000_FAST_INIT_HIGH, KWP2000_FAST_INIT_TOLERANCE)
    }
}

/// Validate measured/requested fast-init timing against 25 ms ± 1 ms per
/// phase.
pub fn validate_fast_init_timing(timing: FastInitTiming) -> Result<()> {
    if timing.is_within_tolerance() {
        return Ok(());
    }
    Err(Error::Protocol(format!(
        "KWP2000 fast-init timing out of spec: low {} ms, high {} ms (expected {}±{} ms each)",
        timing.low.as_millis(),
        timing.high.as_millis(),
        KWP2000_FAST_INIT_LOW.as_millis(),
        KWP2000_FAST_INIT_TOLERANCE.as_millis()
    )))
}

/// Configuration for [`fast_init_with_config`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FastInitConfig {
    pub timing: FastInitTiming,
    pub ecu_address: u8,
    pub tester_address: u8,
    /// When `true` (default), measured timing outside 25 ms ± 1 ms fails with
    /// a protocol error before the StartCommunication request is sent. Real
    /// OS-slept clocks may prefer `false` and inspect `timing_ok` instead,
    /// because OS scheduling jitter cannot guarantee ±1 ms.
    pub strict_timing: bool,
}

impl Default for FastInitConfig {
    fn default() -> Self {
        Self {
            timing: FastInitTiming::default(),
            ecu_address: KWP2000_ECU_ADDRESS,
            tester_address: KWP2000_TESTER_ADDRESS,
            strict_timing: true,
        }
    }
}

/// Result of a successful fast-init sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FastInitOutcome {
    /// Complete StartCommunication frame written to the line.
    pub request: Vec<u8>,
    /// Complete response frame read from the ECU.
    pub response: Vec<u8>,
    /// Keyword bytes from the StartCommunication positive response.
    pub session: crate::kwp::KwpSession,
    /// Measured low/high phase durations.
    pub measured_timing: FastInitTiming,
    /// Whether [`FastInitOutcome::measured_timing`] is within 25 ms ± 1 ms.
    pub timing_ok: bool,
}

/// Build the KWP2000 StartCommunication request frame used by fast init.
pub fn build_fast_init_request(ecu_address: u8, tester_address: u8) -> Result<Vec<u8>> {
    crate::kwp::encode_kwp_frame(
        ecu_address,
        tester_address,
        &KWP2000_START_COMMUNICATION,
    )
}

/// Read one complete KWP2000 frame (`[Fmt][Len?][Target][Source][payload][checksum]`)
/// from a byte-level K-Line. The returned bytes are the wire frame suitable
/// for [`crate::kwp::decode_kwp_frame`].
pub fn read_kwp_frame<L: KLineLine>(line: &mut L) -> Result<Vec<u8>> {
    let fmt = line.read_byte()?;
    if fmt & 0xC0 != 0x80 {
        return Err(Error::Protocol(format!(
            "KWP fast-init response has unsupported format byte 0x{fmt:02X}"
        )));
    }
    let mut frame = vec![fmt];
    let payload_len = if fmt & 0x3F == 0 {
        let len = line.read_byte()?;
        frame.push(len);
        len as usize
    } else {
        (fmt & 0x3F) as usize
    };
    // Target address + source address + payload + checksum.
    for _ in 0..(2 + payload_len + 1) {
        frame.push(line.read_byte()?);
    }
    Ok(frame)
}

/// Run KWP2000 fast init with the default configuration: drive K-Line low
/// 25 ms, high 25 ms, send StartCommunication, read and validate the response.
pub fn fast_init<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
) -> Result<FastInitOutcome> {
    fast_init_with_config(line, clock, &FastInitConfig::default())
}

/// Perform only the KWP2000 fast-init pulse: hold the K-Line low for
/// `config.timing.low` (25 ms), release it high for `config.timing.high`
/// (25 ms), and validate the measured phases (when `config.strict_timing` is
/// set). No StartCommunication frame is written or read; callers that need
/// the full handshake use [`fast_init_with_config`], while a serial link that
/// sends StartCommunication itself (e.g. `SerialKwpLink`) uses this helper.
pub fn fast_init_pulse<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    config: &FastInitConfig,
) -> Result<FastInitTiming> {
    let low_start = clock.now();
    line.set_break(true)?;
    clock.sleep(config.timing.low);
    let low_measured = elapsed_since(clock.now(), low_start);
    line.set_break(false)?;
    let high_start = clock.now();
    clock.sleep(config.timing.high);
    let high_measured = elapsed_since(clock.now(), high_start);

    let measured_timing = FastInitTiming {
        low: low_measured,
        high: high_measured,
    };
    if config.strict_timing {
        validate_fast_init_timing(measured_timing)?;
    }
    Ok(measured_timing)
}

/// Run KWP2000 fast init with an explicit configuration.
///
/// Timing is measured through `clock`; with `strict_timing` enabled an
/// out-of-spec measurement aborts before any request byte is written.
pub fn fast_init_with_config<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    config: &FastInitConfig,
) -> Result<FastInitOutcome> {
    let request = build_fast_init_request(config.ecu_address, config.tester_address)?;
    let measured_timing = fast_init_pulse(line, clock, config)?;
    let timing_ok = measured_timing.is_within_tolerance();

    line.write_bytes(&request)?;
    let response = read_kwp_frame(line)?;
    let (target, source, payload) = crate::kwp::decode_kwp_frame(&response)?;
    if source != config.ecu_address || target != config.tester_address {
        return Err(Error::Protocol(format!(
            "KWP fast-init response addressed {source:02X}->{target:02X}, expected {:02X}->{:02X}",
            config.ecu_address, config.tester_address
        )));
    }
    if payload.first() == Some(&0x7F) {
        let nrc = payload.get(2).copied().unwrap_or(0);
        return Err(Error::Nrc {
            service: KWP2000_START_COMMUNICATION[0],
            code: nrc,
        });
    }
    if payload.len() < 3 || payload[0] != KWP2000_START_COMMUNICATION_POSITIVE {
        return Err(Error::Protocol(format!(
            "KWP fast-init: unexpected StartCommunication response payload {:02X?}",
            payload
        )));
    }
    let session = crate::kwp::KwpSession {
        kb1: payload[1],
        kb2: payload[2],
    };
    Ok(FastInitOutcome {
        request,
        response,
        session,
        measured_timing,
        timing_ok,
    })
}

// ---------------------------------------------------------------------------
// KWP1281 5-baud slow init (200 ms/bit address, 0x55 sync, keywords, reply)
// ---------------------------------------------------------------------------

/// KWP1281 5-baud wake-up bit rate.
pub const KWP1281_SLOW_INIT_BAUD: u32 = 5;
/// One 5-baud bit lasts 200 ms.
pub const KWP1281_SLOW_INIT_BIT_TIME: Duration = Duration::from_millis(200);
/// Allowed deviation for measured 5-baud bit duration (200 ms ± 10 ms).
pub const KWP1281_SLOW_INIT_BIT_TOLERANCE: Duration = Duration::from_millis(10);
/// Data bits in the 5-baud wake-up address (7-bit ECU address, LSB first).
pub const KWP1281_SLOW_INIT_DATA_BITS: usize = 7;
/// Total bits on the wire per 5-baud address: start + 7 data + stop.
pub const KWP1281_SLOW_INIT_BITS: usize = KWP1281_SLOW_INIT_DATA_BITS + 2;
/// Total wire time for the 5-baud address (`9 × 200 ms = 1800 ms`).
pub const KWP1281_SLOW_INIT_TIME: Duration = Duration::from_millis(1800);
/// Synchronization byte expected from a KWP1281 ECU after 5-baud init.
pub const KWP1281_SYNC: u8 = crate::kwp1281::SYNC;
/// Expected low keyword byte of a KWP1281 ECU (`0x01`).
pub const KWP1281_KEYWORD_LSB: u8 = crate::kwp1281::KEYWORD_LSB;
/// Expected high keyword byte of a KWP1281 ECU (`0x8A`).
pub const KWP1281_KEYWORD_MSB: u8 = crate::kwp1281::KEYWORD_MSB;
/// KWP1281 protocol version reported by keywords `0x01 0x8A`.
pub const KWP1281_VERSION: u16 = crate::kwp1281::KWP1281_VERSION;

/// One 5-baud wire bit: `high == false` drives the K-Line low (`set_break`
/// asserted); `high == true` releases it high (idle/mark).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlowInitBit {
    pub high: bool,
    pub duration: Duration,
}

/// Validate a 5-baud wake-up ECU address (7-bit, non-zero; matches
/// [`crate::kwp1281`]'s rejection of address `0x00`).
pub fn validate_kwp1281_address(address: u8) -> Result<()> {
    if address == 0 {
        return Err(Error::Protocol(
            "KWP1281 slow init: invalid ECU address 0x00".into(),
        ));
    }
    if address > 0x7F {
        return Err(Error::Protocol(format!(
            "KWP1281 slow init: ECU address 0x{address:02X} does not fit the 7-bit 5-baud address field"
        )));
    }
    Ok(())
}

/// Pure wire-bit levels for a 5-baud wake-up byte: start bit `0` (low),
/// 7 data bits LSB-first, stop bit `1` (high). `true` means line high.
pub fn slow_init_address_bits(address: u8) -> Result<[bool; KWP1281_SLOW_INIT_BITS]> {
    validate_kwp1281_address(address)?;
    let mut bits = [false; KWP1281_SLOW_INIT_BITS];
    // bits[0] is the start bit (low = false).
    for (i, bit) in bits
        .iter_mut()
        .skip(1)
        .take(KWP1281_SLOW_INIT_DATA_BITS)
        .enumerate()
    {
        *bit = ((address >> i) & 1) != 0;
    }
    // Stop bit is high (mark = true).
    bits[KWP1281_SLOW_INIT_BITS - 1] = true;
    Ok(bits)
}

/// Pure 5-baud timing plan for an ECU address (9 bits × 200 ms).
pub fn slow_init_plan(address: u8) -> Result<[SlowInitBit; KWP1281_SLOW_INIT_BITS]> {
    let levels = slow_init_address_bits(address)?;
    Ok(levels.map(|high| SlowInitBit {
        high,
        duration: KWP1281_SLOW_INIT_BIT_TIME,
    }))
}

/// Validate one measured 5-baud bit duration (200 ms ± 10 ms).
pub fn validate_slow_init_bit_timing(timing: Duration) -> bool {
    duration_within(
        timing,
        KWP1281_SLOW_INIT_BIT_TIME,
        KWP1281_SLOW_INIT_BIT_TOLERANCE,
    )
}

/// Validate a complete 5-baud address transmission (9 bits, each within
/// 200 ms ± 10 ms).
pub fn validate_slow_init_bit_timings(timings: &[Duration]) -> bool {
    timings.len() == KWP1281_SLOW_INIT_BITS
        && timings.iter().all(|t| validate_slow_init_bit_timing(*t))
}

/// Configuration for [`slow_init_with_config`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlowInitConfig {
    /// When `true` (default), measured out-of-spec bit timing fails with a
    /// protocol error before reading the sync byte.
    pub strict_timing: bool,
}

impl Default for SlowInitConfig {
    fn default() -> Self {
        Self { strict_timing: true }
    }
}

/// Result of a successful KWP1281 5-baud slow-init handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlowInitOutcome {
    pub address: u8,
    /// Synchronization byte returned by the ECU (`0x55`).
    pub sync: u8,
    pub keyword_lsb: u8,
    pub keyword_msb: u8,
    /// Protocol version derived from the keyword bytes (`1281` for `0x01 0x8A`).
    pub protocol_version: u16,
    /// Byte sent to the ECU (complement of the keyword MSB, `0x75` for `0x8A`).
    pub tester_reply: u8,
    /// Measured duration of each of the 9 address wire bits.
    pub bit_timings: [Duration; KWP1281_SLOW_INIT_BITS],
    /// Whether every measured bit duration is within 200 ms ± 10 ms.
    pub timing_ok: bool,
}

fn send_slow_init_address<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    address: u8,
) -> Result<[Duration; KWP1281_SLOW_INIT_BITS]> {
    let levels = slow_init_address_bits(address)?;
    let mut measured = [Duration::ZERO; KWP1281_SLOW_INIT_BITS];
    for (i, high) in levels.into_iter().enumerate() {
        // Break asserted = line low (bit 0); released = line high (bit 1).
        line.set_break(!high)?;
        let start = clock.now();
        clock.sleep(KWP1281_SLOW_INIT_BIT_TIME);
        measured[i] = elapsed_since(clock.now(), start);
    }
    Ok(measured)
}

/// Drive only the 5-baud wake-up address (start bit `0`, 7 address bits
/// LSB-first, stop bit `1`; 9 × 200 ms) and return the measured duration of
/// each wire bit.
///
/// Validates the 7-bit nonzero address and, when `config.strict_timing` is
/// set, rejects measured bit timings outside 200 ms ± 10 ms. This helper does
/// **not** read the sync byte, read the keyword bytes, or write the tester
/// reply; the caller performs that handshake (e.g.
/// [`crate::kwp1281::Kwp1281Client::connect`]) via
/// [`KLineLine::read_byte`]/[`KLineLine::write_byte`].
pub fn slow_init_address<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    address: u8,
    config: &SlowInitConfig,
) -> Result<[Duration; KWP1281_SLOW_INIT_BITS]> {
    validate_kwp1281_address(address)?;
    let bit_timings = send_slow_init_address(line, clock, address)?;
    if config.strict_timing && !validate_slow_init_bit_timings(&bit_timings) {
        let bad_index = bit_timings
            .iter()
            .position(|t| !validate_slow_init_bit_timing(*t))
            .unwrap_or(0);
        return Err(Error::Protocol(format!(
            "KWP1281 slow-init bit {bad_index} timing {} ms outside {}±{} ms",
            bit_timings[bad_index].as_millis(),
            KWP1281_SLOW_INIT_BIT_TIME.as_millis(),
            KWP1281_SLOW_INIT_BIT_TOLERANCE.as_millis()
        )));
    }
    Ok(bit_timings)
}

/// Run KWP1281 5-baud slow init with the default (strict timing) config.
pub fn slow_init<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    address: u8,
) -> Result<SlowInitOutcome> {
    slow_init_with_config(line, clock, address, &SlowInitConfig::default())
}

/// Drive the 5-baud address, read sync `0x55` + keyword bytes, and send the
/// complement reply (`!keyword_msb`).
///
/// For the classic VAG KWP1281 case (`address 0x01`, keywords `0x01 0x8A`)
/// the reply is `0x75` and the derived protocol version is `1281`.
pub fn slow_init_with_config<L: KLineLine, C: KLineClock>(
    line: &mut L,
    clock: &mut C,
    address: u8,
    config: &SlowInitConfig,
) -> Result<SlowInitOutcome> {
    let bit_timings = slow_init_address(line, clock, address, config)?;
    let timing_ok = validate_slow_init_bit_timings(&bit_timings);

    let sync = line.read_byte()?;
    if sync != KWP1281_SYNC {
        return Err(Error::Protocol(format!(
            "KWP1281 slow-init: expected sync 0x{KWP1281_SYNC:02X}, got 0x{sync:02X}"
        )));
    }
    let keyword_lsb = line.read_byte()?;
    let keyword_msb = line.read_byte()?;
    let protocol_version = crate::kwp1281::protocol_version(keyword_lsb, keyword_msb);
    let tester_reply = crate::kwp1281::init_reply(keyword_msb);
    line.write_byte(tester_reply)?;

    Ok(SlowInitOutcome {
        address,
        sync,
        keyword_lsb,
        keyword_msb,
        protocol_version,
        tester_reply,
        bit_timings,
        timing_ok,
    })
}

// ---------------------------------------------------------------------------
// Real serial-port adapter
// ---------------------------------------------------------------------------

/// [`KLineLine`] adapter over [`crate::serial::SerialPort`].
///
/// Reads return [`Error::Timeout`] when the serial port's I/O timeout expires.
/// 5-baud bit timing/break control on a real adapter still depends on driver
/// timing and is not hardware-verified (`vehicle_verified: false`).
pub struct SerialKLine {
    port: crate::serial::SerialPort,
}

impl SerialKLine {
    /// Open `path` at `baud` with the given I/O timeout.
    pub fn open(path: &str, baud: u32, timeout: Duration) -> Result<Self> {
        let port = crate::serial::SerialPort::open_with_timeout(path, baud, timeout)?;
        Ok(Self { port })
    }

    /// Open `path` at the standard K-Line rate (`10400` baud).
    pub fn open_kline(path: &str, timeout: Duration) -> Result<Self> {
        Self::open(path, KLINE_BAUD_RATE, timeout)
    }

    pub fn port(&self) -> &crate::serial::SerialPort {
        &self.port
    }

    pub fn port_mut(&mut self) -> &mut crate::serial::SerialPort {
        &mut self.port
    }

    pub fn into_inner(self) -> crate::serial::SerialPort {
        self.port
    }
}

impl KLineLine for SerialKLine {
    fn set_break(&mut self, on: bool) -> Result<()> {
        if on {
            self.port.set_break()
        } else {
            self.port.clear_break()
        }
    }

    fn write_byte(&mut self, byte: u8) -> Result<()> {
        self.port
            .write_all(&[byte])
            .map_err(|e| Error::Io(format!("K-line write: {e}")))?;
        self.port
            .flush()
            .map_err(|e| Error::Io(format!("K-line flush: {e}")))
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        self.port
            .write_all(bytes)
            .map_err(|e| Error::Io(format!("K-line write: {e}")))?;
        self.port
            .flush()
            .map_err(|e| Error::Io(format!("K-line flush: {e}")))
    }

    fn read_byte(&mut self) -> Result<u8> {
        let mut buf = [0u8; 1];
        loop {
            match self.port.read(&mut buf) {
                Ok(1) => return Ok(buf[0]),
                Ok(_) => return Err(Error::Timeout),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    return Err(Error::Timeout);
                }
                Err(e) => return Err(Error::Io(format!("K-line read: {e}"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kwp;
    use crate::kwp1281;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::cell::RefCell;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Event {
        SetBreak(bool),
        Write(u8),
        Read,
    }

    type EventLog = Rc<RefCell<Vec<(Duration, Event)>>>;

    struct MockLine {
        clock: SimClock,
        events: EventLog,
        rx: VecDeque<u8>,
    }

    impl MockLine {
        fn new(clock: SimClock) -> Self {
            Self {
                clock,
                events: Rc::new(RefCell::new(Vec::new())),
                rx: VecDeque::new(),
            }
        }

        fn with_rx(clock: SimClock, rx: &[u8]) -> Self {
            Self {
                clock,
                events: Rc::new(RefCell::new(Vec::new())),
                rx: rx.iter().copied().collect(),
            }
        }

        fn events(&self) -> Vec<(Duration, Event)> {
            self.events.borrow().clone()
        }
    }

    impl KLineLine for MockLine {
        fn set_break(&mut self, on: bool) -> Result<()> {
            let now = self.clock.now();
            self.events.borrow_mut().push((now, Event::SetBreak(on)));
            Ok(())
        }

        fn write_byte(&mut self, byte: u8) -> Result<()> {
            let now = self.clock.now();
            self.events.borrow_mut().push((now, Event::Write(byte)));
            Ok(())
        }

        fn read_byte(&mut self) -> Result<u8> {
            let now = self.clock.now();
            self.events.borrow_mut().push((now, Event::Read));
            self.rx.pop_front().ok_or(Error::Timeout)
        }
    }

    /// Clock whose sleeps last a fixed (wrong) duration, used to exercise
    /// timing validation without real sleeping.
    struct DriftClock {
        now: Duration,
        step: Duration,
    }

    impl KLineClock for DriftClock {
        fn now(&self) -> Duration {
            self.now
        }

        fn sleep(&mut self, _duration: Duration) {
            self.now += self.step;
        }
    }

    fn kwp_response(payload: &[u8]) -> Vec<u8> {
        kwp::encode_kwp_frame(kwp::TESTER_ADDRESS, kwp::DEFAULT_ECU_ADDRESS, payload)
            .expect("encode KWP response")
    }

    #[test]
    fn fast_init_pulse_only_drives_25ms_low_high_without_io() {
        let mut clock = SimClock::new();
        let mut line = MockLine::new(clock.clone());

        let timing =
            fast_init_pulse(&mut line, &mut clock, &FastInitConfig::default()).expect("pulse");
        assert_eq!(timing, FastInitTiming::default());
        assert!(timing.is_within_tolerance());
        assert_eq!(clock.now(), Duration::from_millis(50));

        let events = line.events();
        assert_eq!(
            events,
            vec![
                (Duration::ZERO, Event::SetBreak(true)),
                (Duration::from_millis(25), Event::SetBreak(false)),
            ]
        );
        assert!(events.iter().all(|(_, e)| matches!(e, Event::SetBreak(_))));
        assert!(!events
            .iter()
            .any(|(_, e)| matches!(e, Event::Read | Event::Write(_))));
    }

    #[test]
    fn slow_init_address_only_drives_9_bits_without_handshake_io() {
        let mut clock = SimClock::new();
        let mut line = MockLine::new(clock.clone());

        let timings = slow_init_address(
            &mut line,
            &mut clock,
            kwp1281::ADDR_ENGINE,
            &SlowInitConfig::default(),
        )
        .expect("slow init address");
        assert_eq!(
            timings,
            [Duration::from_millis(200); KWP1281_SLOW_INIT_BITS]
        );
        assert!(validate_slow_init_bit_timings(&timings));
        assert_eq!(clock.now(), KWP1281_SLOW_INIT_TIME);

        let events = line.events();
        assert_eq!(events.len(), KWP1281_SLOW_INIT_BITS);
        let break_events: Vec<(Duration, bool)> = events
            .iter()
            .filter_map(|(t, e)| match e {
                Event::SetBreak(on) => Some((*t, *on)),
                _ => None,
            })
            .collect();
        assert_eq!(
            break_events,
            vec![
                (Duration::ZERO, true),
                (Duration::from_millis(200), false),
                (Duration::from_millis(400), true),
                (Duration::from_millis(600), true),
                (Duration::from_millis(800), true),
                (Duration::from_millis(1000), true),
                (Duration::from_millis(1200), true),
                (Duration::from_millis(1400), true),
                (Duration::from_millis(1600), false),
            ]
        );
        assert!(!events
            .iter()
            .any(|(_, e)| matches!(e, Event::Read | Event::Write(_))));

        // Strict mode rejects a drifting clock after driving the address
        // bits, without touching sync/keyword reads.
        let mut line = MockLine::new(SimClock::new());
        let mut drift = DriftClock {
            now: Duration::ZERO,
            step: Duration::from_millis(100),
        };
        let err =
            slow_init_address(&mut line, &mut drift, 0x01, &SlowInitConfig::default()).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("timing")),
            "unexpected error: {err:?}"
        );
        assert!(line
            .events()
            .iter()
            .all(|(_, e)| matches!(e, Event::SetBreak(_))));

        // Non-strict mode returns the measured (out-of-spec) timings.
        let mut line = MockLine::new(SimClock::new());
        let mut drift = DriftClock {
            now: Duration::ZERO,
            step: Duration::from_millis(100),
        };
        let timings = slow_init_address(
            &mut line,
            &mut drift,
            0x01,
            &SlowInitConfig {
                strict_timing: false,
            },
        )
        .unwrap();
        assert_eq!(
            timings,
            [Duration::from_millis(100); KWP1281_SLOW_INIT_BITS]
        );
        assert!(!validate_slow_init_bit_timings(&timings));
    }

    #[test]
    fn fast_init_drives_25ms_low_25ms_high_then_start_communication() {
        let mut clock = SimClock::new();
        let response = kwp_response(&[0xC1, 0x04, 0x86]);
        let mut line = MockLine::with_rx(clock.clone(), &response);

        let outcome = fast_init(&mut line, &mut clock).expect("fast init");
        let expected_request =
            kwp::encode_kwp_frame(kwp::DEFAULT_ECU_ADDRESS, kwp::TESTER_ADDRESS, &[0x81])
                .unwrap();

        assert_eq!(
            expected_request,
            vec![0x81, 0x33, 0xF1, 0x81, 0x26]
        );
        assert_eq!(outcome.request, expected_request);
        assert_eq!(outcome.request, build_fast_init_request(0x33, 0xF1).unwrap());
        assert_eq!(outcome.response, response);
        assert_eq!(outcome.session, kwp::KwpSession { kb1: 0x04, kb2: 0x86 });
        assert_eq!(
            outcome.measured_timing,
            FastInitTiming {
                low: Duration::from_millis(25),
                high: Duration::from_millis(25),
            }
        );
        assert!(outcome.timing_ok);
        assert_eq!(clock.now(), Duration::from_millis(50));

        let events = line.events();
        assert_eq!(events[0], (Duration::ZERO, Event::SetBreak(true)));
        assert_eq!(
            events[1],
            (Duration::from_millis(25), Event::SetBreak(false))
        );
        assert_eq!(
            events[2],
            (
                Duration::from_millis(50),
                Event::Write(expected_request[0])
            )
        );
        let writes: Vec<(Duration, u8)> = events
            .iter()
            .filter_map(|(t, e)| match e {
                Event::Write(b) => Some((*t, *b)),
                _ => None,
            })
            .collect();
        let expected_writes: Vec<(Duration, u8)> = expected_request
            .iter()
            .map(|b| (Duration::from_millis(50), *b))
            .collect();
        assert_eq!(writes, expected_writes);
        let reads = events.iter().filter(|(_, e)| *e == Event::Read).count();
        assert_eq!(reads, response.len());
    }

    #[test]
    fn fast_init_timing_validation_and_strict_failure() {
        assert!(validate_fast_init_timing(FastInitTiming::default()).is_ok());
        assert!(validate_fast_init_timing(FastInitTiming {
            low: Duration::from_millis(24),
            high: Duration::from_millis(26),
        })
        .is_ok());
        assert!(validate_fast_init_timing(FastInitTiming {
            low: Duration::from_millis(23),
            high: Duration::from_millis(25),
        })
        .is_err());
        assert!(validate_fast_init_timing(FastInitTiming {
            low: Duration::from_millis(25),
            high: Duration::from_millis(27),
        })
        .is_err());

        let mut line = MockLine::new(SimClock::new());
        let mut clock = SimClock::new();
        let strict_bad = FastInitConfig {
            timing: FastInitTiming {
                low: Duration::from_millis(20),
                high: Duration::from_millis(25),
            },
            ..FastInitConfig::default()
        };
        let err = fast_init_with_config(&mut line, &mut clock, &strict_bad).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("fast-init timing")),
            "unexpected error: {err:?}"
        );
        assert!(line
            .events()
            .iter()
            .all(|(_, e)| matches!(e, Event::SetBreak(_))));

        // Non-strict mode still reports the measured mismatch but proceeds.
        let response = kwp_response(&[0xC1, 0x01, 0x8A]);
        let mut line = MockLine::with_rx(SimClock::new(), &response);
        let mut clock = SimClock::new();
        let lenient = FastInitConfig {
            timing: FastInitTiming {
                low: Duration::from_millis(5),
                high: Duration::from_millis(5),
            },
            strict_timing: false,
            ..FastInitConfig::default()
        };
        let outcome = fast_init_with_config(&mut line, &mut clock, &lenient).unwrap();
        assert!(!outcome.timing_ok);
        assert_eq!(outcome.session, kwp::KwpSession { kb1: 0x01, kb2: 0x8A });
    }

    #[test]
    fn fast_init_timeout_and_protocol_errors() {
        let mut clock = SimClock::new();
        let mut line = MockLine::new(clock.clone());
        let err = fast_init(&mut line, &mut clock).unwrap_err();
        assert_eq!(err, Error::Timeout);

        // Wrong response address is rejected.
        let mut clock = SimClock::new();
        let wrong_addr =
            kwp::encode_kwp_frame(kwp::TESTER_ADDRESS, 0x10, &[0xC1, 0x01, 0x8A]).unwrap();
        let mut line = MockLine::with_rx(clock.clone(), &wrong_addr);
        let err = fast_init(&mut line, &mut clock).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("addressed")),
            "unexpected error: {err:?}"
        );

        // Negative response exposes the NRC.
        let mut clock = SimClock::new();
        let negative = kwp_response(&[0x7F, 0x81, 0x11]);
        let mut line = MockLine::with_rx(clock.clone(), &negative);
        let err = fast_init(&mut line, &mut clock).unwrap_err();
        assert_eq!(err, Error::Nrc { service: 0x81, code: 0x11 });
    }

    #[test]
    fn slow_init_plan_matches_7bit_lsb_first_5baud_wire_format() {
        let levels = slow_init_address_bits(kwp1281::ADDR_ENGINE).unwrap();
        assert_eq!(
            levels,
            [false, true, false, false, false, false, false, false, true]
        );
        let plan = slow_init_plan(kwp1281::ADDR_ENGINE).unwrap();
        assert!(plan
            .iter()
            .all(|b| b.duration == KWP1281_SLOW_INIT_BIT_TIME));
        assert!(!plan[0].high); // start bit 0 (low)
        assert!(plan[8].high); // stop bit 1 (high)
        assert_eq!(KWP1281_SLOW_INIT_TIME, Duration::from_millis(1800));
        assert_eq!(KWP1281_SLOW_INIT_BITS, 9);
        assert_eq!(KWP1281_SLOW_INIT_BAUD, 5);

        // 0x46 = 0b1000110 -> LSB-first data bits 0,1,1,0,0,0,1.
        let plan = slow_init_plan(kwp1281::ADDR_COMFORT).unwrap();
        let highs: Vec<bool> = plan.iter().map(|b| b.high).collect();
        assert_eq!(
            highs,
            vec![false, false, true, true, false, false, false, true, true]
        );
        assert_eq!(
            slow_init_plan(kwp1281::ADDR_COMFORT).unwrap()[0].duration,
            Duration::from_millis(200)
        );

        assert!(matches!(
            validate_kwp1281_address(0),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            validate_kwp1281_address(0x80),
            Err(Error::Protocol(_))
        ));
        assert!(slow_init_address_bits(0).is_err());
        assert!(slow_init_plan(0x80).is_err());
    }

    #[test]
    fn slow_init_engine_address_1_8a_yields_075_and_version_1281() {
        let mut clock = SimClock::new();
        let mut line = MockLine::with_rx(
            clock.clone(),
            &[
                kwp1281::SYNC,
                kwp1281::KEYWORD_LSB,
                kwp1281::KEYWORD_MSB,
            ],
        );

        let outcome =
            slow_init(&mut line, &mut clock, kwp1281::ADDR_ENGINE).expect("slow init");
        assert_eq!(outcome.address, 0x01);
        assert_eq!(outcome.sync, 0x55);
        assert_eq!(outcome.keyword_lsb, 0x01);
        assert_eq!(outcome.keyword_msb, 0x8A);
        assert_eq!(outcome.protocol_version, 1281);
        assert_eq!(outcome.protocol_version, kwp1281::KWP1281_VERSION);
        assert_eq!(outcome.tester_reply, 0x75);
        assert_eq!(outcome.tester_reply, kwp1281::init_reply(0x8A));
        assert!(outcome.timing_ok);
        assert_eq!(
            outcome.bit_timings,
            [Duration::from_millis(200); KWP1281_SLOW_INIT_BITS]
        );
        assert_eq!(clock.now(), Duration::from_millis(1800));

        let events = line.events();
        let break_events: Vec<(Duration, bool)> = events
            .iter()
            .filter_map(|(t, e)| match e {
                Event::SetBreak(on) => Some((*t, *on)),
                _ => None,
            })
            .collect();
        assert_eq!(
            break_events,
            vec![
                (Duration::ZERO, true),
                (Duration::from_millis(200), false),
                (Duration::from_millis(400), true),
                (Duration::from_millis(600), true),
                (Duration::from_millis(800), true),
                (Duration::from_millis(1000), true),
                (Duration::from_millis(1200), true),
                (Duration::from_millis(1400), true),
                (Duration::from_millis(1600), false),
            ]
        );
        let writes: Vec<(Duration, u8)> = events
            .iter()
            .filter_map(|(t, e)| match e {
                Event::Write(b) => Some((*t, *b)),
                _ => None,
            })
            .collect();
        assert_eq!(writes, vec![(Duration::from_millis(1800), 0x75)]);
        let reads = events.iter().filter(|(_, e)| *e == Event::Read).count();
        assert_eq!(reads, 3);
    }

    #[test]
    fn slow_init_bit_timing_validation() {
        assert!(validate_slow_init_bit_timing(Duration::from_millis(200)));
        assert!(validate_slow_init_bit_timing(Duration::from_millis(190)));
        assert!(validate_slow_init_bit_timing(Duration::from_millis(210)));
        assert!(!validate_slow_init_bit_timing(Duration::from_millis(189)));
        assert!(!validate_slow_init_bit_timing(Duration::from_millis(211)));
        assert!(validate_slow_init_bit_timings(
            &[Duration::from_millis(200); KWP1281_SLOW_INIT_BITS]
        ));
        assert!(!validate_slow_init_bit_timings(
            &[Duration::from_millis(200); KWP1281_SLOW_INIT_BITS - 1]
        ));

        // A drifting clock fails strict timing before reading sync/keywords.
        let mut clock = DriftClock {
            now: Duration::ZERO,
            step: Duration::from_millis(100),
        };
        let mut line = MockLine::with_rx(
            SimClock::new(),
            &[
                kwp1281::SYNC,
                kwp1281::KEYWORD_LSB,
                kwp1281::KEYWORD_MSB,
            ],
        );
        let err = slow_init(&mut line, &mut clock, 0x01).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("timing")),
            "unexpected error: {err:?}"
        );
        assert!(line
            .events()
            .iter()
            .all(|(_, e)| matches!(e, Event::SetBreak(_))));

        // Non-strict mode proceeds and reports timing_ok = false.
        let lenient = SlowInitConfig {
            strict_timing: false,
        };
        let mut line = MockLine::with_rx(
            SimClock::new(),
            &[
                kwp1281::SYNC,
                kwp1281::KEYWORD_LSB,
                kwp1281::KEYWORD_MSB,
            ],
        );
        let outcome = slow_init_with_config(&mut line, &mut clock, 0x01, &lenient).unwrap();
        assert!(!outcome.timing_ok);
        assert_eq!(outcome.tester_reply, 0x75);
    }

    #[test]
    fn slow_init_wrong_sync_and_generic_complement() {
        let mut clock = SimClock::new();
        let mut line = MockLine::with_rx(clock.clone(), &[0xAA, 0x01, 0x8A]);
        let err = slow_init(&mut line, &mut clock, 0x01).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("expected sync 0x55")),
            "unexpected error: {err:?}"
        );
        assert!(line
            .events()
            .iter()
            .all(|(_, e)| !matches!(e, Event::Write(_))));

        let mut clock = SimClock::new();
        let mut line = MockLine::with_rx(clock.clone(), &[0x55, 0x01, 0x8B]);
        let outcome = slow_init(&mut line, &mut clock, 0x02).unwrap();
        assert_eq!(outcome.tester_reply, 0x74);
        assert_eq!(
            outcome.protocol_version,
            kwp1281::protocol_version(0x01, 0x8B)
        );
        assert_eq!(
            outcome.tester_reply,
            kwp1281::init_reply(0x8B)
        );
    }

    #[test]
    fn constants_match_source_protocol_modules() {
        assert_eq!(KLINE_BAUD_RATE, 10_400);
        assert_eq!(KWP2000_TESTER_ADDRESS, 0xF1);
        assert_eq!(KWP2000_ECU_ADDRESS, 0x33);
        assert_eq!(KWP1281_SYNC, 0x55);
        assert_eq!(KWP1281_KEYWORD_LSB, 0x01);
        assert_eq!(KWP1281_KEYWORD_MSB, 0x8A);
        assert_eq!(KWP1281_VERSION, 1281);
        assert_eq!(kwp1281::init_reply(KWP1281_KEYWORD_MSB), 0x75);
        const { assert!(!VEHICLE_VERIFIED) };
    }
}
