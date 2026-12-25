//! Volkswagen Transport Protocol 2.0 (TP2.0 / TP20) codec and deterministic
//! tester-side state machine.
//!
//! This module is a **read-only codec/test helper**, not a hardware driver or
//! a claim of vehicle compatibility. Every result remains software-only
//! (`VEHICLE_VERIFIED == false`); there is no actuator, flash, or arbitrary
//! write logic here. It implements only the transport framing needed to replay
//! and cross-check the local open reference vectors:
//!
//! * channel setup request/response (`0x200` broadcast, `0x200 + dest` reply,
//!   opcodes `0xC0` / `0xD0`, negotiated CAN IDs);
//! * channel parameter request/response (`0xA0` / `0xA1`, block size and
//!   `T1..T4` timing fields);
//! * data frames (`0x0..0x3` opcode nibble + 4-bit sequence) carrying a 2-byte
//!   big-endian length prefix followed by KWP2000 payload bytes, split across
//!   up to 7 payload bytes per classical CAN frame;
//! * ACK (`0xB1` ready / `0x91` not ready) and single-byte control frames
//!   (`0xA3` channel test, `0xA4` break, `0xA8` disconnect).
//!
//! References (both MIT licensed, local copies under read-only `data/`):
//!
//! * `KWP2000-CAN` — Copyright (c) 2025 Elias, MIT License
//!   (`data/test_tools/elm_kline_doip/KWP2000-CAN/`); its
//!   `tests/can/tp20/01_normal_flow/can_messages.csv` and
//!   `tests/can/tp20/02_disconnecttest/can_messages.csv` are copied verbatim
//!   as test fixtures with attribution in
//!   `tests/fixtures/tp20/NOTICE.md`.
//! * `pq-flasher/tp20.py` — Copyright (c) 2021 Willem Melching, MIT License
//!   (`data/test_tools/elm_kline_doip/pq-flasher/tp20.py`), used to
//!   cross-check setup/data-frame semantics; unlike that reference sender's
//!   255-byte guard, this codec accepts the full 16-bit wire length prefix.
//!
//! Protocol gaps are rejected with explicit [`Tp20Error`] values instead of
//! panicking. The tester state machine also supports deterministic,
//! clock-free timeout retries (`MNTC` setup/parameter retries, `MNT` ACK
//! retries), receiver-not-ready `RNR` (`0x9?`) `T_WAIT_MS` wait accounting
//! with the `MNTB` limit, and active channel-test keep-alive (`0xA3` every
//! `T_CT_AKTIV_MS`). Real CAN/hardware I/O and wall-clock sleeps remain out
//! of scope: callers supply elapsed milliseconds explicitly.

use std::collections::VecDeque;
use std::fmt;

/// Software-only module: never claim real-vehicle or hardware verification.
pub const VEHICLE_VERIFIED: bool = false;

/// TP2.0 channel setup request CAN ID (tester broadcast).
pub const CAN_ID_SETUP_REQUEST: u16 = 0x200;
/// TP2.0 setup response CAN ID base (`0x200 + destination address`).
pub const CAN_ID_SETUP_RESPONSE_BASE: u16 = 0x200;
/// Default CAN ID the destination ECU transmits on (tester receives here).
pub const DEFAULT_RX_ID: u16 = 0x300;
/// Default CAN ID the destination ECU receives on (tester transmits here).
pub const DEFAULT_TX_ID: u16 = 0x740;
/// Default logical destination address used by the reference vectors.
pub const DEFAULT_DEST: u8 = 0x01;
/// KWP2000 application type byte in the channel setup header.
pub const APP_TYPE_KWP: u8 = 0x01;

pub const OPCODE_SETUP_REQUEST: u8 = 0xC0;
pub const OPCODE_SETUP_POSITIVE_RESPONSE: u8 = 0xD0;
pub const OPCODE_SETUP_NEGATIVE_RESPONSE_MIN: u8 = 0xD6;
pub const OPCODE_SETUP_NEGATIVE_RESPONSE_MAX: u8 = 0xD8;

pub const OPCODE_PARAMETERS_REQUEST: u8 = 0xA0;
pub const OPCODE_PARAMETERS_RESPONSE: u8 = 0xA1;
pub const OPCODE_CHANNEL_TEST: u8 = 0xA3;
pub const OPCODE_BREAK: u8 = 0xA4;
pub const OPCODE_DISCONNECT: u8 = 0xA8;

pub const DATA_OP_WAIT_ACK_MORE: u8 = 0x0;
pub const DATA_OP_WAIT_ACK_LAST: u8 = 0x1;
pub const DATA_OP_NO_ACK_MORE: u8 = 0x2;
pub const DATA_OP_NO_ACK_LAST: u8 = 0x3;
pub const DATA_OP_ACK_NOT_READY: u8 = 0x9;
pub const DATA_OP_ACK_READY: u8 = 0xB;

/// Valid negotiated block-size range (TP2.0 block size is 1..=15 frames).
pub const BS_MIN: u8 = 1;
pub const BS_MAX: u8 = 15;
pub const DEFAULT_BLOCK_SIZE: u8 = 0x0F;
/// Maximum payload bytes after the opcode/sequence byte in one CAN frame.
pub const MAX_DATA_FRAME_PAYLOAD: usize = 7;
/// Maximum classical CAN data length.
pub const MAX_CAN_DATA_LEN: usize = 8;
/// 16-bit wire length prefix limits one KWP payload to 65535 bytes.
pub const MAX_MESSAGE_LEN: usize = u16::MAX as usize;

/// TP2.0 §5.1/§6 constants from the local `KWP2000-CAN` reference.
pub const T_WAIT_MS: u32 = 100;
pub const T_E_MS: u32 = 50;
pub const TN_MS: u32 = 50;
/// Maximum connection-setup repetitions (`RC_E > MNTC` closes; 11 attempts).
pub const MNTC: u32 = 10;
/// Maximum ACK-timeout retries (`RC_S > MNT` closes; 3rd timeout closes).
pub const MNT: u32 = 2;
/// Maximum channel-test timeouts before closing the channel.
pub const MNCT: u32 = 5;
/// Maximum RNR blocks (`BEC > MNTB` closes; 6th RNR closes).
pub const MNTB: u32 = 5;
/// Active channel-test keep-alive interval.
pub const T_CT_AKTIV_MS: u32 = 1000;
/// Passive channel-test timeout (`T_CT_AKTIV_MS + TN_MS`).
pub const T_CT_PASSIV_MS: u32 = 1050;

/// Explicit protocol/codec errors. No frame parser or session method panics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tp20Error {
    /// Structurally invalid frame (bad length, truncated header, bad value).
    Malformed(&'static str),
    /// First byte/opcode is not part of the supported TP2.0 framing.
    UnknownFrame { first_byte: u8, len: usize },
    /// Recognized opcode family but unsupported opcode value.
    UnknownOpcode(u8),
    /// A known opcode appeared where a different opcode was required.
    UnexpectedOpcode { expected: u8, actual: u8 },
    /// Setup negative response (`0xD6..=0xD8`).
    NegativeResponse(u8),
    /// CAN ID is outside the classical 11-bit range.
    InvalidCanId(u16),
    /// Frame arrived on a CAN ID other than the negotiated one.
    UnexpectedCanId { expected: u16, actual: u16 },
    /// Valid frame that is not legal in the current protocol/session state.
    UnexpectedFrame(&'static str),
    /// Session method called in the wrong phase.
    InvalidState(&'static str),
    /// Channel parameters block size is outside 1..=15.
    BlockSizeOutOfRange(u8),
    /// Channel parameters violate the reference `T1 > 4 * T3` rule.
    TimingConstraint { t1: u8, t3: u8 },
    /// Incoming data frame does not have the expected sequence number.
    SequenceMismatch { expected: u8, actual: u8 },
    /// Payload/frame exceeds a wire or configured limit.
    PayloadTooLong { len: usize, max: usize },
    /// Peer sent an `0xA8` disconnect frame.
    Disconnected,
    /// A deterministic timeout/retry limit was exceeded (channel closed).
    RetryLimitExceeded {
        context: &'static str,
        count: u32,
        max: u32,
    },
    /// Receiver-Not-Ready (`0x9?`) burst exceeded `MNTB` (channel closed).
    RnrLimitExceeded { count: u32, max: u32 },
}

impl fmt::Display for Tp20Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(msg) => write!(f, "malformed TP2.0 frame: {msg}"),
            Self::UnknownFrame { first_byte, len } => {
                write!(
                    f,
                    "unknown TP2.0 frame first byte 0x{first_byte:02X} ({len} bytes)"
                )
            }
            Self::UnknownOpcode(opcode) => write!(f, "unknown TP2.0 opcode 0x{opcode:02X}"),
            Self::UnexpectedOpcode { expected, actual } => write!(
                f,
                "unexpected TP2.0 opcode 0x{actual:02X}, expected 0x{expected:02X}"
            ),
            Self::NegativeResponse(opcode) => {
                write!(f, "TP2.0 negative setup response 0x{opcode:02X}")
            }
            Self::InvalidCanId(id) => write!(f, "invalid 11-bit CAN ID 0x{id:X}"),
            Self::UnexpectedCanId { expected, actual } => write!(
                f,
                "unexpected CAN ID 0x{actual:03X}, expected 0x{expected:03X}"
            ),
            Self::UnexpectedFrame(msg) => write!(f, "unexpected TP2.0 frame: {msg}"),
            Self::InvalidState(msg) => write!(f, "invalid TP2.0 session state: {msg}"),
            Self::BlockSizeOutOfRange(block_size) => {
                write!(f, "TP2.0 block size {block_size} outside {BS_MIN}..={BS_MAX}")
            }
            Self::TimingConstraint { t1, t3 } => write!(
                f,
                "TP2.0 timing T1 0x{t1:02X} ({} tenths ms) must be > 4 * T3 0x{t3:02X} ({} tenths ms)",
                timing_tenths_ms(*t1),
                timing_tenths_ms(*t3)
            ),
            Self::SequenceMismatch { expected, actual } => write!(
                f,
                "TP2.0 sequence mismatch: got {actual}, expected {expected}"
            ),
            Self::PayloadTooLong { len, max } => {
                write!(f, "TP2.0 payload too long: {len} bytes (max {max})")
            }
            Self::Disconnected => write!(f, "TP2.0 channel disconnected (0xA8)"),
            Self::RetryLimitExceeded {
                context,
                count,
                max,
            } => write!(
                f,
                "TP2.0 {context} retry limit exceeded ({count} > {max}); channel closed"
            ),
            Self::RnrLimitExceeded { count, max } => write!(
                f,
                "TP2.0 receiver-not-ready count exceeded ({count} > {max}); channel closed"
            ),
        }
    }
}

