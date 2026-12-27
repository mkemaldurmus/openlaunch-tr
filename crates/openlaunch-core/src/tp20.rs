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

use crate::transport::{Error as TransportError, SafetyMode};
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

// ---------------------------------------------------------------------------
// Read-only KWP2000 over TP2.0 helpers, in-process ECU simulator and driver
// ---------------------------------------------------------------------------

/// KWP2000 ReadEcuIdentification (`0x1A`) identifiers sent by `tp20-ident`,
/// paired with their JSON field names.
pub const TP20_IDENT_REQUESTS: [(u8, &str); 7] = [
    (0x80, "ecu_identification"),
    (0x87, "part_number"),
    (0x90, "vin"),
    (0x91, "hardware_number"),
    (0x94, "software_number"),
    (0x95, "software_version"),
    (0x96, "engine_code"),
];

/// Default number of `Ok(None)` receive polls while waiting for an ECU
/// response message before reporting [`TransportError::Timeout`].
pub const RESPONSE_TIMEOUT_POLLS: u32 = 3;
/// Maximum unrelated CAN frames skipped while waiting for a TP2.0 frame.
pub const MAX_IGNORED_FRAMES: u32 = 256;

/// Field name for a KWP2000 identification identifier, if known.
pub fn ident_field_name(ident: u8) -> Option<&'static str> {
    TP20_IDENT_REQUESTS
        .iter()
        .find(|(id, _)| *id == ident)
        .map(|(_, name)| *name)
}

/// Whether a KWP2000 request is allowed by the TP2.0 read-only CLI path.
///
/// Simulation allows any non-empty request (mirroring [`SafetyMode::allows`]);
/// every real tier is fail-closed and permits only read-class services: `0x18`
/// (ReadDTCByStatus), `0x1A` (ReadEcuIdentification), `0x21`
/// (ReadDataByLocalIdentifier), `0x3E` (TesterPresent), and `0x10` only with
/// default (`0x01`) or extended (`0x03`) reading session subfunctions.
/// Programming session `0x10 0x02`, DTC clear `0x14`, SecurityAccess `0x27`,
/// WriteData `0x2E`, RoutineControl `0x31` and all other writes are blocked.
pub fn kwp_request_allowed(mode: SafetyMode, request: &[u8]) -> bool {
    let Some(&sid) = request.first() else {
        return false;
    };
    if mode == SafetyMode::Simulation {
        return true;
    }
    match sid {
        0x18 | 0x1A | 0x21 | 0x3E => true,
        0x10 => matches!(request.get(1), Some(0x01 | 0x03)),
        _ => false,
    }
}

/// Enforce [`kwp_request_allowed`], returning [`TransportError::Blocked`]
/// before any frame is built or transmitted.
pub fn check_kwp_request(mode: SafetyMode, request: &[u8]) -> Result<(), TransportError> {
    if kwp_request_allowed(mode, request) {
        return Ok(());
    }
    let detail = match request.first() {
        None => "empty KWP request".to_string(),
        Some(&0x10) => format!(
            "KWP service 0x10 subfunction {}",
            request
                .get(1)
                .map(|sub| format!("0x{sub:02X}"))
                .unwrap_or_else(|| "(missing)".to_string())
        ),
        Some(sid) => format!("KWP service 0x{sid:02X}"),
    };
    Err(TransportError::Blocked(format!(
        "{detail} is blocked in {} mode; the TP2.0 CLI path is read-only (allowed: 0x18/0x1A/0x21/0x3E and 0x10 0x01/0x03)",
        mode.as_str()
    )))
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

fn decode_identification_text(raw: &[u8]) -> String {
    let mut end = raw.len();
    while end > 0 && matches!(raw[end - 1], 0x00 | 0xFF | b' ') {
        end -= 1;
    }
    let mut text = String::with_capacity(end);
    for &byte in &raw[..end] {
        if byte == 0 {
            text.push(' ');
        } else if (0x20..=0x7E).contains(&byte) {
            text.push(byte as char);
        } else {
            text.push('.');
        }
    }
    text.trim().to_string()
}

/// Parsed positive KWP2000 ReadEcuIdentification (`0x1A`) response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tp20Identification {
    pub id: u8,
    pub name: &'static str,
    pub text: String,
    pub raw: Vec<u8>,
}

/// Parse a KWP2000 ReadEcuIdentification positive response
/// `[0x5A, ident_id, data...]`.
pub fn parse_read_ecu_identification(
    response: &[u8],
) -> Result<Tp20Identification, TransportError> {
    if response.first() == Some(&0x7F) {
        let service = response.get(1).copied().unwrap_or(0x1A);
        let code = response.get(2).copied().unwrap_or(0);
        return Err(TransportError::Nrc { service, code });
    }
    if response.len() < 2 || response[0] != 0x5A {
        return Err(TransportError::Protocol(format!(
            "unexpected KWP ReadEcuIdentification response: {}",
            hex_bytes(response)
        )));
    }
    let id = response[1];
    let raw = response[2..].to_vec();
    Ok(Tp20Identification {
        id,
        name: ident_field_name(id).unwrap_or("unknown"),
        text: decode_identification_text(&raw),
        raw,
    })
}

/// Parsed KWP2000 ReadDiagnosticTroubleCodesByStatus (`0x18`) record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tp20Dtc {
    pub raw_code: [u8; 2],
    pub code: String,
    pub status: u8,
}

/// Decode KWP2000 DTC status byte bits (ISO 14230-3 / SAE J2012).
pub fn dtc_status_names(status: u8) -> Vec<&'static str> {
    const BITS: [(u8, &str); 8] = [
        (0x01, "test_failed"),
        (0x02, "test_failed_this_operation_cycle"),
        (0x04, "pending"),
        (0x08, "confirmed"),
        (0x10, "test_not_completed_since_last_clear"),
        (0x20, "test_failed_since_last_clear"),
        (0x40, "test_not_completed_this_operation_cycle"),
        (0x80, "warning_indicator_requested"),
    ];
    BITS.iter()
        .filter(|(mask, _)| status & mask != 0)
        .map(|(_, name)| *name)
        .collect()
}

/// Parse a KWP2000 ReadDiagnosticTroubleCodesByStatus positive response:
/// `[0x58, count, (dtc_hi, dtc_lo, status) * count]`.
pub fn parse_dtc_by_status_response(
    response: &[u8],
) -> Result<Vec<Tp20Dtc>, TransportError> {
    if response.first() == Some(&0x7F) {
        let service = response.get(1).copied().unwrap_or(0x18);
        let code = response.get(2).copied().unwrap_or(0);
        return Err(TransportError::Nrc { service, code });
    }
    if response.len() < 2 || response[0] != 0x58 {
        return Err(TransportError::Protocol(format!(
            "unexpected KWP ReadDTCByStatus response: {}",
            hex_bytes(response)
        )));
    }
    let reported = usize::from(response[1]);
    let records = &response[2..];
    if records.len() < reported.saturating_mul(3) {
        return Err(TransportError::Protocol(format!(
            "KWP ReadDTCByStatus response truncated: reported {reported} DTCs, {} payload bytes",
            records.len()
        )));
    }
    let mut dtcs = Vec::with_capacity(reported);
    for chunk in records.as_chunks::<3>().0.iter().take(reported) {
        dtcs.push(Tp20Dtc {
            raw_code: [chunk[0], chunk[1]],
            code: crate::dtc::decode_sae(chunk[0], chunk[1]),
            status: chunk[2],
        });
    }
    Ok(dtcs)
}

/// Parameters the in-process TP2.0 ECU simulator answers with (matching the
/// MIT reference vector response: block size 15, T1 0x8A, T3 0x4A).
pub const SIM_PARAMETERS: ChannelParameters = ChannelParameters {
    block_size: 0x0F,
    t1: 0x8A,
    t2: 0xFF,
    t3: 0x4A,
    t4: 0xFF,
};

/// Simulated KWP identification values for `0x1A` identifiers.
pub fn sim_ident_value(id: u8) -> Option<&'static str> {
    match id {
        0x80 => Some("OPENLAUNCH TP20 SIM ECU"),
        0x87 => Some("SIM-PN-0001"),
        0x90 => Some("OPENLAUNCHSIMVIN1"),
        0x91 => Some("HW-SIM-01"),
        0x94 => Some("SW-SIM-01"),
        0x95 => Some("SW-VER-1.0"),
        0x96 => Some("SIM-ENGINE"),
        _ => None,
    }
}