impl std::error::Error for Tp20Error {}

/// Decode a timing parameter byte (T1/T3) into tenths of a millisecond.
///
/// Bits 7-6 select the unit (`0.1`, `1`, `10`, `100` ms), bits 5-0 are the
/// multiplier. Integer tenths avoid floating-point drift in validation.
pub fn timing_tenths_ms(byte: u8) -> u32 {
    let unit_tenths = match byte >> 6 {
        0 => 1,
        1 => 10,
        2 => 100,
        _ => 1000,
    };
    unit_tenths * u32::from(byte & 0x3F)
}

/// Decode a timing parameter byte (T1/T3) into whole milliseconds.
pub fn timing_ms(byte: u8) -> u32 {
    timing_tenths_ms(byte) / 10
}

/// 11-bit CAN-ID field with the TP2.0 `V` validity bit (`true` = valid).
///
/// Wire layout: low byte, then high byte with `V` in bit 4 and CAN-ID bits
/// 10..8 in bits 2..0. The reference builder's "valid" argument is inverted
/// relative to its parser; this type keeps the parser semantics (`V=0` means
/// valid, as seen in the reference vectors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelIdField {
    pub can_id: u16,
    pub valid: bool,
}

impl ChannelIdField {
    pub const fn new(can_id: u16, valid: bool) -> Self {
        Self { can_id, valid }
    }

    fn encode(self) -> Result<[u8; 2], Tp20Error> {
        if self.can_id > 0x7FF {
            return Err(Tp20Error::Malformed("channel CAN ID exceeds 11-bit range"));
        }
        let low = (self.can_id & 0xFF) as u8;
        let high = ((self.can_id >> 8) as u8 & 0x07) | if self.valid { 0 } else { 0x10 };
        Ok([low, high])
    }

    fn decode(low: u8, high: u8) -> Result<Self, Tp20Error> {
        // Allowed bits: V (bit 4) and the three high CAN-ID bits (2..0).
        if high & !0x17 != 0 {
            return Err(Tp20Error::Malformed(
                "reserved bits set in channel CAN-ID field",
            ));
        }
        let can_id = u16::from(low) | (u16::from(high & 0x07) << 8);
        Ok(Self {
            can_id,
            valid: high & 0x10 == 0,
        })
    }
}

/// Channel setup request (7 bytes): `dest, 0xC0, tx_id, rx_id, app_type`.
///
/// `tx_id` is the ID the destination transmits on (tester receives there);
/// `rx_id` is the ID the destination listens on (tester transmits there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupRequest {
    pub dest: u8,
    pub tx_id: ChannelIdField,
    pub rx_id: ChannelIdField,
    pub app_type: u8,
}

impl SetupRequest {
    /// Default setup request for `dest`, matching the reference vector:
    /// preferred tester RX ID `0x300` valid, destination TX ID unset.
    pub const fn default_for(dest: u8) -> Self {
        Self {
            dest,
            tx_id: ChannelIdField::new(0, false),
            rx_id: ChannelIdField::new(DEFAULT_RX_ID, true),
            app_type: APP_TYPE_KWP,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, Tp20Error> {
        let tx = self.tx_id.encode()?;
        let rx = self.rx_id.encode()?;
        Ok(vec![
            self.dest,
            OPCODE_SETUP_REQUEST,
            tx[0],
            tx[1],
            rx[0],
            rx[1],
            self.app_type,
        ])
    }

    pub fn decode(data: &[u8]) -> Result<Self, Tp20Error> {
        if data.len() != 7 {
            return Err(Tp20Error::Malformed(
                "channel setup request must be 7 bytes",
            ));
        }
        if data[1] != OPCODE_SETUP_REQUEST {
            return Err(Tp20Error::UnexpectedOpcode {
                expected: OPCODE_SETUP_REQUEST,
                actual: data[1],
            });
        }
        Ok(Self {
            dest: data[0],
            tx_id: ChannelIdField::decode(data[2], data[3])?,
            rx_id: ChannelIdField::decode(data[4], data[5])?,
            app_type: data[6],
        })
    }
}

/// Positive channel setup response (7 bytes): `dest, 0xD0, tx_id, rx_id, app`.
///
/// Same field naming as [`SetupRequest`]: `tx_id` (`0x300` in the vector)
/// is where the ECU transmits, `rx_id` (`0x740`) is where the ECU receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupResponse {
    pub dest: u8,
    pub tx_id: ChannelIdField,
    pub rx_id: ChannelIdField,
    pub app_type: u8,
}

impl SetupResponse {
    pub fn encode(&self) -> Result<Vec<u8>, Tp20Error> {
        let tx = self.tx_id.encode()?;
        let rx = self.rx_id.encode()?;
        Ok(vec![
            self.dest,
            OPCODE_SETUP_POSITIVE_RESPONSE,
            tx[0],
            tx[1],
            rx[0],
            rx[1],
            self.app_type,
        ])
    }

    pub fn decode(data: &[u8]) -> Result<Self, Tp20Error> {
        if data.len() != 7 {
            return Err(Tp20Error::Malformed(
                "channel setup response must be 7 bytes",
            ));
        }
        match data[1] {
            OPCODE_SETUP_POSITIVE_RESPONSE => {}
            OPCODE_SETUP_NEGATIVE_RESPONSE_MIN..=OPCODE_SETUP_NEGATIVE_RESPONSE_MAX => {
                return Err(Tp20Error::NegativeResponse(data[1]));
            }
            other => return Err(Tp20Error::UnknownOpcode(other)),
        }
        Ok(Self {
            dest: data[0],
            tx_id: ChannelIdField::decode(data[2], data[3])?,
            rx_id: ChannelIdField::decode(data[4], data[5])?,
            app_type: data[6],
        })
    }
}

/// Channel parameter block: block size and timing bytes T1..T4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelParameters {
    pub block_size: u8,
    pub t1: u8,
    pub t2: u8,
    pub t3: u8,
    pub t4: u8,
}

impl Default for ChannelParameters {
    fn default() -> Self {
        Self {
            block_size: DEFAULT_BLOCK_SIZE,
            t1: 0x8A,
            t2: 0xFF,
            t3: 0x32,
            t4: 0xFF,
        }
    }
}

impl ChannelParameters {
    /// Validate block size (`1..=15`) and the reference `T1 > 4 * T3` rule.
    pub fn validate(&self) -> Result<(), Tp20Error> {
        if !(BS_MIN..=BS_MAX).contains(&self.block_size) {
            return Err(Tp20Error::BlockSizeOutOfRange(self.block_size));
        }
        if timing_tenths_ms(self.t1) <= 4 * timing_tenths_ms(self.t3) {
            return Err(Tp20Error::TimingConstraint {
                t1: self.t1,
                t3: self.t3,
            });
        }
        Ok(())
    }

    fn encode_with_opcode(&self, opcode: u8) -> Result<Vec<u8>, Tp20Error> {
        self.validate()?;
        Ok(vec![
            opcode,
            self.block_size,
            self.t1,
            self.t2,
            self.t3,
            self.t4,
        ])
    }

    fn decode_with_opcode(data: &[u8], opcode: u8, label: &'static str) -> Result<Self, Tp20Error> {
        if data.len() != 6 {
            return Err(Tp20Error::Malformed(label));
        }
        if data[0] != opcode {
            return Err(Tp20Error::UnexpectedOpcode {
                expected: opcode,
                actual: data[0],
            });
        }
        let params = Self {
            block_size: data[1],
            t1: data[2],
            t2: data[3],
            t3: data[4],
            t4: data[5],
        };
        params.validate()?;
        Ok(params)
    }

    pub fn encode_request(&self) -> Result<Vec<u8>, Tp20Error> {
        self.encode_with_opcode(OPCODE_PARAMETERS_REQUEST)
    }

    pub fn decode_request(data: &[u8]) -> Result<Self, Tp20Error> {
        Self::decode_with_opcode(
            data,
            OPCODE_PARAMETERS_REQUEST,
            "parameters request must be 6 bytes",
        )
    }

    pub fn encode_response(&self) -> Result<Vec<u8>, Tp20Error> {
        self.encode_with_opcode(OPCODE_PARAMETERS_RESPONSE)
    }

    pub fn decode_response(data: &[u8]) -> Result<Self, Tp20Error> {
        Self::decode_with_opcode(
            data,
            OPCODE_PARAMETERS_RESPONSE,
            "parameters response must be 6 bytes",
        )
    }
}

/// Data-frame opcode nibble (upper 4 bits of the first byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DataOpcode {
    WaitAckMore = 0x0,
    WaitAckLast = 0x1,
    NoAckMore = 0x2,
    NoAckLast = 0x3,
}

impl DataOpcode {
    pub fn from_nibble(nibble: u8) -> Result<Self, Tp20Error> {
        match nibble {
            DATA_OP_WAIT_ACK_MORE => Ok(Self::WaitAckMore),
            DATA_OP_WAIT_ACK_LAST => Ok(Self::WaitAckLast),
            DATA_OP_NO_ACK_MORE => Ok(Self::NoAckMore),
            DATA_OP_NO_ACK_LAST => Ok(Self::NoAckLast),
            other => Err(Tp20Error::UnknownOpcode(other)),
        }
    }

    pub const fn nibble(self) -> u8 {
        self as u8
    }

    /// `0x0` / `0x1` wait for an ACK; `0x2` / `0x3` do not.
    pub const fn wants_ack(self) -> bool {
        matches!(self, Self::WaitAckMore | Self::WaitAckLast)
    }

    /// `0x1` / `0x3` mark the final frame of a message.
    pub const fn is_last(self) -> bool {
        matches!(self, Self::WaitAckLast | Self::NoAckLast)
    }
}