/// Simulated DTCs (SAE code, status) returned by the in-process ECU simulator.
pub const SIM_DTCS: [(&str, u8); 3] = [("P0101", 0x2F), ("P0300", 0x24), ("C1234", 0x08)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EcuSimPhase {
    Closed,
    AwaitingParameters,
    Ready,
    Disconnected,
}

/// Deterministic in-process TP2.0 ECU simulator built from the public codec.
///
/// It mirrors the reference vector responder: `0x200` setup request ->
/// `0x200 + dest` setup response (`0x300`/`0x740`), parameter negotiation on
/// `0x740` -> `0x300`, per-block data ACKs, ACK-gated multi-frame responses,
/// and KWP2000 read-only handlers for `0x1A`, `0x18`, `0x10 0x01/0x03`, and
/// `0x3E`. No hardware, clock, or background thread is used.
pub struct Tp20EcuSim {
    dest: u8,
    phase: EcuSimPhase,
    negotiated: Option<ChannelParameters>,
    rx_buffer: Vec<u8>,
    rx_declared_len: Option<usize>,
    rx_expected_seq: Option<u8>,
    tx_sequence: u8,
    queued_response: VecDeque<Tp20CanFrame>,
    awaiting_ack: Option<u8>,
    outbox: VecDeque<Tp20CanFrame>,
    handled_requests: Vec<Vec<u8>>,
}

impl Tp20EcuSim {
    pub fn new(dest: u8) -> Self {
        Self {
            dest,
            phase: EcuSimPhase::Closed,
            negotiated: None,
            rx_buffer: Vec::new(),
            rx_declared_len: None,
            rx_expected_seq: None,
            tx_sequence: 0,
            queued_response: VecDeque::new(),
            awaiting_ack: None,
            outbox: VecDeque::new(),
            handled_requests: Vec::new(),
        }
    }

    pub const fn dest(&self) -> u8 {
        self.dest
    }

    /// KWP requests decoded by the simulator so far, in arrival order.
    pub fn handled_requests(&self) -> &[Vec<u8>] {
        &self.handled_requests
    }

    /// Feed one tester CAN frame into the simulated ECU.
    pub fn receive_frame(&mut self, frame: &Tp20CanFrame) -> Result<(), Tp20Error> {
        if frame.can_id == CAN_ID_SETUP_REQUEST {
            let request = SetupRequest::decode(&frame.data)?;
            if request.dest != self.dest {
                return Ok(());
            }
            let response = SetupResponse {
                dest: 0x00,
                tx_id: ChannelIdField::new(DEFAULT_RX_ID, true),
                rx_id: ChannelIdField::new(DEFAULT_TX_ID, true),
                app_type: APP_TYPE_KWP,
            };
            let can_id = CAN_ID_SETUP_RESPONSE_BASE + u16::from(self.dest);
            self.outbox
                .push_back(Tp20CanFrame::new(can_id, response.encode()?)?);
            self.phase = EcuSimPhase::AwaitingParameters;
            self.reset_rx();
            self.queued_response.clear();
            self.awaiting_ack = None;
            self.tx_sequence = 0;
            return Ok(());
        }
        if frame.can_id != DEFAULT_TX_ID {
            return Ok(());
        }
        match self.phase {
            EcuSimPhase::Closed | EcuSimPhase::Disconnected => Ok(()),
            EcuSimPhase::AwaitingParameters => {
                let request = ChannelParameters::decode_request(&frame.data)?;
                let negotiated = ChannelParameters {
                    block_size: request.block_size.min(SIM_PARAMETERS.block_size),
                    ..SIM_PARAMETERS
                };
                self.negotiated = Some(negotiated);
                self.phase = EcuSimPhase::Ready;
                self.outbox.push_back(Tp20CanFrame::new(
                    DEFAULT_RX_ID,
                    SIM_PARAMETERS.encode_response()?,
                )?);
                Ok(())
            }
            EcuSimPhase::Ready => {
                let parsed = decode_open_channel_frame(&frame.data)?;
                match parsed {
                    Tp20Frame::Data(data) => self.on_data_frame(&data),
                    Tp20Frame::Ack(ack) => self.on_ack_frame(ack),
                    Tp20Frame::Control(ControlFrame::Disconnect) => {
                        self.phase = EcuSimPhase::Disconnected;
                        self.awaiting_ack = None;
                        self.queued_response.clear();
                        self.reset_rx();
                        Ok(())
                    }
                    Tp20Frame::Control(ControlFrame::ChannelTest) => {
                        self.outbox.push_back(Tp20CanFrame::new(
                            DEFAULT_RX_ID,
                            ControlFrame::ChannelTest.encode(),
                        )?);
                        Ok(())
                    }
                    Tp20Frame::Control(ControlFrame::Break) => {
                        self.reset_rx();
                        Ok(())
                    }
                    _ => Err(Tp20Error::UnexpectedFrame(
                        "unexpected TP2.0 frame on simulator data channel",
                    )),
                }
            }
        }
    }

    /// Drain frames the simulated ECU wants to send to the tester.
    pub fn take_outbound(&mut self) -> Vec<Tp20CanFrame> {
        self.outbox.drain(..).collect()
    }

    fn reset_rx(&mut self) {
        self.rx_buffer.clear();
        self.rx_declared_len = None;
        self.rx_expected_seq = None;
    }

    fn pump_response(&mut self) -> Result<(), Tp20Error> {
        while self.awaiting_ack.is_none() {
            let Some(frame) = self.queued_response.pop_front() else {
                break;
            };
            let data = DataFrame::decode(&frame.data)?;
            if data.opcode.wants_ack() {
                self.awaiting_ack = Some((data.sequence + 1) & 0x0F);
            }
            self.outbox.push_back(frame);
        }
        Ok(())
    }

    fn on_ack_frame(&mut self, ack: AckFrame) -> Result<(), Tp20Error> {
        match self.awaiting_ack {
            Some(expected) if expected != ack.sequence => Err(Tp20Error::SequenceMismatch {
                expected,
                actual: ack.sequence,
            }),
            Some(_) if ack.ready => {
                self.awaiting_ack = None;
                self.pump_response()
            }
            _ => Ok(()),
        }
    }

    fn on_data_frame(&mut self, data: &DataFrame) -> Result<(), Tp20Error> {
        if let Some(expected) = self.rx_expected_seq {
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
        if data.opcode.wants_ack() {
            let ack = AckFrame::new((data.sequence + 1) & 0x0F, true);
            self.outbox
                .push_back(Tp20CanFrame::new(DEFAULT_RX_ID, ack.encode()?)?);
        }
        if complete {
            let request = self.rx_buffer[..declared].to_vec();
            self.rx_buffer.clear();
            self.rx_declared_len = None;
            self.rx_expected_seq = None;
            self.handled_requests.push(request.clone());
            if let Some(response) = self.handle_kwp(&request) {
                let block_size = self
                    .negotiated
                    .map(|params| params.block_size)
                    .unwrap_or(DEFAULT_BLOCK_SIZE);
                let frames = segment_message(&response, self.tx_sequence, block_size)?;
                if let Some(last) = frames.last() {
                    self.tx_sequence = (last.sequence + 1) & 0x0F;
                }
                for frame in frames {
                    self.queued_response
                        .push_back(Tp20CanFrame::new(DEFAULT_RX_ID, frame.encode()?)?);
                }
                self.pump_response()?;
            }
        } else {
            self.rx_expected_seq = Some((data.sequence + 1) & 0x0F);
        }
        Ok(())
    }

    fn handle_kwp(&self, request: &[u8]) -> Option<Vec<u8>> {
        let sid = *request.first()?;
        match sid {
            0x1A => {
                let id = request.get(1).copied().unwrap_or(0);
                Some(match sim_ident_value(id) {
                    Some(value) => {
                        let mut response = vec![0x5A, id];
                        response.extend_from_slice(value.as_bytes());
                        response
                    }
                    None => vec![0x7F, 0x1A, 0x12],
                })
            }
            0x18 => {
                let mut response = vec![0x58, SIM_DTCS.len() as u8];
                for (code, status) in SIM_DTCS {
                    let [hi, lo] = crate::dtc::encode_sae(code).unwrap_or([0x00, 0x00]);
                    response.extend_from_slice(&[hi, lo, status]);
                }
                Some(response)
            }
            0x3E => Some(vec![0x7E, request.get(1).copied().unwrap_or(0)]),
            0x10 => {
                let sub = request.get(1).copied().unwrap_or(0);
                if matches!(sub, 0x01 | 0x03) {
                    Some(vec![0x50, sub])
                } else {
                    Some(vec![0x7F, 0x10, 0x12])
                }
            }
            0x21 => Some(vec![0x7F, 0x21, 0x31]),
            other => Some(vec![0x7F, other, 0x11]),
        }
    }
}

/// Frame-level link used by the TP2.0 read-only driver.
pub trait Tp20Link {
    fn send_frame(&mut self, frame: &Tp20CanFrame) -> Result<(), TransportError>;
    fn recv_frame(&mut self) -> Result<Option<Tp20CanFrame>, TransportError>;
}

/// In-process loopback link between [`TesterSession`] and [`Tp20EcuSim`].
pub struct Tp20SimLink {
    ecu: Tp20EcuSim,
    inbox: VecDeque<Tp20CanFrame>,
    tester_sent: Vec<Tp20CanFrame>,
    tester_received: Vec<Tp20CanFrame>,
}

impl Tp20SimLink {
    pub fn new(dest: u8) -> Self {
        Self {
            ecu: Tp20EcuSim::new(dest),
            inbox: VecDeque::new(),
            tester_sent: Vec::new(),
            tester_received: Vec::new(),
        }
    }

    pub fn tester_sent_frames(&self) -> &[Tp20CanFrame] {
        &self.tester_sent
    }

    pub fn tester_received_frames(&self) -> &[Tp20CanFrame] {
        &self.tester_received
    }

    pub fn ecu(&self) -> &Tp20EcuSim {
        &self.ecu
    }
}

impl Tp20Link for Tp20SimLink {
    fn send_frame(&mut self, frame: &Tp20CanFrame) -> Result<(), TransportError> {
        self.tester_sent.push(frame.clone());
        self.ecu
            .receive_frame(frame)
            .map_err(|err| TransportError::Protocol(err.to_string()))?;
        for outbound in self.ecu.take_outbound() {
            self.tester_received.push(outbound.clone());
            self.inbox.push_back(outbound);
        }
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Option<Tp20CanFrame>, TransportError> {
        Ok(self.inbox.pop_front())
    }
}

/// Adapter from a raw-frame [`crate::transport::Transport`] to [`Tp20Link`].
///
/// Frames are sent as 11-bit standard CAN frames (`Frame { id, extended: false,
/// data }`); extended or malformed frames are skipped (bounded) on receive.
pub struct Tp20TransportLink<T: crate::transport::Transport> {
    transport: T,
}

impl<T: crate::transport::Transport> Tp20TransportLink<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn into_inner(self) -> T {
        self.transport
    }
}

impl<T: crate::transport::Transport> Tp20Link for Tp20TransportLink<T> {
    fn send_frame(&mut self, frame: &Tp20CanFrame) -> Result<(), TransportError> {
        let wire = crate::transport::Frame::standard(u32::from(frame.can_id), frame.data.clone());
        self.transport.send(&wire)
    }

    fn recv_frame(&mut self) -> Result<Option<Tp20CanFrame>, TransportError> {
        let mut skipped = 0u32;
        loop {
            match self.transport.recv()? {
                None => return Ok(None),
                Some(wire) => {
                    if wire.extended
                        || wire.id > 0x7FF
                        || wire.data.is_empty()
                        || wire.data.len() > MAX_CAN_DATA_LEN
                    {
                        skipped = skipped.saturating_add(1);
                        if skipped > MAX_IGNORED_FRAMES {
                            return Err(TransportError::Protocol(format!(
                                "too many non-TP2.0 CAN frames (last id 0x{:X}, {} bytes)",
                                wire.id,
                                wire.data.len()
                            )));
                        }
                        continue;
                    }
                    return Ok(Some(Tp20CanFrame {
                        can_id: wire.id as u16,
                        data: wire.data,
                    }));
                }
            }
        }
    }
}

fn tp20_protocol_error(err: Tp20Error) -> TransportError {
    TransportError::Protocol(err.to_string())
}

fn bump_ignored(ignored: &mut u32) -> Result<(), TransportError> {
    *ignored = ignored.saturating_add(1);
    if *ignored > MAX_IGNORED_FRAMES {
        return Err(TransportError::Protocol(format!(
            "too many unrelated CAN frames while waiting for TP2.0 (skipped {MAX_IGNORED_FRAMES})"
        )));
    }
    Ok(())
}

fn send_outbound<L: Tp20Link>(
    link: &mut L,
    frames: &[Tp20CanFrame],
) -> Result<(), TransportError> {
    for frame in frames {
        link.send_frame(frame)?;
    }
    Ok(())
}

/// Open a TP2.0 channel (setup `0x200`, parameter negotiation) and return the
/// negotiated CAN IDs and parameters. Each `Ok(None)` receive poll is treated
/// as a protocol timeout handled through [`TesterSession::on_timeout`].
pub fn open_tp20_channel<L: Tp20Link>(
    session: &mut TesterSession,
    link: &mut L,
) -> Result<(TesterCanIds, ChannelParameters), TransportError> {
    let setup = session
        .setup_request()
        .map_err(tp20_protocol_error)?;
    link.send_frame(&setup)?;
    let mut ignored = 0u32;
    loop {
        match link.recv_frame()? {
            None => {
                let retry = session
                    .on_timeout(Tp20Timeout::SetupResponse)
                    .map_err(tp20_protocol_error)?;
                link.send_frame(&retry)?;
            }
            Some(frame) => {
                if frame.can_id != session.setup_response_can_id() {
                    bump_ignored(&mut ignored)?;
                    continue;
                }
                let step = session.on_frame(&frame).map_err(tp20_protocol_error)?;
                send_outbound(link, &step.outbound)?;
                if session.state() == TesterState::AwaitingParametersResponse {
                    break;
                }
            }
        }
    }

    let rx_id = session
        .can_ids()
        .map(|ids| ids.tester_rx)
        .ok_or_else(|| TransportError::Protocol("TP2.0 channel has no negotiated RX CAN ID".into()))?;
    let mut ignored = 0u32;
    loop {
        match link.recv_frame()? {
            None => {
                let retry = session
                    .on_timeout(Tp20Timeout::ParametersResponse)
                    .map_err(tp20_protocol_error)?;
                link.send_frame(&retry)?;
            }
            Some(frame) => {
                if frame.can_id != rx_id {
                    bump_ignored(&mut ignored)?;
                    continue;
                }
                let step = session.on_frame(&frame).map_err(tp20_protocol_error)?;
                send_outbound(link, &step.outbound)?;
                if session.state() == TesterState::Ready {
                    break;
                }
            }
        }
    }

    let can_ids = session.can_ids().ok_or_else(|| {
        TransportError::Protocol("TP2.0 channel has no negotiated CAN IDs".into())
    })?;
    let parameters = session.negotiated_parameters().ok_or_else(|| {
        TransportError::Protocol("TP2.0 channel parameters were not negotiated".into())
    })?;
    Ok((can_ids, parameters))
}

fn wait_for_ack<L: Tp20Link>(
    session: &mut TesterSession,
    link: &mut L,
    expected_seq: u8,
) -> Result<Option<Vec<u8>>, TransportError> {
    let rx_id = session.can_ids().map(|ids| ids.tester_rx).ok_or_else(|| {
        TransportError::Protocol("TP2.0 channel has no negotiated RX CAN ID".into())
    })?;
    let mut ignored = 0u32;
    loop {
        match link.recv_frame()? {
            None => {
                let retry = session
                    .on_timeout(Tp20Timeout::Ack)
                    .map_err(tp20_protocol_error)?;
                link.send_frame(&retry)?;
            }
            Some(frame) => {
                if frame.can_id != rx_id {
                    bump_ignored(&mut ignored)?;
                    continue;
                }
                let step = session.on_frame(&frame).map_err(tp20_protocol_error)?;
                send_outbound(link, &step.outbound)?;
                if let Some(message) = step.message {
                    return Ok(Some(message));
                }
                if let Some(ack) = step.ack {
                    if ack.ready && ack.sequence == expected_seq {
                        return Ok(None);
                    }
                }
            }
        }
    }
}

fn wait_for_response<L: Tp20Link>(
    session: &mut TesterSession,
    link: &mut L,
) -> Result<Vec<u8>, TransportError> {
    let rx_id = session.can_ids().map(|ids| ids.tester_rx).ok_or_else(|| {
        TransportError::Protocol("TP2.0 channel has no negotiated RX CAN ID".into())
    })?;
    let mut ignored = 0u32;
    let mut empty_polls = 0u32;
    loop {
        match link.recv_frame()? {
            None => {
                empty_polls = empty_polls.saturating_add(1);
                if empty_polls > RESPONSE_TIMEOUT_POLLS {
                    return Err(TransportError::Timeout);
                }
            }
            Some(frame) => {
                if frame.can_id != rx_id {
                    bump_ignored(&mut ignored)?;
                    continue;
                }
                empty_polls = 0;
                let step = session.on_frame(&frame).map_err(tp20_protocol_error)?;
                send_outbound(link, &step.outbound)?;
                if let Some(message) = step.message {
                    return Ok(message);
                }
            }
        }
    }
}

/// Send one KWP2000 request over an open TP2.0 channel and return the raw KWP
/// response payload. The read-only [`SafetyMode`] gate runs before any frame
/// is sent, and transport errors propagate unchanged.
pub fn send_tp20_kwp_request<L: Tp20Link>(
    session: &mut TesterSession,
    link: &mut L,
    mode: SafetyMode,
    request: &[u8],
) -> Result<Vec<u8>, TransportError> {
    check_kwp_request(mode, request)?;
    let frames = session
        .send_message(request)
        .map_err(tp20_protocol_error)?;
    for frame in &frames {
        link.send_frame(frame)?;
        let data = DataFrame::decode(&frame.data).map_err(tp20_protocol_error)?;
        if data.opcode.wants_ack() {
            let expected = (data.sequence + 1) & 0x0F;
            if let Some(message) = wait_for_ack(session, link, expected)? {
                return Ok(message);
            }
        }
    }
    wait_for_response(session, link)
}

/// Best-effort TP2.0 disconnect (`0xA8`) when the channel is Ready.
pub fn close_tp20_channel<L: Tp20Link>(session: &mut TesterSession, link: &mut L) {
    if session.state() == TesterState::Ready {
        if let Ok(frame) = session.disconnect() {
            let _ = link.send_frame(&frame);
        }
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

    #[test]
    fn sim_tp20_link_drives_ident_and_dtc_exchange_with_raw_frames() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        let mut link = Tp20SimLink::new(DEFAULT_DEST);
        let (ids, params) = open_tp20_channel(&mut session, &mut link).unwrap();
        assert_eq!(
            ids,
            TesterCanIds {
                setup_request: 0x200,
                setup_response: 0x201,
                tester_tx: 0x740,
                tester_rx: 0x300,
            }
        );
        assert_eq!(params.block_size, 0x0F);
        assert_eq!((params.t1, params.t3), (0x8A, 0x4A));

        let ident_response = send_tp20_kwp_request(
            &mut session,
            &mut link,
            SafetyMode::RealReadOnly,
            &[0x1A, 0x80],
        )
        .unwrap();
        let ident = parse_read_ecu_identification(&ident_response).unwrap();
        assert_eq!(ident.id, 0x80);
        assert_eq!(ident.name, "ecu_identification");
        assert_eq!(ident.text, "OPENLAUNCH TP20 SIM ECU");
        assert_eq!(ident.raw, b"OPENLAUNCH TP20 SIM ECU".to_vec());

        let dtc_response = send_tp20_kwp_request(
            &mut session,
            &mut link,
            SafetyMode::RealReadOnly,
            &[0x18, 0x02, 0xFF, 0x00],
        )
        .unwrap();
        let dtcs = parse_dtc_by_status_response(&dtc_response).unwrap();
        assert_eq!(
            dtcs.iter()
                .map(|dtc| (dtc.code.as_str(), dtc.status))
                .collect::<Vec<_>>(),
            vec![("P0101", 0x2F), ("P0300", 0x24), ("C1234", 0x08)]
        );
        close_tp20_channel(&mut session, &mut link);
        assert_eq!(session.state(), TesterState::Disconnected);
        assert_eq!(
            link.ecu().handled_requests(),
            &[vec![0x1A, 0x80], vec![0x18, 0x02, 0xFF, 0x00]]
        );

        let sent = link.tester_sent_frames();
        assert_eq!(
            sent[0],
            Tp20CanFrame::new(
                0x200,
                vec![0x01, 0xC0, 0x00, 0x10, 0x00, 0x03, 0x01]
            )
            .unwrap()
        );
        assert_eq!(
            sent[1],
            Tp20CanFrame::new(0x740, vec![0xA0, 0x0F, 0x8A, 0xFF, 0x32, 0xFF]).unwrap()
        );
        assert_eq!(
            sent[2],
            Tp20CanFrame::new(0x740, vec![0x10, 0x00, 0x02, 0x1A, 0x80]).unwrap()
        );
        // Tester ACKs the ECU's final 0x1A response frame (seq 3 -> B4) and
        // the final DTC response frame (seq 5 -> B6), then sends A8.
        assert!(sent.iter().any(|frame| frame.can_id == 0x740 && frame.data == vec![0xB4]));
        assert!(sent.iter().any(|frame| frame.can_id == 0x740 && frame.data == vec![0xB6]));
        assert_eq!(
            sent.last().unwrap(),
            &Tp20CanFrame::new(0x740, vec![0xA8]).unwrap()
        );

        let received = link.tester_received_frames();
        assert_eq!(
            received[0],
            Tp20CanFrame::new(
                0x201,
                vec![0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01]
            )
            .unwrap()
        );
        assert_eq!(
            received[1],
            Tp20CanFrame::new(0x300, vec![0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]).unwrap()
        );
        // ECU ACKs tester sequence 0 (B1) and sequence 1 (B2) on 0x300.
        assert!(received.iter().any(|frame| frame.can_id == 0x300 && frame.data == vec![0xB1]));
        assert!(received.iter().any(|frame| frame.can_id == 0x300 && frame.data == vec![0xB2]));
        // ECU multi-frame ident response starts on 0x300 with sequence 0.
        assert!(
            received.iter().any(|frame| {
                frame.can_id == 0x300
                    && frame.data.first() == Some(&0x20)
                    && frame.data.get(1..3) == Some(&[0x00, 0x19])
            }),
            "{received:?}"
        );
    }

    struct LoopbackTransport {
        ecu: Tp20EcuSim,
        sent_wire: Vec<crate::transport::Frame>,
        received_wire: Vec<crate::transport::Frame>,
        inbox: VecDeque<crate::transport::Frame>,
    }

    impl LoopbackTransport {
        fn new(dest: u8) -> Self {
            Self {
                ecu: Tp20EcuSim::new(dest),
                sent_wire: Vec::new(),
                received_wire: Vec::new(),
                inbox: VecDeque::new(),
            }
        }
    }

    impl crate::transport::Transport for LoopbackTransport {
        fn send(&mut self, frame: &crate::transport::Frame) -> Result<(), TransportError> {
            assert!(!frame.extended);
            self.sent_wire.push(frame.clone());
            let tp_frame = Tp20CanFrame::new(frame.id as u16, frame.data.clone())
                .map_err(tp20_protocol_error)?;
            self.ecu
                .receive_frame(&tp_frame)
                .map_err(tp20_protocol_error)?;
            for outbound in self.ecu.take_outbound() {
                let wire = crate::transport::Frame::standard(
                    u32::from(outbound.can_id),
                    outbound.data,
                );
                self.received_wire.push(wire.clone());
                self.inbox.push_back(wire);
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<crate::transport::Frame>, TransportError> {
            Ok(self.inbox.pop_front())
        }
    }

    #[test]
    fn transport_link_drives_tp20_exchange_over_raw_frames_both_directions() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        let mut link = Tp20TransportLink::new(LoopbackTransport::new(DEFAULT_DEST));
        let (ids, params) = open_tp20_channel(&mut session, &mut link).unwrap();
        assert_eq!(ids.tester_tx, 0x740);
        assert_eq!(ids.tester_rx, 0x300);
        assert_eq!(params.t3, 0x4A);

        let response = send_tp20_kwp_request(
            &mut session,
            &mut link,
            SafetyMode::RealReadOnly,
            &[0x1A, 0x90],
        )
        .unwrap();
        let ident = parse_read_ecu_identification(&response).unwrap();
        assert_eq!(ident.name, "vin");
        assert_eq!(ident.text, "OPENLAUNCHSIMVIN1");
        close_tp20_channel(&mut session, &mut link);

        let transport = link.into_inner();
        assert!(transport.sent_wire.iter().any(|frame| {
            frame.id == 0x200
                && !frame.extended
                && frame.data == vec![0x01, 0xC0, 0x00, 0x10, 0x00, 0x03, 0x01]
        }));
        assert!(transport.sent_wire.iter().any(|frame| {
            frame.id == 0x740
                && frame.data == vec![0xA0, 0x0F, 0x8A, 0xFF, 0x32, 0xFF]
        }));
        assert!(transport.sent_wire.iter().any(|frame| {
            frame.id == 0x740 && frame.data == vec![0x10, 0x00, 0x02, 0x1A, 0x90]
        }));
        assert!(transport
            .sent_wire
            .iter()
            .any(|frame| frame.id == 0x740 && frame.data == vec![0xA8]));
        assert!(transport.received_wire.iter().any(|frame| {
            frame.id == 0x201
                && !frame.extended
                && frame.data == vec![0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01]
        }));
        assert!(transport.received_wire.iter().any(|frame| {
            frame.id == 0x300
                && frame.data == vec![0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]
        }));
        assert!(transport
            .received_wire
            .iter()
            .any(|frame| frame.id == 0x300 && frame.data == vec![0xB1]));
        assert!(transport.received_wire.iter().any(|frame| {
            frame.id == 0x300 && frame.data.first() == Some(&0x20)
        }));
    }

    #[test]
    fn real_mode_gate_blocks_programming_and_writes_before_tx() {
        let blocked: [&[u8]; 8] = [
            &[0x10, 0x02],
            &[0x10, 0x04],
            &[0x14, 0xFF, 0xFF, 0xFF],
            &[0x27, 0x01],
            &[0x2E, 0x00, 0x01, 0x02],
            &[0x31, 0x01],
            &[0x11, 0x01],
            &[0x3D, 0x01],
        ];
        let allowed: [&[u8]; 6] = [
            &[0x18, 0x02, 0xFF, 0x00],
            &[0x1A, 0x80],
            &[0x21, 0x01],
            &[0x3E],
            &[0x10, 0x01],
            &[0x10, 0x03],
        ];
        for mode in [
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
            SafetyMode::RealWrite,
        ] {
            for request in blocked {
                assert!(!kwp_request_allowed(mode, request), "{mode:?} {request:02X?}");
                assert!(
                    matches!(check_kwp_request(mode, request), Err(TransportError::Blocked(_))),
                    "{mode:?} {request:02X?}"
                );
            }
            for request in allowed {
                assert!(kwp_request_allowed(mode, request), "{mode:?} {request:02X?}");
                assert!(check_kwp_request(mode, request).is_ok());
            }
            assert!(!kwp_request_allowed(mode, &[]));
        }
        assert!(kwp_request_allowed(SafetyMode::Simulation, &[0x2E, 0x00, 0x01, 0x02]));
        assert!(!kwp_request_allowed(SafetyMode::Simulation, &[]));

        // A blocked request must fail closed before any frame is sent.
        let mut session = TesterSession::new(DEFAULT_DEST);
        let mut link = Tp20SimLink::new(DEFAULT_DEST);
        open_tp20_channel(&mut session, &mut link).unwrap();
        let before = link.tester_sent_frames().len();
        let err = send_tp20_kwp_request(
            &mut session,
            &mut link,
            SafetyMode::RealReadOnly,
            &[0x10, 0x02],
        )
        .unwrap_err();
        assert!(matches!(err, TransportError::Blocked(_)), "{err:?}");
        assert_eq!(link.tester_sent_frames().len(), before);
        assert!(link.ecu().handled_requests().is_empty());
    }

    struct SilentLink {
        sent: Vec<Tp20CanFrame>,
    }

    impl Tp20Link for SilentLink {
        fn send_frame(&mut self, frame: &Tp20CanFrame) -> Result<(), TransportError> {
            self.sent.push(frame.clone());
            Ok(())
        }

        fn recv_frame(&mut self) -> Result<Option<Tp20CanFrame>, TransportError> {
            Ok(None)
        }
    }

    #[test]
    fn silent_link_times_out_with_bounded_retries() {
        let mut session = TesterSession::new(DEFAULT_DEST);
        let mut link = SilentLink { sent: Vec::new() };
        let err = open_tp20_channel(&mut session, &mut link).unwrap_err();
        assert!(matches!(err, TransportError::Protocol(ref msg) if msg.contains("retry limit")), "{err:?}");
        // Initial setup request + MNTC retransmissions.
        assert_eq!(link.sent.len(), 1 + MNTC as usize);
        assert_eq!(session.state(), TesterState::Disconnected);
    }

    #[test]
    fn ident_and_dtc_parsers_handle_fields_negative_and_truncated() {
        assert_eq!(ident_field_name(0x90), Some("vin"));
        assert_eq!(ident_field_name(0x99), None);
        let ident =
            parse_read_ecu_identification(&[0x5A, 0x87, b'A', b'B', b'C', 0x00, 0xFF]).unwrap();
        assert_eq!(ident.name, "part_number");
        assert_eq!(ident.text, "ABC");
        assert_eq!(ident.raw, vec![b'A', b'B', b'C', 0x00, 0xFF]);
        assert!(matches!(
            parse_read_ecu_identification(&[0x7F, 0x1A, 0x12]),
            Err(TransportError::Nrc {
                service: 0x1A,
                code: 0x12
            })
        ));
        assert!(matches!(
            parse_read_ecu_identification(&[0x5A]),
            Err(TransportError::Protocol(_))
        ));

        let dtcs = parse_dtc_by_status_response(&[0x58, 1, 0x01, 0x01, 0x2F]).unwrap();
        assert_eq!(dtcs[0].code, "P0101");
        assert_eq!(dtcs[0].status, 0x2F);
        assert_eq!(
            dtc_status_names(0x2F),
            vec![
                "test_failed",
                "test_failed_this_operation_cycle",
                "pending",
                "confirmed",
                "test_failed_since_last_clear"
            ]
        );
        assert!(matches!(
            parse_dtc_by_status_response(&[0x58, 2, 0x01, 0x01, 0x2F]),
            Err(TransportError::Protocol(_))
        ));
        assert!(matches!(
            parse_dtc_by_status_response(&[0x7F, 0x18, 0x31]),
            Err(TransportError::Nrc {
                service: 0x18,
                code: 0x31
            })
        ));
    }
}