/// One TP2.0 data frame: first byte `(opcode << 4) | sequence`, then up to
/// seven payload bytes. The first frame of a message starts its payload with
/// the big-endian 16-bit total payload length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFrame {
    pub opcode: DataOpcode,
    pub sequence: u8,
    pub payload: Vec<u8>,
}

impl DataFrame {
    pub fn encode(&self) -> Result<Vec<u8>, Tp20Error> {
        if self.sequence > 0x0F {
            return Err(Tp20Error::Malformed("sequence number exceeds 4 bits"));
        }
        if self.payload.len() > MAX_DATA_FRAME_PAYLOAD {
            return Err(Tp20Error::PayloadTooLong {
                len: self.payload.len(),
                max: MAX_DATA_FRAME_PAYLOAD,
            });
        }
        let mut out = Vec::with_capacity(1 + self.payload.len());
        out.push((self.opcode.nibble() << 4) | self.sequence);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Self, Tp20Error> {
        if data.is_empty() {
            return Err(Tp20Error::Malformed("empty TP2.0 frame"));
        }
        if data.len() > MAX_CAN_DATA_LEN {
            return Err(Tp20Error::PayloadTooLong {
                len: data.len(),
                max: MAX_CAN_DATA_LEN,
            });
        }
        let nibble = data[0] >> 4;
        if nibble > DATA_OP_NO_ACK_LAST {
            return Err(Tp20Error::UnexpectedFrame("frame is not a data frame"));
        }
        let opcode = DataOpcode::from_nibble(nibble)?;
        Ok(Self {
            opcode,
            sequence: data[0] & 0x0F,
            payload: data[1..].to_vec(),
        })
    }
}

/// ACK frame (`0xB?` ready / `0x9?` not ready) whose sequence is the next
/// expected sequence number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AckFrame {
    pub sequence: u8,
    pub ready: bool,
}

impl AckFrame {
    pub const fn new(sequence: u8, ready: bool) -> Self {
        Self { sequence, ready }
    }

    pub fn encode(self) -> Result<Vec<u8>, Tp20Error> {
        if self.sequence > 0x0F {
            return Err(Tp20Error::Malformed("ACK sequence exceeds 4 bits"));
        }
        let nibble = if self.ready {
            DATA_OP_ACK_READY
        } else {
            DATA_OP_ACK_NOT_READY
        };
        Ok(vec![(nibble << 4) | self.sequence])
    }

    pub fn decode(data: &[u8]) -> Result<Self, Tp20Error> {
        if data.len() != 1 {
            return Err(Tp20Error::Malformed("ACK frame must be 1 byte"));
        }
        let nibble = data[0] >> 4;
        match nibble {
            DATA_OP_ACK_READY => Ok(Self {
                sequence: data[0] & 0x0F,
                ready: true,
            }),
            DATA_OP_ACK_NOT_READY => Ok(Self {
                sequence: data[0] & 0x0F,
                ready: false,
            }),
            _ => Err(Tp20Error::UnexpectedFrame("frame is not an ACK frame")),
        }
    }
}

/// Single-byte TP2.0 control frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlFrame {
    ChannelTest,
    Break,
    Disconnect,
}

impl ControlFrame {
    pub const fn opcode(self) -> u8 {
        match self {
            Self::ChannelTest => OPCODE_CHANNEL_TEST,
            Self::Break => OPCODE_BREAK,
            Self::Disconnect => OPCODE_DISCONNECT,
        }
    }

    pub const fn encode(self) -> [u8; 1] {
        [self.opcode()]
    }

    pub const fn from_opcode(opcode: u8) -> Option<Self> {
        match opcode {
            OPCODE_CHANNEL_TEST => Some(Self::ChannelTest),
            OPCODE_BREAK => Some(Self::Break),
            OPCODE_DISCONNECT => Some(Self::Disconnect),
            _ => None,
        }
    }
}

/// Decoded TP2.0 payload (CAN ID is carried separately by [`Tp20CanFrame`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tp20Frame {
    SetupRequest(SetupRequest),
    SetupResponse(SetupResponse),
    ParametersRequest(ChannelParameters),
    ParametersResponse(ChannelParameters),
    Data(DataFrame),
    Ack(AckFrame),
    Control(ControlFrame),
}

impl Tp20Frame {
    pub fn encode(&self) -> Result<Vec<u8>, Tp20Error> {
        match self {
            Self::SetupRequest(frame) => frame.encode(),
            Self::SetupResponse(frame) => frame.encode(),
            Self::ParametersRequest(params) => params.encode_request(),
            Self::ParametersResponse(params) => params.encode_response(),
            Self::Data(frame) => frame.encode(),
            Self::Ack(frame) => frame.encode(),
            Self::Control(frame) => Ok(frame.encode().to_vec()),
        }
    }

    /// Decode one TP2.0 payload with explicit structural errors. Frames with
    /// `0xA8` are decoded as [`ControlFrame::Disconnect`]; negative setup
    /// responses surface as [`Tp20Error::NegativeResponse`].
    pub fn decode(data: &[u8]) -> Result<Self, Tp20Error> {
        if data.is_empty() {
            return Err(Tp20Error::Malformed("empty tp2.0 frame"));
        }
        if data.len() > MAX_CAN_DATA_LEN {
            return Err(Tp20Error::PayloadTooLong {
                len: data.len(),
                max: MAX_CAN_DATA_LEN,
            });
        }
        let first = data[0];
        // Setup headers start with a destination address and carry their
        // opcode in byte 1. They are always 7 bytes. Because a destination
        // byte can overlap the data-opcode nibble range, payload-only
        // decoding prefers a 7-byte setup header when byte 1 has a setup
        // opcode; [`TesterSession`] uses CAN-ID/state-aware dispatch instead.
        if data.len() == 7 && (data[1] == OPCODE_SETUP_REQUEST || data[1] & 0xF0 == 0xD0) {
            return match data[1] {
                OPCODE_SETUP_REQUEST => Ok(Self::SetupRequest(SetupRequest::decode(data)?)),
                _ => Ok(Self::SetupResponse(SetupResponse::decode(data)?)),
            };
        }
        match first {
            OPCODE_PARAMETERS_REQUEST => Ok(Self::ParametersRequest(
                ChannelParameters::decode_request(data)?,
            )),
            OPCODE_PARAMETERS_RESPONSE => Ok(Self::ParametersResponse(
                ChannelParameters::decode_response(data)?,
            )),
            OPCODE_CHANNEL_TEST | OPCODE_BREAK | OPCODE_DISCONNECT => {
                if data.len() != 1 {
                    return Err(Tp20Error::Malformed("control frame must be exactly 1 byte"));
                }
                // The match guard above guarantees a known control opcode.
                let control =
                    ControlFrame::from_opcode(first).ok_or(Tp20Error::UnknownOpcode(first))?;
                Ok(Self::Control(control))
            }
            _ => {
                let nibble = first >> 4;
                if nibble <= DATA_OP_NO_ACK_LAST {
                    Ok(Self::Data(DataFrame::decode(data)?))
                } else if nibble == DATA_OP_ACK_READY || nibble == DATA_OP_ACK_NOT_READY {
                    Ok(Self::Ack(AckFrame::decode(data)?))
                } else {
                    Err(Tp20Error::UnknownFrame {
                        first_byte: first,
                        len: data.len(),
                    })
                }
            }
        }
    }
}

/// Open-channel (post-setup) payload decode: data frames win over the
/// setup-header heuristic because setup frames are illegal once the channel is
/// open. This keeps 7-byte data frames whose second byte happens to be `0xC0`
/// or `0xD0` unambiguous.
fn decode_open_channel_frame(data: &[u8]) -> Result<Tp20Frame, Tp20Error> {
    if data.is_empty() {
        return Err(Tp20Error::Malformed("empty tp2.0 frame"));
    }
    if data.len() > MAX_CAN_DATA_LEN {
        return Err(Tp20Error::PayloadTooLong {
            len: data.len(),
            max: MAX_CAN_DATA_LEN,
        });
    }
    let first = data[0];
    match first {
        OPCODE_PARAMETERS_REQUEST => Ok(Tp20Frame::ParametersRequest(
            ChannelParameters::decode_request(data)?,
        )),
        OPCODE_PARAMETERS_RESPONSE => Ok(Tp20Frame::ParametersResponse(
            ChannelParameters::decode_response(data)?,
        )),
        OPCODE_CHANNEL_TEST | OPCODE_BREAK | OPCODE_DISCONNECT => {
            if data.len() != 1 {
                return Err(Tp20Error::Malformed("control frame must be exactly 1 byte"));
            }
            let control =
                ControlFrame::from_opcode(first).ok_or(Tp20Error::UnknownOpcode(first))?;
            Ok(Tp20Frame::Control(control))
        }
        _ => {
            let nibble = first >> 4;
            if nibble <= DATA_OP_NO_ACK_LAST {
                Ok(Tp20Frame::Data(DataFrame::decode(data)?))
            } else if nibble == DATA_OP_ACK_READY || nibble == DATA_OP_ACK_NOT_READY {
                Ok(Tp20Frame::Ack(AckFrame::decode(data)?))
            } else {
                Err(Tp20Error::UnknownFrame {
                    first_byte: first,
                    len: data.len(),
                })
            }
        }
    }
}

/// Decode a TP2.0 payload (convenience wrapper around [`Tp20Frame::decode`]).
pub fn decode_frame(data: &[u8]) -> Result<Tp20Frame, Tp20Error> {
    Tp20Frame::decode(data)
}

/// Encode a TP2.0 payload (convenience wrapper around [`Tp20Frame::encode`]).
pub fn encode_frame(frame: &Tp20Frame) -> Result<Vec<u8>, Tp20Error> {
    frame.encode()
}

/// Classical 11-bit CAN frame carrying a TP2.0 payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tp20CanFrame {
    pub can_id: u16,
    pub data: Vec<u8>,
}

impl Tp20CanFrame {
    pub fn new(can_id: u16, data: impl Into<Vec<u8>>) -> Result<Self, Tp20Error> {
        if can_id > 0x7FF {
            return Err(Tp20Error::InvalidCanId(can_id));
        }
        let data = data.into();
        if data.is_empty() {
            return Err(Tp20Error::Malformed("empty CAN frame data"));
        }
        if data.len() > MAX_CAN_DATA_LEN {
            return Err(Tp20Error::PayloadTooLong {
                len: data.len(),
                max: MAX_CAN_DATA_LEN,
            });
        }
        Ok(Self { can_id, data })
    }

    pub fn decode_payload(&self) -> Result<Tp20Frame, Tp20Error> {
        Tp20Frame::decode(&self.data)
    }
}

/// Segment a KWP payload into TP2.0 data frames.
///
/// The wire payload is a 2-byte big-endian length prefix followed by the KWP
/// bytes, chunked into 7-byte data-frame payloads. Sequence numbers start at
/// `start_sequence` and wrap modulo 16. Within each block of `block_size`
/// frames, the last frame (and the final frame of the message) requests an
/// ACK (`WaitAck*`); other frames use `NoAck*`.
pub fn segment_message(
    payload: &[u8],
    start_sequence: u8,
    block_size: u8,
) -> Result<Vec<DataFrame>, Tp20Error> {
    if start_sequence > 0x0F {
        return Err(Tp20Error::Malformed("start sequence exceeds 4 bits"));
    }
    if !(BS_MIN..=BS_MAX).contains(&block_size) {
        return Err(Tp20Error::BlockSizeOutOfRange(block_size));
    }
    if payload.len() > MAX_MESSAGE_LEN {
        return Err(Tp20Error::PayloadTooLong {
            len: payload.len(),
            max: MAX_MESSAGE_LEN,
        });
    }

    let mut framed = Vec::with_capacity(payload.len() + 2);
    framed.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    framed.extend_from_slice(payload);

    let total_frames = framed.len().div_ceil(MAX_DATA_FRAME_PAYLOAD);
    let block = usize::from(block_size);
    let mut frames = Vec::with_capacity(total_frames);
    for (index, chunk) in framed.chunks(MAX_DATA_FRAME_PAYLOAD).enumerate() {
        let is_last = index + 1 == total_frames;
        let block_position = index % block;
        let block_end = block_position + 1 == block;
        let need_ack = block_end || is_last;
        let opcode = match (need_ack, is_last) {
            (true, true) => DataOpcode::WaitAckLast,
            (true, false) => DataOpcode::WaitAckMore,
            (false, true) => DataOpcode::NoAckLast,
            (false, false) => DataOpcode::NoAckMore,
        };
        let sequence = ((u16::from(start_sequence) + index as u16) & 0x0F) as u8;
        frames.push(DataFrame {
            opcode,
            sequence,
            payload: chunk.to_vec(),
        });
    }
    Ok(frames)
}

/// Tester-side deterministic TP2.0 session phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TesterState {
    /// No setup request emitted yet.
    Closed,
    /// Setup request sent; waiting for `0xD0` on `0x200 + dest`.
    AwaitingSetupResponse,
    /// Positive setup accepted; parameter request emitted.
    AwaitingParametersResponse,
    /// Channel and parameters negotiated; data frames allowed.
    Ready,
    /// Channel was disconnected locally (`0xA8`) or by the peer.
    Disconnected,
}

/// Negotiated CAN IDs once the setup response has been accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TesterCanIds {
    pub setup_request: u16,
    pub setup_response: u16,
    /// CAN ID the tester transmits on (ECU listens).
    pub tester_tx: u16,
    /// CAN ID the tester receives on (ECU transmits).
    pub tester_rx: u16,
}

/// Deterministic timeout event passed to [`TesterSession::on_timeout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tp20Timeout {
    /// No setup response within `T_E_MS + TN_MS`.
    SetupResponse,
    /// No parameter response within `T_E_MS + TN_MS`.
    ParametersResponse,
    /// No ACK within `T1 + TN_MS` for the pending data block.
    Ack,
}

/// Result of feeding one CAN frame into [`TesterSession::on_frame`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepResult {
    /// Frames the tester must transmit next (parameter request, ACK, ...).
    pub outbound: Vec<Tp20CanFrame>,
    /// Completed KWP payload, when a message just finished.
    pub message: Option<Vec<u8>>,
    /// Incoming ACK outcome, when the frame was an ACK.
    pub ack: Option<AckResult>,
    /// For a not-ready ACK (`0x9?`, RNR): deterministic wait before
    /// continuing to wait for a ready ACK (`T_WAIT_MS`).
    pub wait_ms: Option<u32>,
}

/// Parsed ACK outcome returned in [`StepResult::ack`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AckResult {
    pub sequence: u8,
    pub ready: bool,
}

/// Deterministic, clock-free tester-side TP2.0 channel state machine.
///
/// It covers channel setup (`0x200`/`0x201`), parameter negotiation
/// (`0xA0`/`0xA1`), outgoing KWP message segmentation, incoming multi-frame
/// reassembly, ACK exchange, and explicit disconnect handling. It has no
/// timers, retries, or hardware access; callers drive it with decoded CAN
/// frames from a fixture or (in future) a transport adapter.
#[derive(Clone, Debug)]
pub struct TesterSession {
    dest: u8,
    state: TesterState,
    local_parameters: ChannelParameters,
    setup_response: Option<SetupResponse>,
    negotiated_parameters: Option<ChannelParameters>,
    tx_can_id: Option<u16>,
    rx_can_id: Option<u16>,
    tx_sequence: u8,
    pending_acks: VecDeque<u8>,
    pending_ack_frames: VecDeque<Tp20CanFrame>,
    rx_expected_sequence: Option<u8>,
    rx_declared_len: Option<usize>,
    rx_buffer: Vec<u8>,
    setup_attempts: u32,
    ack_timeout_count: u32,
    rnr_count: u32,
    idle_ms: u32,
}

impl TesterSession {
    /// Create a closed session with the reference default tester parameters.
    pub fn new(dest: u8) -> Self {
        Self {
            dest,
            state: TesterState::Closed,
            local_parameters: ChannelParameters::default(),
            setup_response: None,
            negotiated_parameters: None,
            tx_can_id: None,
            rx_can_id: None,
            tx_sequence: 0,
            pending_acks: VecDeque::new(),
            pending_ack_frames: VecDeque::new(),
            rx_expected_sequence: None,
            rx_declared_len: None,
            rx_buffer: Vec::new(),
            setup_attempts: 0,
            ack_timeout_count: 0,
            rnr_count: 0,
            idle_ms: 0,
        }
    }

    /// Create a session with custom local request parameters.
    pub fn with_local_parameters(
        dest: u8,
        local_parameters: ChannelParameters,
    ) -> Result<Self, Tp20Error> {
        local_parameters.validate()?;
        let mut session = Self::new(dest);
        session.local_parameters = local_parameters;
        Ok(session)
    }

    pub const fn state(&self) -> TesterState {
        self.state
    }

    pub const fn dest(&self) -> u8 {
        self.dest
    }

    pub const fn local_parameters(&self) -> ChannelParameters {
        self.local_parameters
    }

    pub const fn setup_response(&self) -> Option<SetupResponse> {
        self.setup_response
    }

    /// Effective negotiated parameters (block size is the minimum of local
    /// and remote values, timing bytes are the remote response values).
    pub const fn negotiated_parameters(&self) -> Option<ChannelParameters> {
        self.negotiated_parameters
    }

    /// Consecutive setup/parameter timeout attempts (`RC_E`).
    pub const fn setup_attempt_count(&self) -> u32 {
        self.setup_attempts
    }

    /// Consecutive ACK timeout retries (`RC_S`).
    pub const fn ack_timeout_count(&self) -> u32 {
        self.ack_timeout_count
    }

    /// Consecutive receiver-not-ready responses (`BEC`).
    pub const fn rnr_count(&self) -> u32 {
        self.rnr_count
    }

    /// Accumulated idle milliseconds since the last accepted frame/keep-alive.
    pub const fn idle_ms(&self) -> u32 {
        self.idle_ms
    }

    /// Number of data blocks still waiting for an ACK.
    pub fn pending_ack_count(&self) -> usize {
        self.pending_acks.len()
    }

    pub fn can_ids(&self) -> Option<TesterCanIds> {
        Some(TesterCanIds {
            setup_request: CAN_ID_SETUP_REQUEST,
            setup_response: self.setup_response_can_id(),
            tester_tx: self.tx_can_id?,
            tester_rx: self.rx_can_id?,
        })
    }

    pub const fn setup_response_can_id(&self) -> u16 {
        CAN_ID_SETUP_RESPONSE_BASE + self.dest as u16
    }

    /// Emit the initial channel setup request on `0x200` and enter
    /// [`TesterState::AwaitingSetupResponse`].
    pub fn setup_request(&mut self) -> Result<Tp20CanFrame, Tp20Error> {
        if self.state != TesterState::Closed {
            return Err(Tp20Error::InvalidState(
                "setup_request requires Closed state",
            ));
        }
        let data = SetupRequest::default_for(self.dest).encode()?;
        let frame = Tp20CanFrame::new(CAN_ID_SETUP_REQUEST, data)?;
        self.state = TesterState::AwaitingSetupResponse;
        Ok(frame)
    }

    /// Feed one CAN frame from the ECU/peer into the session.
    pub fn on_frame(&mut self, frame: &Tp20CanFrame) -> Result<StepResult, Tp20Error> {
        let result = match self.state {
            TesterState::Closed => Err(Tp20Error::InvalidState(
                "channel is closed; call setup_request first",
            )),
            TesterState::AwaitingSetupResponse => self.on_setup_response(frame),
            TesterState::AwaitingParametersResponse => self.on_parameters_response(frame),
            TesterState::Ready => self.on_ready_frame(frame),
            TesterState::Disconnected => Err(Tp20Error::Disconnected),
        };
        if result.is_ok() {
            self.idle_ms = 0;
        }
        result
    }

    fn on_setup_response(&mut self, frame: &Tp20CanFrame) -> Result<StepResult, Tp20Error> {
        let expected_id = self.setup_response_can_id();
        if frame.can_id != expected_id {
            return Err(Tp20Error::UnexpectedCanId {
                expected: expected_id,
                actual: frame.can_id,
            });
        }
        let response = SetupResponse::decode(&frame.data)?;
        if !response.tx_id.valid || !response.rx_id.valid {
            return Err(Tp20Error::Malformed(
                "setup response marks a negotiated CAN ID invalid",
            ));
        }
        let tx_can_id = response.rx_id.can_id;
        let rx_can_id = response.tx_id.can_id;
        self.setup_response = Some(response);
        self.tx_can_id = Some(tx_can_id);
        self.rx_can_id = Some(rx_can_id);
        self.setup_attempts = 0;

        let params_request = self.local_parameters.encode_request()?;
        let outbound = Tp20CanFrame::new(tx_can_id, params_request)?;
        self.state = TesterState::AwaitingParametersResponse;
        Ok(StepResult {
            outbound: vec![outbound],
            ..StepResult::default()
        })
    }

    fn on_parameters_response(&mut self, frame: &Tp20CanFrame) -> Result<StepResult, Tp20Error> {
        let expected_id = self
            .rx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated RX CAN ID"))?;
        if frame.can_id != expected_id {
            return Err(Tp20Error::UnexpectedCanId {
                expected: expected_id,
                actual: frame.can_id,
            });
        }
        let remote = ChannelParameters::decode_response(&frame.data)?;
        let effective = ChannelParameters {
            block_size: self.local_parameters.block_size.min(remote.block_size),
            ..remote
        };
        self.negotiated_parameters = Some(effective);
        self.setup_attempts = 0;
        self.state = TesterState::Ready;
        Ok(StepResult::default())
    }

    fn on_ready_frame(&mut self, frame: &Tp20CanFrame) -> Result<StepResult, Tp20Error> {
        let rx_can_id = self
            .rx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated RX CAN ID"))?;
        let tx_can_id = self
            .tx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;
        let parsed = decode_open_channel_frame(&frame.data)?;

        match parsed {
            Tp20Frame::Control(ControlFrame::ChannelTest) => {
                if frame.can_id != rx_can_id && frame.can_id != tx_can_id {
                    return Err(Tp20Error::UnexpectedCanId {
                        expected: rx_can_id,
                        actual: frame.can_id,
                    });
                }
                let reply = Tp20CanFrame::new(tx_can_id, ControlFrame::ChannelTest.encode())?;
                Ok(StepResult {
                    outbound: vec![reply],
                    ..StepResult::default()
                })
            }
            Tp20Frame::Control(ControlFrame::Break) => {
                if frame.can_id != rx_can_id {
                    return Err(Tp20Error::UnexpectedCanId {
                        expected: rx_can_id,
                        actual: frame.can_id,
                    });
                }
                self.reset_rx();
                Ok(StepResult::default())
            }
            Tp20Frame::Control(ControlFrame::Disconnect) => {
                if frame.can_id != rx_can_id {
                    return Err(Tp20Error::UnexpectedCanId {
                        expected: rx_can_id,
                        actual: frame.can_id,
                    });
                }
                self.state = TesterState::Disconnected;
                self.pending_acks.clear();
                self.pending_ack_frames.clear();
                self.reset_rx();
                Err(Tp20Error::Disconnected)
            }
            Tp20Frame::Ack(ack) => {
                if frame.can_id != rx_can_id {
                    return Err(Tp20Error::UnexpectedCanId {
                        expected: rx_can_id,
                        actual: frame.can_id,
                    });
                }
                let expected =
                    self.pending_acks
                        .front()
                        .copied()
                        .ok_or(Tp20Error::UnexpectedFrame(
                            "ACK received with no pending acknowledgment",
                        ))?;
                if ack.sequence != expected {
                    return Err(Tp20Error::SequenceMismatch {
                        expected,
                        actual: ack.sequence,
                    });
                }
                if ack.ready {
                    self.pending_acks.pop_front();
                    self.pending_ack_frames.pop_front();
                    self.ack_timeout_count = 0;
                    self.rnr_count = 0;
                    Ok(StepResult {
                        ack: Some(AckResult {
                            sequence: ack.sequence,
                            ready: true,
                        }),
                        ..StepResult::default()
                    })
                } else {
                    self.rnr_count = self.rnr_count.saturating_add(1);
                    if self.rnr_count > MNTB {
                        self.state = TesterState::Disconnected;
                        self.pending_acks.clear();
                        self.pending_ack_frames.clear();
                        self.reset_rx();
                        return Err(Tp20Error::RnrLimitExceeded {
                            count: self.rnr_count,
                            max: MNTB,
                        });
                    }
                    Ok(StepResult {
                        ack: Some(AckResult {
                            sequence: ack.sequence,
                            ready: false,
                        }),
                        wait_ms: Some(T_WAIT_MS),
                        ..StepResult::default()
                    })
                }
            }
            Tp20Frame::Data(data) => {
                if frame.can_id != rx_can_id {
                    return Err(Tp20Error::UnexpectedCanId {
                        expected: rx_can_id,
                        actual: frame.can_id,
                    });
                }
                self.on_data_frame(&data)
            }
            Tp20Frame::SetupRequest(_)
            | Tp20Frame::SetupResponse(_)
            | Tp20Frame::ParametersRequest(_)
            | Tp20Frame::ParametersResponse(_) => Err(Tp20Error::UnexpectedFrame(
                "channel setup/parameters frame on an open channel",
            )),
        }
    }

    fn on_data_frame(&mut self, data: &DataFrame) -> Result<StepResult, Tp20Error> {
        if let Some(expected) = self.rx_expected_sequence {
            if data.sequence != expected {
                return Err(Tp20Error::SequenceMismatch {
                    expected,
                    actual: data.sequence,
                });
            }
        }

        if self.rx_declared_len.is_none() {
            if data.payload.len() < 2 {
                return Err(Tp20Error::Malformed(
                    "first data frame is missing its 2-byte length prefix",
                ));
            }
            let declared = usize::from(u16::from_be_bytes([data.payload[0], data.payload[1]]));
            self.rx_declared_len = Some(declared);
            self.rx_buffer.clear();
            self.rx_buffer.extend_from_slice(&data.payload[2..]);
        } else {
            self.rx_buffer.extend_from_slice(&data.payload);
        }

        let declared = self
            .rx_declared_len
            .ok_or(Tp20Error::Malformed("missing declared message length"))?;
        let complete = self.rx_buffer.len() >= declared;
        if data.opcode.is_last() && !complete {
            self.reset_rx();
            return Err(Tp20Error::Malformed(
                "last data frame arrived before declared payload length",
            ));
        }

        if !complete {
            self.rx_expected_sequence = Some((data.sequence + 1) & 0x0F);
        } else {
            self.rx_expected_sequence = None;
        }

        let outbound = if data.opcode.wants_ack() {
            let ack = AckFrame::new((data.sequence + 1) & 0x0F, true).encode()?;
            let tx_can_id = self
                .tx_can_id
                .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;
            vec![Tp20CanFrame::new(tx_can_id, ack)?]
        } else {
            Vec::new()
        };

        if complete {
            let message = self.rx_buffer[..declared].to_vec();
            self.rx_declared_len = None;
            self.rx_buffer.clear();
            Ok(StepResult {
                outbound,
                message: Some(message),
                ack: None,
                wait_ms: None,
            })
        } else {
            Ok(StepResult {
                outbound,
                ..StepResult::default()
            })
        }
    }

    fn reset_rx(&mut self) {
        self.rx_expected_sequence = None;
        self.rx_declared_len = None;
        self.rx_buffer.clear();
    }

    /// Segment and encode a KWP payload into outgoing TP2.0 data frames.
    ///
    /// The returned frames are ordered. If more than one frame carries
    /// `WaitAck*`, send each block and feed the matching incoming ACK through
    /// [`Self::on_frame`] before sending the next block.
    pub fn send_message(&mut self, kwp_payload: &[u8]) -> Result<Vec<Tp20CanFrame>, Tp20Error> {
        if self.state != TesterState::Ready {
            return Err(Tp20Error::InvalidState("send_message requires Ready state"));
        }
        if !self.pending_acks.is_empty() {
            return Err(Tp20Error::InvalidState("cannot send while awaiting an ACK"));
        }
        let params = self
            .negotiated_parameters
            .ok_or(Tp20Error::InvalidState("parameters not negotiated"))?;
        let tx_can_id = self
            .tx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;

        let frames = segment_message(kwp_payload, self.tx_sequence, params.block_size)?;
        let mut outbound = Vec::with_capacity(frames.len());
        for frame in &frames {
            let wire = Tp20CanFrame::new(tx_can_id, frame.encode()?)?;
            if frame.opcode.wants_ack() {
                self.pending_acks.push_back((frame.sequence + 1) & 0x0F);
                self.pending_ack_frames.push_back(wire.clone());
            }
            outbound.push(wire);
        }
        if let Some(last) = frames.last() {
            self.tx_sequence = (last.sequence + 1) & 0x0F;
        }
        self.idle_ms = 0;
        Ok(outbound)
    }

    /// Emit a local disconnect (`0xA8`) frame and enter
    /// [`TesterState::Disconnected`].
    pub fn disconnect(&mut self) -> Result<Tp20CanFrame, Tp20Error> {
        if self.state != TesterState::Ready {
            return Err(Tp20Error::InvalidState("disconnect requires Ready state"));
        }
        let tx_can_id = self
            .tx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;
        let frame = Tp20CanFrame::new(tx_can_id, ControlFrame::Disconnect.encode())?;
        self.state = TesterState::Disconnected;
        self.pending_acks.clear();
        self.pending_ack_frames.clear();
        self.reset_rx();
        self.idle_ms = 0;
        Ok(frame)
    }

    /// Handle a deterministic timeout event (caller supplies elapsed time).
    ///
    /// * Setup/parameter response timeouts retransmit the request until
    ///   `MNTC` repetitions are exceeded (11th timeout closes the channel).
    /// * ACK timeouts retransmit the pending data block until `MNT` retries
    ///   are exceeded (3rd timeout closes the channel).
    ///
    /// The returned frame is the retransmission to send; no wall-clock sleep
    /// or hardware I/O is performed here.
    pub fn on_timeout(&mut self, timeout: Tp20Timeout) -> Result<Tp20CanFrame, Tp20Error> {
        match timeout {
            Tp20Timeout::SetupResponse => {
                if self.state != TesterState::AwaitingSetupResponse {
                    return Err(Tp20Error::InvalidState(
                        "setup timeout requires AwaitingSetupResponse state",
                    ));
                }
                self.setup_attempts = self.setup_attempts.saturating_add(1);
                if self.setup_attempts > MNTC {
                    self.state = TesterState::Disconnected;
                    self.reset_rx();
                    return Err(Tp20Error::RetryLimitExceeded {
                        context: "setup response",
                        count: self.setup_attempts,
                        max: MNTC,
                    });
                }
                let data = SetupRequest::default_for(self.dest).encode()?;
                Tp20CanFrame::new(CAN_ID_SETUP_REQUEST, data)
            }
            Tp20Timeout::ParametersResponse => {
                if self.state != TesterState::AwaitingParametersResponse {
                    return Err(Tp20Error::InvalidState(
                        "parameters timeout requires AwaitingParametersResponse state",
                    ));
                }
                self.setup_attempts = self.setup_attempts.saturating_add(1);
                if self.setup_attempts > MNTC {
                    self.state = TesterState::Disconnected;
                    self.pending_acks.clear();
                    self.pending_ack_frames.clear();
                    self.reset_rx();
                    return Err(Tp20Error::RetryLimitExceeded {
                        context: "parameters response",
                        count: self.setup_attempts,
                        max: MNTC,
                    });
                }
                let tx_can_id = self
                    .tx_can_id
                    .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;
                let data = self.local_parameters.encode_request()?;
                Tp20CanFrame::new(tx_can_id, data)
            }
            Tp20Timeout::Ack => {
                if self.state != TesterState::Ready {
                    return Err(Tp20Error::InvalidState(
                        "ACK timeout requires Ready state",
                    ));
                }
                if self.pending_acks.is_empty() {
                    return Err(Tp20Error::InvalidState(
                        "ACK timeout with no pending acknowledgment",
                    ));
                }
                self.ack_timeout_count = self.ack_timeout_count.saturating_add(1);
                if self.ack_timeout_count > MNT {
                    self.state = TesterState::Disconnected;
                    self.pending_acks.clear();
                    self.pending_ack_frames.clear();
                    self.reset_rx();
                    return Err(Tp20Error::RetryLimitExceeded {
                        context: "ACK",
                        count: self.ack_timeout_count,
                        max: MNT,
                    });
                }
                self.pending_ack_frames
                    .front()
                    .cloned()
                    .ok_or(Tp20Error::InvalidState("missing pending ACK data frame"))
            }
        }
    }

    /// Advance the deterministic keep-alive timer by `elapsed_ms`.
    ///
    /// While `Ready`, once `T_CT_AKTIV_MS` (1000 ms) of inactivity has
    /// accumulated, returns an active channel-test (`0xA3`) frame on the
    /// negotiated tester TX CAN ID and resets the timer. Returns `Ok(None)`
    /// before the interval or when the channel is not ready.
    pub fn poll_keepalive(&mut self, elapsed_ms: u32) -> Result<Option<Tp20CanFrame>, Tp20Error> {
        self.idle_ms = self.idle_ms.saturating_add(elapsed_ms);
        if self.state != TesterState::Ready || self.idle_ms < T_CT_AKTIV_MS {
            return Ok(None);
        }
        let tx_can_id = self
            .tx_can_id
            .ok_or(Tp20Error::InvalidState("missing negotiated TX CAN ID"))?;
        self.idle_ms = 0;
        let frame = Tp20CanFrame::new(tx_can_id, ControlFrame::ChannelTest.encode())?;
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_request_vector_and_roundtrip() {
        let request = SetupRequest::default_for(DEFAULT_DEST);
        let encoded = request.encode().unwrap();
        assert_eq!(encoded, vec![0x01, 0xC0, 0x00, 0x10, 0x00, 0x03, 0x01]);
        assert_eq!(SetupRequest::decode(&encoded).unwrap(), request);

        let frame = Tp20Frame::SetupRequest(request);
        let encoded_frame = encode_frame(&frame).unwrap();
        assert_eq!(encoded_frame, encoded);
        assert_eq!(decode_frame(&encoded_frame).unwrap(), frame);
        let verified = VEHICLE_VERIFIED;
        assert!(!verified);
    }

    #[test]
    fn setup_response_vector_and_roundtrip() {
        let raw = [0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01];
        let response = SetupResponse::decode(&raw).unwrap();
        assert_eq!(
            response,
            SetupResponse {
                dest: 0x00,
                tx_id: ChannelIdField::new(0x300, true),
                rx_id: ChannelIdField::new(0x740, true),
                app_type: APP_TYPE_KWP,
            }
        );
        assert_eq!(response.encode().unwrap(), raw);
        let frame = Tp20Frame::SetupResponse(response);
        assert_eq!(decode_frame(&frame.encode().unwrap()).unwrap(), frame);

        // Negative setup responses and malformed variants are explicit errors.
        let mut negative = raw;
        negative[1] = 0xD6;
        assert_eq!(
            decode_frame(&negative),
            Err(Tp20Error::NegativeResponse(0xD6))
        );
        let mut unknown = raw;
        unknown[1] = 0xD9;
        assert_eq!(decode_frame(&unknown), Err(Tp20Error::UnknownOpcode(0xD9)));
        assert!(matches!(
            SetupResponse::decode(&raw[..6]),
            Err(Tp20Error::Malformed(_))
        ));
        let mut reserved = raw;
        reserved[3] = 0x23;
        assert!(matches!(
            SetupResponse::decode(&reserved),
            Err(Tp20Error::Malformed(_))
        ));
    }

    #[test]
    fn parameters_vectors_timing_and_roundtrip() {
        let local = ChannelParameters::default();
        assert_eq!(
            local.encode_request().unwrap(),
            vec![0xA0, 0x0F, 0x8A, 0xFF, 0x32, 0xFF]
        );
        let request_raw = local.encode_request().unwrap();
        assert_eq!(
            ChannelParameters::decode_request(&request_raw).unwrap(),
            local
        );

        let remote_raw = [0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF];
        let remote = ChannelParameters::decode_response(&remote_raw).unwrap();
        assert_eq!(remote.block_size, 0x0F);
        assert_eq!(remote.t3, 0x4A);
        assert_eq!(remote.encode_response().unwrap(), remote_raw);

        assert_eq!(timing_tenths_ms(0x8A), 1_000); // 100.0 ms
        assert_eq!(timing_tenths_ms(0x4A), 100); // 10.0 ms
        assert_eq!(timing_tenths_ms(0x32), 50); // 5.0 ms
        assert_eq!(timing_tenths_ms(0x01), 1); // 0.1 ms
        assert_eq!(timing_tenths_ms(0xFF), 63_000); // 6300.0 ms

        let frame = Tp20Frame::ParametersRequest(local);
        assert_eq!(decode_frame(&frame.encode().unwrap()).unwrap(), frame);
        let frame = Tp20Frame::ParametersResponse(remote);
        assert_eq!(decode_frame(&frame.encode().unwrap()).unwrap(), frame);

        for invalid_block in [0u8, 16] {
            let bad = ChannelParameters {
                block_size: invalid_block,
                ..local
            };
            assert_eq!(
                bad.validate(),
                Err(Tp20Error::BlockSizeOutOfRange(invalid_block))
            );
        }
        let bad_timing = ChannelParameters {
            t1: 0x00,
            t3: 0x00,
            ..local
        };
        assert_eq!(
            bad_timing.validate(),
            Err(Tp20Error::TimingConstraint { t1: 0, t3: 0 })
        );
        assert!(matches!(
            ChannelParameters::decode_response(&[0xA0, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]),
            Err(Tp20Error::UnexpectedOpcode { .. })
        ));
        assert!(matches!(
            decode_frame(&[0xA1, 0x0F, 0x8A]),
            Err(Tp20Error::Malformed(_))
        ));
        assert_eq!(
            ChannelParameters::decode_response(&[0xA1, 0x00, 0x8A, 0xFF, 0x4A, 0xFF]),
            Err(Tp20Error::BlockSizeOutOfRange(0))
        );
        assert_eq!(
            ChannelParameters::decode_response(&[0xA1, 0x0F, 0x00, 0xFF, 0x00, 0xFF]),
            Err(Tp20Error::TimingConstraint { t1: 0, t3: 0 })
        );
    }

    #[test]
    fn data_frame_roundtrip_and_limits() {
        let raw = [0x10, 0x00, 0x02, 0x10, 0x89];
        let frame = DataFrame::decode(&raw).unwrap();
        assert_eq!(frame.opcode, DataOpcode::WaitAckLast);
        assert_eq!(frame.sequence, 0);
        assert_eq!(frame.payload, vec![0x00, 0x02, 0x10, 0x89]);
        assert_eq!(frame.encode().unwrap(), raw);
        assert_eq!(decode_frame(&raw).unwrap(), Tp20Frame::Data(frame));

        let all_opcodes = [
            DataOpcode::WaitAckMore,
            DataOpcode::WaitAckLast,
            DataOpcode::NoAckMore,
            DataOpcode::NoAckLast,
        ];
        for opcode in all_opcodes {
            for sequence in 0..=0x0F {
                for len in 0..=MAX_DATA_FRAME_PAYLOAD {
                    let payload: Vec<u8> = (0..len).map(|i| (i as u8) + 1).collect();
                    let frame = DataFrame {
                        opcode,
                        sequence,
                        payload,
                    };
                    let encoded = frame.encode().unwrap();
                    assert_eq!(encoded[0], (opcode.nibble() << 4) | sequence);
                    assert_eq!(DataFrame::decode(&encoded).unwrap(), frame);
                    assert_eq!(decode_frame(&encoded).unwrap(), Tp20Frame::Data(frame));
                }
            }
        }

        let too_long = DataFrame {
            opcode: DataOpcode::WaitAckLast,
            sequence: 0,
            payload: vec![0; 8],
        };
        assert_eq!(
            too_long.encode(),
            Err(Tp20Error::PayloadTooLong { len: 8, max: 7 })
        );
        let bad_seq = DataFrame {
            opcode: DataOpcode::WaitAckLast,
            sequence: 16,
            payload: vec![],
        };
        assert!(matches!(bad_seq.encode(), Err(Tp20Error::Malformed(_))));
        assert!(matches!(
            DataFrame::decode(&[0x10; 9]),
            Err(Tp20Error::PayloadTooLong { len: 9, max: 8 })
        ));
        assert!(matches!(
            DataFrame::decode(&[]),
            Err(Tp20Error::Malformed(_))
        ));
        // A header-only data frame (empty payload) is structurally valid; the
        // session rejects it if it is not an end-of-message marker.
        assert_eq!(
            DataFrame::decode(&[0x10]).unwrap(),
            DataFrame {
                opcode: DataOpcode::WaitAckLast,
                sequence: 0,
                payload: Vec::new(),
            }
        );
        assert!(matches!(
            DataFrame::decode(&[0x41]),
            Err(Tp20Error::UnexpectedFrame(_))
        ));
    }

    fn open_ready_for_timeout_tests() -> TesterSession {
        let mut session = TesterSession::new(DEFAULT_DEST);
        let setup = session.setup_request().unwrap();
        assert_eq!(setup.can_id, CAN_ID_SETUP_REQUEST);
        let response = Tp20CanFrame::new(
            DEFAULT_DEST as u16 + CAN_ID_SETUP_RESPONSE_BASE,
            [0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01],
        )
        .unwrap();
        let step = session.on_frame(&response).unwrap();
        assert_eq!(step.outbound.len(), 1);
        let params = Tp20CanFrame::new(0x300, [0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]).unwrap();
        let step = session.on_frame(&params).unwrap();
        assert_eq!(step, StepResult::default());
        assert_eq!(session.state(), TesterState::Ready);
        session
    }

    #[test]
    fn setup_and_parameter_timeouts_retry_until_mntc() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        let initial = session.setup_request().unwrap();
        for attempt in 1..=MNTC {
            let retry = session.on_timeout(Tp20Timeout::SetupResponse).unwrap();
            assert_eq!(retry, initial, "attempt {attempt}");
            assert_eq!(session.setup_attempt_count(), attempt);
            assert_eq!(session.state(), TesterState::AwaitingSetupResponse);
        }
        assert_eq!(
            session.on_timeout(Tp20Timeout::SetupResponse),
            Err(Tp20Error::RetryLimitExceeded {
                context: "setup response",
                count: MNTC + 1,
                max: MNTC,
            })
        );
        assert_eq!(session.state(), TesterState::Disconnected);
        assert!(matches!(
            session.on_timeout(Tp20Timeout::SetupResponse),
            Err(Tp20Error::InvalidState(_))
        ));

        // Parameter negotiation retries use the same MNTC counter and stop
        // with a closed channel after the 11th timeout.
        let mut session = TesterSession::new(DEFAULT_DEST);
        session.setup_request().unwrap();
        let response = Tp20CanFrame::new(
            0x201,
            [0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01],
        )
        .unwrap();
        let step = session.on_frame(&response).unwrap();
        let params_req = step.outbound[0].clone();
        assert_eq!(&params_req.data[..2], &[0xA0, 0x0F]);
        for attempt in 1..=MNTC {
            assert_eq!(
                session.on_timeout(Tp20Timeout::ParametersResponse).unwrap(),
                params_req
            );
            assert_eq!(session.setup_attempt_count(), attempt);
        }
        assert_eq!(
            session.on_timeout(Tp20Timeout::ParametersResponse),
            Err(Tp20Error::RetryLimitExceeded {
                context: "parameters response",
                count: MNTC + 1,
                max: MNTC,
            })
        );
        assert_eq!(session.state(), TesterState::Disconnected);
    }

    #[test]
    fn ack_timeout_retries_and_rnr_wait_limits() {
        let mut session = open_ready_for_timeout_tests();
        let sent = session.send_message(&[0x10, 0x89]).unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(session.pending_ack_count(), 1);
        for attempt in 1..=MNT {
            let retry = session.on_timeout(Tp20Timeout::Ack).unwrap();
            assert_eq!(retry, sent[0], "ACK retry {attempt}");
            assert_eq!(session.ack_timeout_count(), attempt);
            assert_eq!(session.state(), TesterState::Ready);
        }
        assert_eq!(
            session.on_timeout(Tp20Timeout::Ack),
            Err(Tp20Error::RetryLimitExceeded {
                context: "ACK",
                count: MNT + 1,
                max: MNT,
            })
        );
        assert_eq!(session.state(), TesterState::Disconnected);
        assert_eq!(session.pending_ack_count(), 0);

        // RNR (0x9?) returns wait_ms=T_WAIT_MS, allows up to MNTB blocks, then
        // closes on the 6th; a ready ACK in between resets the counters.
        let mut session = open_ready_for_timeout_tests();
        session.send_message(&[0x21, 0x01]).unwrap();
        for rnr in 1..=MNTB {
            let step = session
                .on_frame(&Tp20CanFrame::new(0x300, [0x91]).unwrap())
                .unwrap();
            assert_eq!(
                step.ack,
                Some(AckResult {
                    sequence: 1,
                    ready: false
                })
            );
            assert_eq!(step.wait_ms, Some(T_WAIT_MS));
            assert_eq!(step.outbound, Vec::new());
            assert_eq!(session.rnr_count(), rnr);
            assert_eq!(session.state(), TesterState::Ready);
        }
        assert_eq!(
            session.on_frame(&Tp20CanFrame::new(0x300, [0x91]).unwrap()),
            Err(Tp20Error::RnrLimitExceeded {
                count: MNTB + 1,
                max: MNTB,
            })
        );
        assert_eq!(session.state(), TesterState::Disconnected);

        let mut session = open_ready_for_timeout_tests();
        session.send_message(&[0x21, 0x01]).unwrap();
        for _ in 0..3 {
            let step = session
                .on_frame(&Tp20CanFrame::new(0x300, [0x91]).unwrap())
                .unwrap();
            assert_eq!(step.wait_ms, Some(T_WAIT_MS));
        }
        let step = session
            .on_frame(&Tp20CanFrame::new(0x300, [0xB1]).unwrap())
            .unwrap();
        assert_eq!(
            step.ack,
            Some(AckResult {
                sequence: 1,
                ready: true
            })
        );
        assert_eq!(session.rnr_count(), 0);
        assert_eq!(session.ack_timeout_count(), 0);
        assert_eq!(session.pending_ack_count(), 0);
    }

    #[test]
    fn keepalive_poll_interval_and_channel_test_reply() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        assert_eq!(session.poll_keepalive(T_CT_AKTIV_MS + 1).unwrap(), None);
        let setup = session.setup_request().unwrap();
        assert_eq!(setup.can_id, CAN_ID_SETUP_REQUEST);
        assert_eq!(session.poll_keepalive(T_CT_AKTIV_MS + 1).unwrap(), None);

        let mut session = open_ready_for_timeout_tests();
        assert_eq!(session.poll_keepalive(T_CT_AKTIV_MS - 1).unwrap(), None);
        assert_eq!(session.idle_ms(), T_CT_AKTIV_MS - 1);
        let keepalive = session.poll_keepalive(1).unwrap().expect("A3 due");
        assert_eq!(keepalive.can_id, 0x740);
        assert_eq!(keepalive.data, vec![0xA3]);
        assert_eq!(session.idle_ms(), 0);
        assert_eq!(session.poll_keepalive(10).unwrap(), None);

        // An incoming channel test resets idle and is answered on the TX ID.
        assert_eq!(session.poll_keepalive(600).unwrap(), None);
        let step = session
            .on_frame(&Tp20CanFrame::new(0x300, [0xA3]).unwrap())
            .unwrap();
        assert_eq!(step.outbound.len(), 1);
        assert_eq!(step.outbound[0].can_id, 0x740);
        assert_eq!(step.outbound[0].data, vec![0xA3]);
        assert_eq!(session.idle_ms(), 0);
        assert_eq!(session.poll_keepalive(999).unwrap(), None);
        assert_eq!(session.poll_keepalive(1).unwrap().unwrap().data, vec![0xA3]);
        assert_eq!(timing_ms(0x8A), 100);
        assert_eq!(timing_ms(0x4A), 10);
    }

    #[test]
    fn ack_control_roundtrip_and_unknown_frames() {
        let ack = AckFrame::decode(&[0xB1]).unwrap();
        assert_eq!(ack, AckFrame::new(1, true));
        assert_eq!(ack.encode().unwrap(), vec![0xB1]);
        let rnr = AckFrame::decode(&[0x95]).unwrap();
        assert_eq!(rnr, AckFrame::new(5, false));
        assert_eq!(rnr.encode().unwrap(), vec![0x95]);
        assert_eq!(
            decode_frame(&[0xB2]).unwrap(),
            Tp20Frame::Ack(AckFrame::new(2, true))
        );
        assert!(matches!(
            AckFrame::decode(&[0x01]),
            Err(Tp20Error::UnexpectedFrame(_))
        ));
        assert!(matches!(
            decode_frame(&[0xB1, 0x00]),
            Err(Tp20Error::Malformed(_))
        ));

        for control in [
            ControlFrame::ChannelTest,
            ControlFrame::Break,
            ControlFrame::Disconnect,
        ] {
            let encoded = control.encode();
            assert_eq!(decode_frame(&encoded).unwrap(), Tp20Frame::Control(control));
            assert_eq!(ControlFrame::from_opcode(control.opcode()), Some(control));
        }
        assert_eq!(
            decode_frame(&[0xA8]).unwrap(),
            Tp20Frame::Control(ControlFrame::Disconnect)
        );
        assert_eq!(
            AckFrame::new(16, true).encode(),
            Err(Tp20Error::Malformed("ACK sequence exceeds 4 bits"))
        );

        // Unknown and malformed frames return explicit errors.
        assert_eq!(
            decode_frame(&[0xE0]),
            Err(Tp20Error::UnknownFrame {
                first_byte: 0xE0,
                len: 1
            })
        );
        assert!(matches!(decode_frame(&[]), Err(Tp20Error::Malformed(_))));
        assert!(matches!(
            decode_frame(&[0xA8, 0x00]),
            Err(Tp20Error::Malformed(_))
        ));
        assert!(matches!(
            decode_frame(&[0xA0, 0x00, 0x00, 0x00, 0x00, 0x00]),
            Err(Tp20Error::BlockSizeOutOfRange(0))
        ));
    }

    #[test]
    fn segment_message_matches_reference_frames() {
        // Single-frame startDiagnosticSession request: 10 00 02 10 89.
        let frames = segment_message(&[0x10, 0x89], 0, DEFAULT_BLOCK_SIZE).unwrap();
        assert_eq!(
            frames,
            vec![DataFrame {
                opcode: DataOpcode::WaitAckLast,
                sequence: 0,
                payload: vec![0x00, 0x02, 0x10, 0x89],
            }]
        );
        assert_eq!(
            frames[0].encode().unwrap(),
            vec![0x10, 0x00, 0x02, 0x10, 0x89]
        );

        // 26-byte readDataByLocalIdentifier response: 0x21..0x14 sequence 1..4.
        let response = [
            0x61, 0x01, 0x01, 0x00, 0x00, 0x27, 0x00, 0x00, 0x22, 0x00, 0x80, 0x1A, 0x32, 0x4B,
            0x25, 0x02, 0x7A, 0x25, 0x00, 0x00, 0x25, 0x00, 0x00, 0x25, 0x00, 0x00,
        ];
        assert_eq!(response.len(), 26);
        let frames = segment_message(&response, 1, DEFAULT_BLOCK_SIZE).unwrap();
        let raw: Vec<Vec<u8>> = frames.iter().map(|f| f.encode().unwrap()).collect();
        assert_eq!(
            raw,
            vec![
                vec![0x21, 0x00, 0x1A, 0x61, 0x01, 0x01, 0x00, 0x00],
                vec![0x22, 0x27, 0x00, 0x00, 0x22, 0x00, 0x80, 0x1A],
                vec![0x23, 0x32, 0x4B, 0x25, 0x02, 0x7A, 0x25, 0x00],
                vec![0x14, 0x00, 0x25, 0x00, 0x00, 0x25, 0x00, 0x00],
            ]
        );
        assert_eq!(
            frames.iter().map(|f| f.sequence).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(
            frames.iter().map(|f| f.opcode).collect::<Vec<_>>(),
            vec![
                DataOpcode::NoAckMore,
                DataOpcode::NoAckMore,
                DataOpcode::NoAckMore,
                DataOpcode::WaitAckLast,
            ]
        );

        // Block boundary frame requests an ACK with WaitAckMore.
        let frames = segment_message(&[0u8; 20], 0, 2).unwrap();
        assert_eq!(
            frames.iter().map(|f| f.opcode).collect::<Vec<_>>(),
            vec![
                DataOpcode::NoAckMore,
                DataOpcode::WaitAckMore,
                DataOpcode::NoAckMore,
                DataOpcode::WaitAckLast,
            ]
        );
        assert_eq!(
            segment_message(&[], 0, 1).unwrap()[0].payload,
            vec![0x00, 0x00]
        );
        assert_eq!(
            segment_message(&[0], 0, 0),
            Err(Tp20Error::BlockSizeOutOfRange(0))
        );
        assert!(matches!(
            segment_message(&[0], 16, 1),
            Err(Tp20Error::Malformed(_))
        ));
        let oversized = vec![0u8; MAX_MESSAGE_LEN + 1];
        assert_eq!(
            segment_message(&oversized, 0, 1),
            Err(Tp20Error::PayloadTooLong {
                len: MAX_MESSAGE_LEN + 1,
                max: MAX_MESSAGE_LEN,
            })
        );
    }

    #[test]
    fn malformed_decode_never_panics() {
        // Exhaustive single-byte inputs plus representative multi-byte shapes.
        for first in 0..=u8::MAX {
            let _ = decode_frame(&[first]);
            let _ = DataFrame::decode(&[first]);
            let _ = AckFrame::decode(&[first]);
            let _ = SetupRequest::decode(&[first]);
            let _ = SetupResponse::decode(&[first]);
            let _ = ChannelParameters::decode_request(&[first]);
            let _ = ChannelParameters::decode_response(&[first]);
            for extra_len in 0..=8 {
                let mut data = vec![0u8; extra_len];
                if !data.is_empty() {
                    data[0] = first;
                }
                let _ = decode_frame(&data);
                let _ = Tp20Frame::decode(&data);
            }
        }
        for byte in 0..=u8::MAX {
            let _ = timing_tenths_ms(byte);
            let _ = ChannelIdField::decode(byte, byte);
        }
        assert!(Tp20CanFrame::new(0x800, vec![0x10]).is_err());
        assert!(Tp20CanFrame::new(0x200, Vec::new()).is_err());
        assert!(Tp20CanFrame::new(0x200, vec![0; 9]).is_err());
    }

    #[test]
    fn session_handles_arbitrary_frames_without_panicking() {
        let mut opening = TesterSession::new(DEFAULT_DEST);
        assert!(opening.setup_request().is_ok());
        for byte in 0..=u8::MAX {
            let frame = Tp20CanFrame::new(0x201, vec![byte]).unwrap();
            let _ = opening.on_frame(&frame);
        }

        let mut ready = TesterSession::new(DEFAULT_DEST);
        assert!(ready.setup_request().is_ok());
        let setup_response =
            Tp20CanFrame::new(0x201, vec![0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01]).unwrap();
        assert!(ready.on_frame(&setup_response).is_ok());
        let params_response =
            Tp20CanFrame::new(0x300, vec![0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]).unwrap();
        assert!(ready.on_frame(&params_response).is_ok());

        for first in 0..=u8::MAX {
            for len in 1..=MAX_CAN_DATA_LEN {
                let mut data = vec![0u8; len];
                data[0] = first;
                let frame = Tp20CanFrame::new(0x300, data).unwrap();
                let _ = ready.on_frame(&frame);
            }
        }

        let mut disconnected = TesterSession::new(DEFAULT_DEST);
        for can_id in [0x200u16, 0x201, 0x300, 0x740, 0x7FF] {
            for len in 1..=MAX_CAN_DATA_LEN {
                let frame = Tp20CanFrame::new(can_id, vec![0xA8; len]).unwrap();
                let _ = disconnected.on_frame(&frame);
            }
        }
    }

    #[test]
    fn session_state_and_error_paths() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        assert_eq!(session.state(), TesterState::Closed);
        assert!(matches!(
            session.on_frame(&Tp20CanFrame::new(0x201, vec![0x00]).unwrap()),
            Err(Tp20Error::InvalidState(_))
        ));
        assert!(matches!(
            session.disconnect(),
            Err(Tp20Error::InvalidState(_))
        ));

        let setup = session.setup_request().unwrap();
        assert_eq!(setup.can_id, 0x200);
        assert!(matches!(
            session.setup_request(),
            Err(Tp20Error::InvalidState(_))
        ));
        assert_eq!(session.state(), TesterState::AwaitingSetupResponse);

        // Wrong CAN ID on setup response.
        assert_eq!(
            session.on_frame(&Tp20CanFrame::new(0x202, vec![0u8; 7]).unwrap()),
            Err(Tp20Error::UnexpectedCanId {
                expected: 0x201,
                actual: 0x202
            })
        );
        let setup_response =
            Tp20CanFrame::new(0x201, vec![0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01]).unwrap();
        let step = session.on_frame(&setup_response).unwrap();
        assert_eq!(step.outbound.len(), 1);
        assert_eq!(step.outbound[0].can_id, 0x740);
        assert_eq!(
            step.outbound[0].data,
            vec![0xA0, 0x0F, 0x8A, 0xFF, 0x32, 0xFF]
        );
        assert_eq!(
            session.can_ids().unwrap(),
            TesterCanIds {
                setup_request: 0x200,
                setup_response: 0x201,
                tester_tx: 0x740,
                tester_rx: 0x300,
            }
        );

        let params = Tp20CanFrame::new(0x300, vec![0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]).unwrap();
        let step = session.on_frame(&params).unwrap();
        assert!(step.outbound.is_empty());
        assert_eq!(session.state(), TesterState::Ready);
        assert_eq!(
            session.negotiated_parameters().unwrap().block_size,
            DEFAULT_BLOCK_SIZE
        );

        let sent = session.send_message(&[0x21, 0x01]).unwrap();
        assert_eq!(sent.len(), 1);
        // Cannot send again before ACK.
        assert!(matches!(
            session.send_message(&[0x21, 0x01]),
            Err(Tp20Error::InvalidState(_))
        ));
        // Wrong ACK sequence.
        let wrong_ack = Tp20CanFrame::new(0x300, vec![0xB9]).unwrap();
        assert_eq!(
            session.on_frame(&wrong_ack),
            Err(Tp20Error::SequenceMismatch {
                expected: 1,
                actual: 9
            })
        );
        // RNR leaves the ACK pending; ready ACK clears it.
        let rnr = Tp20CanFrame::new(0x300, vec![0x91]).unwrap();
        let step = session.on_frame(&rnr).unwrap();
        assert_eq!(
            step.ack,
            Some(AckResult {
                sequence: 1,
                ready: false
            })
        );
        let ack = Tp20CanFrame::new(0x300, vec![0xB1]).unwrap();
        let step = session.on_frame(&ack).unwrap();
        assert_eq!(
            step.ack,
            Some(AckResult {
                sequence: 1,
                ready: true
            })
        );
        assert!(session.send_message(&[0x10, 0x89]).is_ok());

        // Clear the ACK for the second send, then reject a stray ACK when the
        // pending queue is empty.
        let ack2 = Tp20CanFrame::new(0x300, vec![0xB2]).unwrap();
        let step = session.on_frame(&ack2).unwrap();
        assert_eq!(
            step.ack,
            Some(AckResult {
                sequence: 2,
                ready: true
            })
        );
        let stray = Tp20CanFrame::new(0x300, vec![0xB3]).unwrap();
        assert!(matches!(
            session.on_frame(&stray),
            Err(Tp20Error::UnexpectedFrame(_))
        ));
    }
}
