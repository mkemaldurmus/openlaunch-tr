//! SAE J2534 / J2534-2 Pass-Thru support (Windows DLLs via std-only FFI).
//!
//! Layouts and constants follow the classic J2534-1 v04.04 headers
//! (`PASSTHRU_MSG` with the inline 4128-byte data union, protocol ids
//! CAN=5 / ISO15765=6 / ISO14230=4), plus the SAE J2534-2 pin-switched
//! (`_PS`) protocols, `PassThruIoctl` configuration (`GET_CONFIG`,
//! `SET_CONFIG`, `READ_VBATT`, ...), GM SW-CAN and the CAN-FD protocol /
//! phase-rate / 64-byte frame extensions. The DLL is loaded dynamically
//! with `LoadLibraryA`/`GetProcAddress` on Windows; nothing is linked at
//! build time. Protocol logic sits behind the [`RawJ2534`] trait so the
//! full client/transport stack is testable against a fake DLL on any OS.
//!
//! [`J2534Transport`] adapts a connected channel to this crate's frame
//! [`Transport`] trait, so every UDS/OBD command works over a J2534 VCI
//! (CAN protocol, raw frames: 4-byte big-endian CAN id + payload; CAN-FD
//! channels carry up to 64 payload bytes and mark TX/RX frames with
//! [`FD_FRAME`] / [`CAN_FD_BRS`]).
//!
//! [`J2534BusProfile`] turns a J2534-2 VCI with an internal pin multiplexer
//! into the "8 cables in one box" presets: HS-CAN (6/14), MS-CAN (3/11),
//! Opel 95k MS-CAN, Fiat 50k B-CAN (1/9), Fiat C-CAN C2 (12/13), GM SW-CAN
//! (pin 1), K-Line (pins 1/3/7/8/9/12/13/15) and CAN-FD. Profile `apply`
//! connects the `_PS` protocol and then routes the pins with
//! `SET_CONFIG(J1962_PINS)` plus protocol-specific parameters.
//!
//! Field-hardening notes (from the J2534 literature; still to be proven
//! against a real DLL/vehicle, so `vehicle_verified` remains false):
//! baud rates are validated against the accepted J2534 set (classic CAN,
//! Fiat B-CAN 50k, Opel MS-CAN 95.238k, GM SW-CAN 33.333/83.333k and
//! K-Line 10.4k) before `PassThruConnect` is called, because drivers
//! reject others with opaque errors; ISO15765 (classic, `_PS` and CAN-FD
//! variants) channels receive no messages until a FLOW_CONTROL_FILTER is
//! installed (`ERR_NO_FLOW_CONTROL`), see
//! [`J2534Client::install_flow_control_filter`]; and channel access is
//! `&mut`-gated by the client API (one user thread per channel — share a
//! client across threads only behind an external mutex).
//!
//! CAN-FD constants [`FD_CAN_DATA_PHASE_RATE`],
//! [`FD_ISO15765_TX_DATA_LENGTH`], [`CAN_FD_BRS`] and [`FD_FRAME`] are the
//! J2534-2 CAN-FD extension values exposed by the pin-switched FD protocol
//! ids; they are kept as named constants and covered by fake-driver tests
//! but have not been validated against a physical FD-capable VCI.

use crate::transport::{Error, Frame, Result, Transport};
use core::ffi::c_void;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const PROTOCOL_J1850_VPW: u32 = 1;
pub const PROTOCOL_J1850_PWM: u32 = 2;
pub const PROTOCOL_ISO9141: u32 = 3;
pub const PROTOCOL_ISO14230: u32 = 4;
pub const PROTOCOL_CAN: u32 = 5;
pub const PROTOCOL_ISO15765: u32 = 6;

// SAE J2534-2 pin-switched (`_PS`) protocol ids.
pub const PROTOCOL_ISO9141_PS: u32 = 0x8002;
pub const PROTOCOL_ISO14230_PS: u32 = 0x8003;
pub const PROTOCOL_CAN_PS: u32 = 0x8004;
pub const PROTOCOL_ISO15765_PS: u32 = 0x8005;
pub const PROTOCOL_SW_CAN_PS: u32 = 0x8008;
pub const PROTOCOL_FD_CAN_PS: u32 = 0x8010;
pub const PROTOCOL_FD_ISO15765_PS: u32 = 0x8011;

/// Connect flag: 29-bit CAN identifiers.
pub const CAN_29BIT_ID: u32 = 0x0000_0100;
/// Connect flag: accept both standard and extended CAN ids.
pub const CAN_ID_BOTH: u32 = 0x0000_0800;
/// ISO-TP flag: pad frames to full CAN frame size with zeroes.
pub const ISO15765_FRAME_PAD: u32 = 0x0000_0040;
/// J2534-2 CAN-FD extension flag: request bit-rate switching (BRS) for a
/// transmitted CAN-FD frame. Named constant so a driver quirk can be
/// adjusted in one place; fake-driver tested, not vehicle-verified.
pub const CAN_FD_BRS: u32 = 0x0000_0008;
/// J2534-2 CAN-FD extension flag/indication: the message is a CAN-FD
/// frame (also reported in `rx_status` for received FD frames).
pub const FD_FRAME: u32 = 0x0000_0010;

// J2534 ioctl ids (`PassThruIoctl`).
pub const GET_CONFIG: u32 = 0x01;
pub const SET_CONFIG: u32 = 0x02;
pub const READ_VBATT: u32 = 0x03;
pub const FIVE_BAUD_INIT: u32 = 0x04;
pub const FAST_INIT: u32 = 0x05;
pub const CLEAR_TX_BUFFER: u32 = 0x07;
pub const CLEAR_RX_BUFFER: u32 = 0x08;

// J2534 / J2534-2 `SET_CONFIG` / `GET_CONFIG` parameters.
/// Classic J2534-1 `DATA_RATE` parameter.
pub const DATA_RATE: u32 = 0x01;
/// J2534-2 pin selection: `(pin_hi << 8) | pin_lo`; single-wire lines use
/// `(pin << 8) | 0x00`.
pub const J1962_PINS: u32 = 0x0000_8001;
/// J2534-2 SW-CAN high-speed data rate (normal rate is the connect baud).
pub const SW_CAN_HS_DATA_RATE: u32 = 0x0000_8010;
/// J2534-2 SW-CAN speed-change enable (0 = disabled, 1 = enabled).
pub const SW_CAN_SPEEDCHANGE_ENABLE: u32 = 0x0000_8011;
/// J2534-2 CAN-FD data-phase bit rate (2 Mbit/s or 5 Mbit/s).
pub const FD_CAN_DATA_PHASE_RATE: u32 = 0x0000_805C;
/// J2534-2 CAN-FD ISO15765 TX data length (64 bytes for full FD frames).
pub const FD_ISO15765_TX_DATA_LENGTH: u32 = 0x0000_805D;

pub const STATUS_NOERROR: u32 = 0;
pub const ERR_TIMEOUT: u32 = 0x09;
pub const ERR_BUFFER_EMPTY: u32 = 0x10;

/// `PassThruStartMsgFilter` type: let matching messages through.
pub const FILTER_PASS: u32 = 1;
/// `PassThruStartMsgFilter` type: block matching messages.
pub const FILTER_BLOCK: u32 = 2;
/// `PassThruStartMsgFilter` type: ISO15765 flow-control filter (required
/// before an ISO15765 channel delivers any received messages).
pub const FILTER_FLOW_CONTROL: u32 = 3;

/// Classic J2534-1 `PASSTHRU_MSG` (04.04): 24-byte header + inline data.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PassthruMsg {
    pub protocol_id: u32,
    pub rx_status: u32,
    pub tx_flags: u32,
    pub timestamp: u32,
    pub data_size: u32,
    pub extra_data_index: u32,
    pub data: [u8; 4128],
}

impl PassthruMsg {
    pub fn new(protocol_id: u32, tx_flags: u32, bytes: &[u8]) -> Self {
        let mut msg = PassthruMsg {
            protocol_id,
            rx_status: 0,
            tx_flags,
            timestamp: 0,
            data_size: bytes.len() as u32,
            extra_data_index: bytes.len() as u32,
            data: [0; 4128],
        };
        let n = bytes.len().min(4128);
        msg.data[..n].copy_from_slice(&bytes[..n]);
        msg
    }

    pub fn data(&self) -> &[u8] {
        let n = (self.data_size.min(4128)) as usize;
        &self.data[..n]
    }
}

/// One `SCONFIG` entry for `PassThruIoctl` `GET_CONFIG` / `SET_CONFIG`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SConfig {
    pub parameter: u32,
    pub value: u32,
}

/// `SCONFIG_LIST` passed to `PassThruIoctl` `GET_CONFIG` / `SET_CONFIG`.
#[repr(C)]
pub struct SConfigList {
    pub num_of_params: u32,
    pub config_ptr: *mut SConfig,
}

/// Raw J2534 entry points used by this crate (one connected device).
pub trait RawJ2534 {
    fn open(&mut self, name: &str) -> Result<u32>;
    fn connect(&mut self, device: u32, protocol: u32, flags: u32, baud: u32) -> Result<u32>;
    fn disconnect(&mut self, channel: u32) -> Result<()>;
    fn close(&mut self, device: u32) -> Result<()>;
    fn write_msgs(&mut self, channel: u32, msgs: &[PassthruMsg]) -> Result<()>;
    /// `PassThruIoctl(channel, ioctl_id, input, output)`. The default
    /// reports the driver as unsupported so existing minimal fakes keep
    /// working; drivers/fakes that handle configuration override it.
    #[allow(unused_variables)]
    fn ioctl(
        &mut self,
        channel: u32,
        ioctl_id: u32,
        input: *mut c_void,
        output: *mut c_void,
    ) -> Result<()> {
        Err(Error::Protocol(format!(
            "J2534 driver does not support PassThruIoctl (ioctl 0x{ioctl_id:02X})"
        )))
    }
    /// Install a message filter (`PassThruStartMsgFilter`), returning the
    /// driver-assigned filter id. The default reports the driver as
    /// unsupported; CAN/ISO15765 drivers should override it.
    #[allow(unused_variables)]
    fn start_filter(
        &mut self,
        channel: u32,
        filter_type: u32,
        mask: &PassthruMsg,
        pattern: &PassthruMsg,
        flow: Option<&PassthruMsg>,
    ) -> Result<u32> {
        Err(Error::Protocol(
            "J2534 driver does not support PassThruStartMsgFilter".into(),
        ))
    }
    /// `Ok(None)` means timeout / no message arrived within the window.
    fn read_msgs(
        &mut self,
        channel: u32,
        max: usize,
        timeout_ms: u32,
    ) -> Result<Option<Vec<PassthruMsg>>>;
    fn last_error_text(&mut self) -> String {
        String::new()
    }
}

/// Stateful client: opened device + connected channel over a raw DLL.
pub struct J2534Client<T: RawJ2534> {
    raw: T,
    device: Option<u32>,
    channel: Option<u32>,
    protocol: u32,
    filters: Vec<u32>,
}

/// Baud rates accepted by Pass-Thru drivers for CAN / ISO15765 / SW-CAN
/// (and used by the K-Line presets at 10.4 kbit/s): classic CAN, Fiat
/// B-CAN 50k, Opel MS-CAN 95.238k, GM SW-CAN 33.333/83.333k and K-Line
/// 10.4k, plus 125k/250k/500k/1M CAN.
pub const CAN_STANDARD_BAUDS: [u32; 9] = [
    10_400, 33_333, 50_000, 83_333, 95_238, 125_000, 250_000, 500_000, 1_000_000,
];
/// CAN-FD data-phase bit rates accepted by [`J2534BusProfile::CanFd`].
pub const FD_DATA_PHASE_RATES: [u32; 2] = [2_000_000, 5_000_000];
/// OBD-II / J1962 K-Line pins available for the pin-switched K-Line presets.
pub const KLINE_ALLOWED_PINS: [u8; 8] = [1, 3, 7, 8, 9, 12, 13, 15];
/// Default CAN-FD pin pair (pins 6/14, OBD-II HS-CAN).
pub const J1962_PINS_HS_CAN: u16 = 0x060E;
/// Timeout passed to `PassThruWriteMsgs` (SAE J2534-1 04.04 signature has a
/// trailing `Timeout` argument, in milliseconds).
pub const WRITE_TIMEOUT_MS: u32 = 1_000;

/// Whether `protocol` is one of the CAN-FD protocol ids.
pub fn is_fd_protocol(protocol: u32) -> bool {
    matches!(protocol, PROTOCOL_FD_CAN_PS | PROTOCOL_FD_ISO15765_PS)
}

/// Whether `protocol` is an ISO15765 channel (classic, pin-switched or
/// CAN-FD) that needs a FLOW_CONTROL_FILTER to receive ECU responses.
pub fn is_iso15765_protocol(protocol: u32) -> bool {
    matches!(
        protocol,
        PROTOCOL_ISO15765 | PROTOCOL_ISO15765_PS | PROTOCOL_FD_ISO15765_PS
    )
}

/// Validate a J2534 baud rate for the CAN / ISO15765 / SW-CAN protocols.
/// K-Line (`ISO9141*`/`ISO14230*`) keeps its own fixed rates and is not
/// rejected here, preserving classic J2534-1 behavior.
pub fn validate_baud(protocol: u32, baud: u32) -> Result<()> {
    let validated = matches!(
        protocol,
        PROTOCOL_CAN
            | PROTOCOL_CAN_PS
            | PROTOCOL_ISO15765
            | PROTOCOL_ISO15765_PS
            | PROTOCOL_SW_CAN_PS
            | PROTOCOL_FD_CAN_PS
            | PROTOCOL_FD_ISO15765_PS
    );
    if validated && !CAN_STANDARD_BAUDS.contains(&baud) {
        return Err(Error::Protocol(format!(
            "unsupported baud {baud} for J2534 protocol 0x{protocol:04X} (supported: {})",
            CAN_STANDARD_BAUDS
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    Ok(())
}

fn valid_j1962_signal_pin(pin: u32) -> bool {
    // OBD-II/J1962 signal pins: 1,2,3,6..15. Pins 4/5 are grounds and 16
    // is battery +12 V, so they must never be routed as a bus pair.
    matches!(pin, 1 | 2 | 3 | 6..=15)
}

/// Validate a `J1962_PINS` `SET_CONFIG` value: `(pin_hi << 8) | pin_lo`,
/// with `pin_lo == 0` for single-wire protocols. Both pins must be valid
/// J1962 signal pins and distinct when a pair is selected.
pub fn validate_j1962_pins(value: u32) -> Result<()> {
    if value == 0 || value > 0xFFFF {
        return Err(Error::Protocol(format!(
            "invalid J1962_PINS value 0x{value:04X}: expected (pin_hi << 8) | pin_lo"
        )));
    }
    let pin_hi = value >> 8;
    let pin_lo = value & 0xFF;
    if !valid_j1962_signal_pin(pin_hi) {
        return Err(Error::Protocol(format!(
            "invalid J1962_PINS value 0x{value:04X}: pin {pin_hi} is not a routable OBD-II signal pin"
        )));
    }
    if pin_lo != 0 {
        if !valid_j1962_signal_pin(pin_lo) {
            return Err(Error::Protocol(format!(
                "invalid J1962_PINS value 0x{value:04X}: pin {pin_lo} is not a routable OBD-II signal pin"
            )));
        }
        if pin_hi == pin_lo {
            return Err(Error::Protocol(format!(
                "invalid J1962_PINS value 0x{value:04X}: primary and secondary pins must differ"
            )));
        }
    }
    Ok(())
}

/// Validate a K-Line pin selection (only the documented OBD-II K-Line
/// pins are supported).
pub fn validate_kline_pin(pin: u8) -> Result<()> {
    if !KLINE_ALLOWED_PINS.contains(&pin) {
        return Err(Error::Protocol(format!(
            "unsupported J1962 K-Line pin {pin} (allowed: 1, 3, 7, 8, 9, 12, 13, 15)"
        )));
    }
    Ok(())
}

/// Client-side validation for well-known J2534 / J2534-2 config parameters
/// so invalid pin mapping, SW-CAN or CAN-FD settings fail before a driver
/// call; unknown vendor parameters pass through untouched.
pub fn validate_config_value(parameter: u32, value: u32) -> Result<()> {
    match parameter {
        J1962_PINS => validate_j1962_pins(value),
        SW_CAN_HS_DATA_RATE => {
            if !(5..=500_000).contains(&value) {
                Err(Error::Protocol(format!(
                    "invalid SW_CAN_HS_DATA_RATE {value} (expected 5..=500000)"
                )))
            } else {
                Ok(())
            }
        }
        SW_CAN_SPEEDCHANGE_ENABLE => {
            if value > 1 {
                Err(Error::Protocol(format!(
                    "invalid SW_CAN_SPEEDCHANGE_ENABLE {value} (expected 0 or 1)"
                )))
            } else {
                Ok(())
            }
        }
        FD_CAN_DATA_PHASE_RATE => {
            if !FD_DATA_PHASE_RATES.contains(&value) {
                Err(Error::Protocol(format!(
                    "unsupported CAN-FD data phase rate {value} (supported: 2000000, 5000000)"
                )))
            } else {
                Ok(())
            }
        }
        FD_ISO15765_TX_DATA_LENGTH => {
            if !matches!(value, 8 | 12 | 16 | 20 | 24 | 32 | 48 | 64) {
                Err(Error::Protocol(format!(
                    "invalid CAN-FD ISO15765 TX data length {value} (expected 8/12/16/20/24/32/48/64)"
                )))
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Zero-adapter J2534-2 cable presets: one pin-switching VCI replaces
/// separate HS-CAN / MS-CAN / B-CAN / C-CAN / SW-CAN / K-Line / CAN-FD
/// adapters. `apply` connects the `_PS` protocol and then sends
/// `SET_CONFIG(J1962_PINS)` plus protocol-specific configuration on the
/// connected channel (pin switching is a channel ioctl in J2534-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum J2534BusProfile {
    /// OBD-II HS-CAN pins 6/14, 500 kbit/s.
    HsCan,
    /// OBD-II MS-CAN pins 3/11, 125 kbit/s (Ford MS-CAN).
    MsCan,
    /// Opel Astra-H / Corsa-D MS-CAN pins 3/11, 95.238 kbit/s.
    OpelMsCan95k,
    /// Fiat / Alfa / Jeep B-CAN pins 1/9, 50 kbit/s (replaces MES A3).
    FiatBCan50k,
    /// Fiat / Stellantis C-CAN C2 pins 12/13, 500 kbit/s (MES A5/A6).
    FiatCanC2,
    /// GM / Opel SW-CAN pin 1, 33.333 kbit/s (`SW_CAN_PS`, high-speed
    /// setting 83.333 kbit/s with speed-change enabled).
    GmSwCan,
    /// K-Line on `pin` at 10.400 kbit/s (`ISO9141_PS`).
    KLinePin(u8),
    /// K-Line on `pin` at 10.400 kbit/s (`ISO14230_PS` / KWP2000).
    KLineKwpPin(u8),
    /// CAN-FD on `pins` with arbitration/data phase baud rates; frames up
    /// to 64 bytes over `J2534Transport` (`FD_ISO15765_PS`).
    CanFd {
        arb_baud: u32,
        data_baud: u32,
        pins: u16,
    },
}

impl J2534BusProfile {
    /// Default CAN-FD preset: 500 kbit/s arbitration, 2 Mbit/s data phase,
    /// pins 6/14.
    pub fn can_fd_default() -> Self {
        Self::CanFd {
            arb_baud: 500_000,
            data_baud: 2_000_000,
            pins: J1962_PINS_HS_CAN,
        }
    }

    /// Construct a CAN-FD profile.
    pub fn can_fd(arb_baud: u32, data_baud: u32, pins: u16) -> Self {
        Self::CanFd {
            arb_baud,
            data_baud,
            pins,
        }
    }

    /// J2534 protocol id used for the preset.
    pub fn protocol(&self) -> u32 {
        match self {
            Self::HsCan
            | Self::MsCan
            | Self::OpelMsCan95k
            | Self::FiatBCan50k
            | Self::FiatCanC2 => PROTOCOL_CAN_PS,
            Self::GmSwCan => PROTOCOL_SW_CAN_PS,
            Self::KLinePin(_) => PROTOCOL_ISO9141_PS,
            Self::KLineKwpPin(_) => PROTOCOL_ISO14230_PS,
            Self::CanFd { .. } => PROTOCOL_FD_ISO15765_PS,
        }
    }

    /// Connect flags passed to `PassThruConnect`.
    pub fn flags(&self) -> u32 {
        match self {
            Self::KLinePin(_) | Self::KLineKwpPin(_) => 0,
            Self::HsCan
            | Self::MsCan
            | Self::OpelMsCan95k
            | Self::FiatBCan50k
            | Self::FiatCanC2
            | Self::GmSwCan
            | Self::CanFd { .. } => CAN_ID_BOTH,
        }
    }

    /// Arbitration / nominal baud rate passed to `PassThruConnect`.
    pub fn baud(&self) -> u32 {
        match self {
            Self::HsCan | Self::FiatCanC2 => 500_000,
            Self::MsCan => 125_000,
            Self::OpelMsCan95k => 95_238,
            Self::FiatBCan50k => 50_000,
            Self::GmSwCan => 33_333,
            Self::KLinePin(_) | Self::KLineKwpPin(_) => 10_400,
            Self::CanFd { arb_baud, .. } => *arb_baud,
        }
    }

    /// CAN-FD data-phase baud rate (`None` for non-FD presets).
    pub fn data_phase_baud(&self) -> Option<u32> {
        match self {
            Self::CanFd { data_baud, .. } => Some(*data_baud),
            _ => None,
        }
    }

    /// Encoded `J1962_PINS` value `(pin_hi << 8) | pin_lo`.
    pub fn pins(&self) -> Result<u32> {
        let value = match self {
            Self::HsCan => 0x060E,
            Self::MsCan | Self::OpelMsCan95k => 0x030B,
            Self::FiatBCan50k => 0x0109,
            Self::FiatCanC2 => 0x0C0D,
            Self::GmSwCan => 0x0100,
            Self::KLinePin(pin) | Self::KLineKwpPin(pin) => {
                validate_kline_pin(*pin)?;
                (*pin as u32) << 8
            }
            Self::CanFd { pins, .. } => u32::from(*pins),
        };
        validate_j1962_pins(value)?;
        Ok(value)
    }

    /// Ordered `SET_CONFIG` parameters for this profile (starting with
    /// `J1962_PINS`).
    pub fn config_params(&self) -> Result<Vec<(u32, u32)>> {
        let pins = self.pins()?;
        let mut params = vec![(J1962_PINS, pins)];
        match self {
            Self::GmSwCan => {
                params.push((SW_CAN_HS_DATA_RATE, 83_333));
                params.push((SW_CAN_SPEEDCHANGE_ENABLE, 1));
            }
            Self::CanFd { data_baud, .. } => {
                validate_config_value(FD_CAN_DATA_PHASE_RATE, *data_baud)?;
                params.push((FD_CAN_DATA_PHASE_RATE, *data_baud));
                params.push((FD_ISO15765_TX_DATA_LENGTH, 64));
            }
            _ => {}
        }
        Ok(params)
    }

    /// Validate protocol, baud, pin routing and FD/SW-CAN settings before
    /// touching the driver.
    pub fn validate(&self) -> Result<()> {
        validate_baud(self.protocol(), self.baud())?;
        let _ = self.config_params()?;
        Ok(())
    }

    /// Connect the profile's `_PS` protocol, then apply `J1962_PINS` and
    /// any SW-CAN / CAN-FD configuration on the connected channel. If a
    /// config ioctl fails the channel is disconnected again.
    pub fn apply<T: RawJ2534>(&self, client: &mut J2534Client<T>) -> Result<()> {
        self.validate()?;
        let params = self.config_params()?;
        client.connect(self.protocol(), self.flags(), self.baud())?;
        let channel = client.channel_or_err()?;
        for (parameter, value) in params {
            if let Err(err) = client.set_config(channel, parameter, value) {
                let _ = client.disconnect();
                return Err(err);
            }
        }
        Ok(())
    }
}

impl Default for J2534BusProfile {
    fn default() -> Self {
        Self::can_fd_default()
    }
}

impl<T: RawJ2534> J2534Client<T> {
    /// Open the device named `name` (empty string: driver default).
    pub fn open(mut raw: T, name: &str) -> Result<Self> {
        let device = raw.open(name)?;
        Ok(J2534Client {
            raw,
            device: Some(device),
            channel: None,
            protocol: PROTOCOL_CAN,
            filters: Vec::new(),
        })
    }

    /// CAN/ISO15765/SW-CAN channels only accept the supported baud rates
    /// (including Fiat 50k, Opel 95.238k and GM SW-CAN 33.333/83.333k);
    /// other protocols keep their own rates and are not validated here.
    pub fn validate_baud(protocol: u32, baud: u32) -> Result<()> {
        validate_baud(protocol, baud)
    }

    pub fn connect(&mut self, protocol: u32, flags: u32, baud: u32) -> Result<()> {
        Self::validate_baud(protocol, baud)?;
        let device = self
            .device
            .ok_or_else(|| Error::Protocol("J2534 device not open".into()))?;
        let channel = self.raw.connect(device, protocol, flags, baud)?;
        self.channel = Some(channel);
        self.protocol = protocol;
        Ok(())
    }

    /// Connect using a [`J2534BusProfile`] preset (`apply` on the profile).
    pub fn connect_profile(&mut self, profile: J2534BusProfile) -> Result<()> {
        profile.apply(self)
    }

    /// `SET_CONFIG` for one `(parameter, value)` pair on `channel`.
    pub fn set_config(&mut self, channel: u32, parameter: u32, value: u32) -> Result<()> {
        validate_config_value(parameter, value)?;
        let mut config = SConfig { parameter, value };
        let mut list = SConfigList {
            num_of_params: 1,
            config_ptr: &mut config,
        };
        self.raw.ioctl(
            channel,
            SET_CONFIG,
            (&mut list as *mut SConfigList).cast::<c_void>(),
            core::ptr::null_mut(),
        )
    }

    /// `GET_CONFIG` for one parameter on `channel`.
    pub fn get_config(&mut self, channel: u32, parameter: u32) -> Result<u32> {
        let mut config = SConfig {
            parameter,
            value: 0,
        };
        let mut list = SConfigList {
            num_of_params: 1,
            config_ptr: &mut config,
        };
        self.raw.ioctl(
            channel,
            GET_CONFIG,
            (&mut list as *mut SConfigList).cast::<c_void>(),
            core::ptr::null_mut(),
        )?;
        Ok(config.value)
    }

    /// Read the VCI's Pin 16 battery voltage in millivolts via
    /// `PassThruIoctl(READ_VBATT)`. Uses the connected channel id when
    /// available, otherwise the device id.
    pub fn read_vbatt(&mut self) -> Result<u32> {
        let target = self
            .channel
            .or(self.device)
            .ok_or_else(|| Error::Protocol("J2534 device not open".into()))?;
        let mut millivolts: u32 = 0;
        self.raw.ioctl(
            target,
            READ_VBATT,
            core::ptr::null_mut(),
            (&mut millivolts as *mut u32).cast::<c_void>(),
        )?;
        Ok(millivolts)
    }

    /// Clear the J2534 transmit queue (`CLEAR_TX_BUFFER`).
    pub fn clear_tx_buffer(&mut self) -> Result<()> {
        let channel = self.channel_or_err()?;
        self.raw.ioctl(
            channel,
            CLEAR_TX_BUFFER,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    }

    /// Clear the J2534 receive queue (`CLEAR_RX_BUFFER`).
    pub fn clear_rx_buffer(&mut self) -> Result<()> {
        let channel = self.channel_or_err()?;
        self.raw.ioctl(
            channel,
            CLEAR_RX_BUFFER,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    }

    /// Generic `PassThruIoctl` pass-through for ioctls without a typed
    /// wrapper (`FIVE_BAUD_INIT`, `FAST_INIT`, vendor ioctls). `input` and
    /// `output` must point to the standard J2534 structures for `ioctl_id`
    /// and stay valid for the duration of the call.
    pub fn ioctl(
        &mut self,
        target: u32,
        ioctl_id: u32,
        input: *mut c_void,
        output: *mut c_void,
    ) -> Result<()> {
        self.raw.ioctl(target, ioctl_id, input, output)
    }

    /// Install the FLOW_CONTROL_FILTER an ISO15765 channel needs before
    /// it delivers ECU responses: pattern = `rx_id` (the ECU id we listen
    /// to), flow-control = `tx_id` (the id flow-control frames are sent
    /// to). Filter messages carry just the 4-byte big-endian CAN id, as
    /// in classic J2534 examples. Returns the driver filter id.
    pub fn install_flow_control_filter(&mut self, rx_id: u32, tx_id: u32) -> Result<u32> {
        if !is_iso15765_protocol(self.protocol) {
            return Err(Error::Protocol(format!(
                "flow-control filters require an ISO15765 channel (connected protocol {})",
                self.protocol
            )));
        }
        let channel = self.channel_or_err()?;
        let id_msg = |id: u32| PassthruMsg::new(self.protocol, 0, &id.to_be_bytes());
        let mask = id_msg(0xFFFF_FFFF);
        let pattern = id_msg(rx_id);
        let flow = id_msg(tx_id);
        let filter_id =
            self.raw
                .start_filter(channel, FILTER_FLOW_CONTROL, &mask, &pattern, Some(&flow))?;
        self.filters.push(filter_id);
        Ok(filter_id)
    }

    /// Filter ids installed via [`Self::install_flow_control_filter`].
    pub fn filters(&self) -> &[u32] {
        &self.filters
    }

    pub fn channel(&self) -> Option<u32> {
        self.channel
    }

    pub fn protocol(&self) -> u32 {
        self.protocol
    }

    fn channel_or_err(&self) -> Result<u32> {
        self.channel
            .ok_or_else(|| Error::Protocol("J2534 channel not connected".into()))
    }

    /// Queue one CAN / CAN-FD frame: data = 4-byte big-endian CAN id +
    /// payload. CAN-FD protocol channels mark the message with
    /// [`FD_FRAME`] and [`CAN_FD_BRS`] and accept up to 64 payload bytes.
    pub fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        let channel = self.channel_or_err()?;
        let fd = is_fd_protocol(self.protocol);
        if fd && frame.data.len() > 64 {
            return Err(Error::Protocol(format!(
                "CAN-FD frame payload {} exceeds 64 bytes",
                frame.data.len()
            )));
        }
        let mut bytes = Vec::with_capacity(4 + frame.data.len());
        bytes.extend_from_slice(&frame.id.to_be_bytes());
        bytes.extend_from_slice(&frame.data);
        let mut tx_flags = if frame.extended || frame.id > 0x7FF {
            CAN_29BIT_ID
        } else {
            0
        };
        if fd {
            tx_flags |= FD_FRAME | CAN_FD_BRS;
        }
        let msg = PassthruMsg::new(self.protocol, tx_flags, &bytes);
        self.raw.write_msgs(channel, &[msg])
    }

    /// Read up to `max` CAN / CAN-FD frames within `timeout_ms` (empty =
    /// none). Payloads up to 64 bytes and 29-bit ids are preserved.
    pub fn read_frames(&mut self, max: usize, timeout_ms: u32) -> Result<Vec<Frame>> {
        let channel = self.channel_or_err()?;
        match self.raw.read_msgs(channel, max, timeout_ms)? {
            None => Ok(Vec::new()),
            Some(msgs) => Ok(msgs.iter().filter_map(msg_to_frame).collect()),
        }
    }

    pub fn disconnect(&mut self) -> Result<()> {
        self.filters.clear();
        if let Some(channel) = self.channel.take() {
            self.raw.disconnect(channel)?;
        }
        Ok(())
    }

    pub fn close(&mut self) -> Result<()> {
        self.disconnect()?;
        if let Some(device) = self.device.take() {
            self.raw.close(device)?;
        }
        Ok(())
    }
}

impl<T: RawJ2534> Drop for J2534Client<T> {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn msg_to_frame(msg: &PassthruMsg) -> Option<Frame> {
    let data = msg.data();
    if data.len() < 4 {
        return None;
    }
    let id = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let extended =
        id > 0x7FF || (msg.rx_status & CAN_29BIT_ID) != 0 || (msg.tx_flags & CAN_29BIT_ID) != 0;
    Some(Frame {
        id,
        extended,
        data: data[4..].to_vec(),
    })
}

/// Frame-`Transport` over a connected J2534 channel. `recv` polls the
/// DLL until a message arrives or the overall deadline passes, then
/// reports [`Error::Timeout`] (never `Ok(None)`, matching UdsClient).
pub struct J2534Transport<T: RawJ2534> {
    client: J2534Client<T>,
    pending: VecDeque<Frame>,
    recv_timeout: Duration,
}

impl<T: RawJ2534> J2534Transport<T> {
    pub fn new(client: J2534Client<T>) -> Self {
        Self::with_recv_timeout(client, Duration::from_secs(5))
    }

    pub fn with_recv_timeout(client: J2534Client<T>, recv_timeout: Duration) -> Self {
        J2534Transport {
            client,
            pending: VecDeque::new(),
            recv_timeout,
        }
    }

    pub fn client(&mut self) -> &mut J2534Client<T> {
        &mut self.client
    }
}

impl<T: RawJ2534> Transport for J2534Transport<T> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        self.client.write_frame(frame)
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(Some(frame));
        }
        let deadline = Instant::now() + self.recv_timeout;
        loop {
            let frames = self.client.read_frames(8, 100)?;
            self.pending.extend(frames);
            if let Some(frame) = self.pending.pop_front() {
                return Ok(Some(frame));
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
        }
    }
}

/// Windows DLL-backed J2534 device: loads a Pass-Thru driver DLL with
/// `LoadLibraryA` and resolves the classic entry points. Nothing is
/// linked at build time.
#[cfg(windows)]
pub struct WinJ2534 {
    module: *mut core::ffi::c_void,
    fns: WinFns,
}

#[cfg(windows)]
struct WinFns {
    open: unsafe extern "system" fn(*const u8, *mut u32) -> i32,
    close: unsafe extern "system" fn(u32) -> i32,
    connect: unsafe extern "system" fn(u32, u32, u32, u32, *mut u32) -> i32,
    disconnect: unsafe extern "system" fn(u32) -> i32,
    read_msgs: unsafe extern "system" fn(u32, *mut PassthruMsg, *mut u32, u32) -> i32,
    write_msgs: unsafe extern "system" fn(u32, *const PassthruMsg, *mut u32, u32) -> i32,
    start_filter: Option<
        unsafe extern "system" fn(
            u32,
            u32,
            *const PassthruMsg,
            *const PassthruMsg,
            *const PassthruMsg,
            *mut u32,
        ) -> i32,
    >,
    ioctl: Option<unsafe extern "system" fn(u32, u32, *mut c_void, *mut c_void) -> i32>,
    get_last_error: Option<unsafe extern "system" fn(*mut u8) -> i32>,
}

#[cfg(windows)]
mod winffi {
    pub type Hinstance = *mut core::ffi::c_void;
    extern "system" {
        pub fn LoadLibraryA(name: *const u8) -> Hinstance;
        pub fn GetProcAddress(module: Hinstance, name: *const u8) -> *mut core::ffi::c_void;
        pub fn FreeLibrary(module: Hinstance) -> i32;
        pub fn GetLastError() -> u32;
    }
}

#[cfg(windows)]
impl WinJ2534 {
    /// Load the J2534 driver DLL at `path` and resolve its entry points.
    pub fn load(path: &str) -> Result<Self> {
        use winffi::*;
        let mut name = path.as_bytes().to_vec();
        name.push(0);
        let module = unsafe { LoadLibraryA(name.as_ptr()) };
        if module.is_null() {
            return Err(Error::Io(format!(
                "LoadLibraryA {path} failed: GetLastError={}",
                unsafe { GetLastError() }
            )));
        }
        macro_rules! sym {
            ($proc:literal, $ty:ty) => {{
                let mut proc_name = $proc.as_bytes().to_vec();
                proc_name.push(0);
                let ptr = unsafe { GetProcAddress(module, proc_name.as_ptr()) };
                if ptr.is_null() {
                    unsafe { FreeLibrary(module) };
                    return Err(Error::Protocol(format!("{path} does not export {}", $proc)));
                }
                unsafe { std::mem::transmute::<*mut core::ffi::c_void, $ty>(ptr) }
            }};
        }
        let get_last_error = {
            let mut proc_name = b"PassThruGetLastError\0".to_vec();
            let ptr = unsafe { GetProcAddress(module, proc_name.as_mut_ptr()) };
            if ptr.is_null() {
                None
            } else {
                Some(unsafe {
                    std::mem::transmute::<
                        *mut core::ffi::c_void,
                        unsafe extern "system" fn(*mut u8) -> i32,
                    >(ptr)
                })
            }
        };
        // PassThruStartMsgFilter and PassThruIoctl are optional in some
        // older/minimal drivers; resolve them without failing the load.
        let start_filter = {
            let mut proc_name = b"PassThruStartMsgFilter\0".to_vec();
            let ptr = unsafe { GetProcAddress(module, proc_name.as_mut_ptr()) };
            if ptr.is_null() {
                None
            } else {
                Some(unsafe {
                    std::mem::transmute::<
                        *mut core::ffi::c_void,
                        unsafe extern "system" fn(
                            u32,
                            u32,
                            *const PassthruMsg,
                            *const PassthruMsg,
                            *const PassthruMsg,
                            *mut u32,
                        ) -> i32,
                    >(ptr)
                })
            }
        };
        let ioctl = {
            let mut proc_name = b"PassThruIoctl\0".to_vec();
            let ptr = unsafe { GetProcAddress(module, proc_name.as_mut_ptr()) };
            if ptr.is_null() {
                None
            } else {
                Some(unsafe {
                    std::mem::transmute::<
                        *mut core::ffi::c_void,
                        unsafe extern "system" fn(u32, u32, *mut c_void, *mut c_void) -> i32,
                    >(ptr)
                })
            }
        };
        Ok(WinJ2534 {
            module,
            fns: WinFns {
                open: sym!(
                    "PassThruOpen",
                    unsafe extern "system" fn(*const u8, *mut u32) -> i32
                ),
                close: sym!("PassThruClose", unsafe extern "system" fn(u32) -> i32),
                connect: sym!(
                    "PassThruConnect",
                    unsafe extern "system" fn(u32, u32, u32, u32, *mut u32) -> i32
                ),
                disconnect: sym!("PassThruDisconnect", unsafe extern "system" fn(u32) -> i32),
                read_msgs: sym!(
                    "PassThruReadMsgs",
                    unsafe extern "system" fn(u32, *mut PassthruMsg, *mut u32, u32) -> i32
                ),
                write_msgs: sym!(
                    "PassThruWriteMsgs",
                    unsafe extern "system" fn(u32, *const PassthruMsg, *mut u32, u32) -> i32
                ),
                start_filter,
                ioctl,
                get_last_error,
            },
        })
    }

    fn check(&mut self, status: u32) -> Result<()> {
        if status == STATUS_NOERROR {
            Ok(())
        } else {
            Err(Error::Protocol(format!(
                "J2534 error 0x{status:08X}: {}",
                self.last_error_text()
            )))
        }
    }
}

#[cfg(windows)]
impl RawJ2534 for WinJ2534 {
    fn open(&mut self, name: &str) -> Result<u32> {
        let mut device_id: u32 = 0;
        let mut c_name = name.as_bytes().to_vec();
        c_name.push(0);
        let status = unsafe { (self.fns.open)(c_name.as_ptr(), &mut device_id) };
        self.check(status as u32)?;
        Ok(device_id)
    }

    fn connect(&mut self, device: u32, protocol: u32, flags: u32, baud: u32) -> Result<u32> {
        let mut channel_id: u32 = 0;
        let status = unsafe { (self.fns.connect)(device, protocol, flags, baud, &mut channel_id) };
        self.check(status as u32)?;
        Ok(channel_id)
    }

    fn disconnect(&mut self, channel: u32) -> Result<()> {
        self.check(unsafe { (self.fns.disconnect)(channel) } as u32)
    }

    fn ioctl(
        &mut self,
        channel: u32,
        ioctl_id: u32,
        input: *mut c_void,
        output: *mut c_void,
    ) -> Result<()> {
        let Some(ioctl) = self.fns.ioctl else {
            return Err(Error::Protocol(format!(
                "J2534 driver does not export PassThruIoctl (ioctl 0x{ioctl_id:02X})"
            )));
        };
        let status = unsafe { ioctl(channel, ioctl_id, input, output) };
        self.check(status as u32)
    }

    fn start_filter(
        &mut self,
        channel: u32,
        filter_type: u32,
        mask: &PassthruMsg,
        pattern: &PassthruMsg,
        flow: Option<&PassthruMsg>,
    ) -> Result<u32> {
        let Some(start_filter) = self.fns.start_filter else {
            return Err(Error::Protocol(
                "J2534 driver does not export PassThruStartMsgFilter".into(),
            ));
        };
        let mut filter_id: u32 = 0;
        let status = unsafe {
            start_filter(
                channel,
                filter_type,
                mask,
                pattern,
                flow.map(|f| f as *const PassthruMsg)
                    .unwrap_or(core::ptr::null()),
                &mut filter_id,
            )
        };
        self.check(status as u32)?;
        Ok(filter_id)
    }

    fn close(&mut self, device: u32) -> Result<()> {
        self.check(unsafe { (self.fns.close)(device) } as u32)
    }

    fn write_msgs(&mut self, channel: u32, msgs: &[PassthruMsg]) -> Result<()> {
        let mut count = msgs.len() as u32;
        let status =
            unsafe { (self.fns.write_msgs)(channel, msgs.as_ptr(), &mut count, WRITE_TIMEOUT_MS) };
        self.check(status as u32)?;
        if count as usize != msgs.len() {
            return Err(Error::Protocol(format!(
                "J2534 short write: {count} of {} messages queued",
                msgs.len()
            )));
        }
        Ok(())
    }

    fn read_msgs(
        &mut self,
        channel: u32,
        max: usize,
        timeout_ms: u32,
    ) -> Result<Option<Vec<PassthruMsg>>> {
        let mut buffer: Vec<PassthruMsg> =
            vec![PassthruMsg::new(self.last_protocol(), 0, &[]); max];
        let mut count = max as u32;
        let status =
            unsafe { (self.fns.read_msgs)(channel, buffer.as_mut_ptr(), &mut count, timeout_ms) }
                as u32;
        match status {
            STATUS_NOERROR => {
                buffer.truncate(count as usize);
                Ok(Some(buffer))
            }
            ERR_TIMEOUT | ERR_BUFFER_EMPTY => Ok(None),
            other => Err(Error::Protocol(format!(
                "J2534 ReadMsgs error 0x{other:08X}: {}",
                self.last_error_text()
            ))),
        }
    }

    fn last_error_text(&mut self) -> String {
        let Some(get_last_error) = self.fns.get_last_error else {
            return String::new();
        };
        let mut buf = vec![0u8; 256];
        let status = unsafe { get_last_error(buf.as_mut_ptr()) };
        if status != 0 {
            return String::new();
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).into_owned()
    }
}

#[cfg(windows)]
impl WinJ2534 {
    fn last_protocol(&self) -> u32 {
        PROTOCOL_CAN
    }
}

#[cfg(windows)]
impl Drop for WinJ2534 {
    fn drop(&mut self) {
        unsafe {
            winffi::FreeLibrary(self.module);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::collections::HashMap;

    type FilterRecord = (u32, Vec<u8>, Vec<u8>, Vec<u8>);
    type SetConfigCall = (u32, u32, u32);
    type PresetCase = (J2534BusProfile, u32, u32, Vec<(u32, u32)>);

    struct FakeJ2534 {
        bus: MockTransport,
        opened: Option<String>,
        connected_protocol: Option<u32>,
        connected_flags: Option<u32>,
        connected_baud: Option<u32>,
        connect_calls: usize,
        written: Vec<Frame>,
        written_msgs: Vec<PassthruMsg>,
        // (filter_type, mask_data, pattern_data, flow_data)
        filters: Vec<FilterRecord>,
        configs: HashMap<u32, u32>,
        // (channel, parameter, value)
        set_config_calls: Vec<SetConfigCall>,
        // (target, ioctl_id)
        ioctl_calls: Vec<(u32, u32)>,
        vbatt_mv: u32,
        tx_buffer_clears: usize,
        rx_buffer_clears: usize,
        rx_queue: VecDeque<Frame>,
        loopback: bool,
        forward_to_bus: bool,
    }

    impl FakeJ2534 {
        fn new(brand: &'static crate::brands::BrandProfile) -> Self {
            FakeJ2534 {
                bus: MockTransport::new(brand),
                opened: None,
                connected_protocol: None,
                connected_flags: None,
                connected_baud: None,
                connect_calls: 0,
                written: Vec::new(),
                written_msgs: Vec::new(),
                filters: Vec::new(),
                configs: HashMap::new(),
                set_config_calls: Vec::new(),
                ioctl_calls: Vec::new(),
                vbatt_mv: 12_600,
                tx_buffer_clears: 0,
                rx_buffer_clears: 0,
                rx_queue: VecDeque::new(),
                loopback: false,
                forward_to_bus: true,
            }
        }

        fn with_vbatt(mut self, millivolts: u32) -> Self {
            self.vbatt_mv = millivolts;
            self
        }
    }

    impl RawJ2534 for FakeJ2534 {
        fn open(&mut self, name: &str) -> Result<u32> {
            self.opened = Some(name.to_string());
            Ok(1)
        }
        fn connect(&mut self, _device: u32, protocol: u32, flags: u32, baud: u32) -> Result<u32> {
            self.connected_protocol = Some(protocol);
            self.connected_flags = Some(flags);
            self.connected_baud = Some(baud);
            self.connect_calls += 1;
            self.configs.clear();
            self.configs.insert(DATA_RATE, baud);
            Ok(7)
        }
        fn start_filter(
            &mut self,
            _channel: u32,
            filter_type: u32,
            mask: &PassthruMsg,
            pattern: &PassthruMsg,
            flow: Option<&PassthruMsg>,
        ) -> Result<u32> {
            self.filters.push((
                filter_type,
                mask.data().to_vec(),
                pattern.data().to_vec(),
                flow.map(|f| f.data().to_vec()).unwrap_or_default(),
            ));
            Ok(42)
        }
        fn disconnect(&mut self, _channel: u32) -> Result<()> {
            Ok(())
        }
        fn close(&mut self, _device: u32) -> Result<()> {
            Ok(())
        }
        fn write_msgs(&mut self, _channel: u32, msgs: &[PassthruMsg]) -> Result<()> {
            for msg in msgs {
                self.written_msgs.push(*msg);
                if let Some(frame) = msg_to_frame(msg) {
                    self.written.push(frame.clone());
                    if self.loopback {
                        self.rx_queue.push_back(frame);
                    } else if self.forward_to_bus {
                        self.bus.send(&frame)?;
                    }
                }
            }
            Ok(())
        }
        fn ioctl(
            &mut self,
            channel: u32,
            ioctl_id: u32,
            input: *mut c_void,
            output: *mut c_void,
        ) -> Result<()> {
            self.ioctl_calls.push((channel, ioctl_id));
            match ioctl_id {
                SET_CONFIG => {
                    if input.is_null() {
                        return Err(Error::Protocol("SET_CONFIG: null input".into()));
                    }
                    let list = unsafe { &*input.cast::<SConfigList>() };
                    let count = list.num_of_params as usize;
                    if count == 0 {
                        return Ok(());
                    }
                    if list.config_ptr.is_null() {
                        return Err(Error::Protocol("SET_CONFIG: null config_ptr".into()));
                    }
                    let configs =
                        unsafe { std::slice::from_raw_parts(list.config_ptr, count) }.to_vec();
                    for config in &configs {
                        validate_config_value(config.parameter, config.value)?;
                    }
                    for config in configs {
                        self.configs.insert(config.parameter, config.value);
                        self.set_config_calls
                            .push((channel, config.parameter, config.value));
                    }
                    Ok(())
                }
                GET_CONFIG => {
                    if input.is_null() {
                        return Err(Error::Protocol("GET_CONFIG: null input".into()));
                    }
                    let list = unsafe { &mut *input.cast::<SConfigList>() };
                    let count = list.num_of_params as usize;
                    if count == 0 {
                        return Ok(());
                    }
                    if list.config_ptr.is_null() {
                        return Err(Error::Protocol("GET_CONFIG: null config_ptr".into()));
                    }
                    let configs = unsafe { std::slice::from_raw_parts_mut(list.config_ptr, count) };
                    for config in configs {
                        config.value = self.configs.get(&config.parameter).copied().unwrap_or(0);
                    }
                    Ok(())
                }
                READ_VBATT => {
                    if output.is_null() {
                        return Err(Error::Protocol("READ_VBATT: null output".into()));
                    }
                    unsafe { std::ptr::write(output.cast::<u32>(), self.vbatt_mv) };
                    Ok(())
                }
                CLEAR_TX_BUFFER => {
                    self.tx_buffer_clears += 1;
                    Ok(())
                }
                CLEAR_RX_BUFFER => {
                    self.rx_buffer_clears += 1;
                    self.rx_queue.clear();
                    Ok(())
                }
                other => Err(Error::Protocol(format!(
                    "FakeJ2534 does not implement ioctl 0x{other:02X}"
                ))),
            }
        }
        fn read_msgs(
            &mut self,
            _channel: u32,
            max: usize,
            _timeout_ms: u32,
        ) -> Result<Option<Vec<PassthruMsg>>> {
            let mut out = Vec::new();
            while out.len() < max {
                let frame = if let Some(frame) = self.rx_queue.pop_front() {
                    Some(frame)
                } else {
                    self.bus.recv()?
                };
                let Some(frame) = frame else {
                    break;
                };
                let mut bytes = frame.id.to_be_bytes().to_vec();
                bytes.extend_from_slice(&frame.data);
                let protocol = self.connected_protocol.unwrap_or(PROTOCOL_CAN);
                let mut msg = PassthruMsg::new(protocol, 0, &bytes);
                if is_fd_protocol(protocol) || frame.data.len() > 8 {
                    msg.rx_status |= FD_FRAME;
                }
                if frame.extended || frame.id > 0x7FF {
                    msg.rx_status |= CAN_29BIT_ID;
                }
                out.push(msg);
            }
            Ok(if out.is_empty() { None } else { Some(out) })
        }
    }

    struct NoIoctlRaw;

    impl RawJ2534 for NoIoctlRaw {
        fn open(&mut self, _name: &str) -> Result<u32> {
            Ok(1)
        }
        fn connect(
            &mut self,
            _device: u32,
            _protocol: u32,
            _flags: u32,
            _baud: u32,
        ) -> Result<u32> {
            Ok(7)
        }
        fn disconnect(&mut self, _channel: u32) -> Result<()> {
            Ok(())
        }
        fn close(&mut self, _device: u32) -> Result<()> {
            Ok(())
        }
        fn write_msgs(&mut self, _channel: u32, _msgs: &[PassthruMsg]) -> Result<()> {
            Ok(())
        }
        fn read_msgs(
            &mut self,
            _channel: u32,
            _max: usize,
            _timeout_ms: u32,
        ) -> Result<Option<Vec<PassthruMsg>>> {
            Ok(None)
        }
    }

    #[test]
    fn msg_layout_and_protocol_constants() {
        assert_eq!(std::mem::size_of::<PassthruMsg>(), 24 + 4128);
        assert_eq!(std::mem::size_of::<SConfig>(), 8);
        assert_eq!(
            std::mem::size_of::<SConfigList>(),
            2 * std::mem::size_of::<usize>()
        );
        assert_eq!(PROTOCOL_CAN, 5);
        assert_eq!(PROTOCOL_ISO15765, 6);
        assert_eq!(PROTOCOL_ISO14230, 4);
        assert_eq!(PROTOCOL_ISO9141_PS, 0x8002);
        assert_eq!(PROTOCOL_ISO14230_PS, 0x8003);
        assert_eq!(PROTOCOL_CAN_PS, 0x8004);
        assert_eq!(PROTOCOL_ISO15765_PS, 0x8005);
        assert_eq!(PROTOCOL_SW_CAN_PS, 0x8008);
        assert_eq!(PROTOCOL_FD_CAN_PS, 0x8010);
        assert_eq!(PROTOCOL_FD_ISO15765_PS, 0x8011);
        assert_eq!(CAN_29BIT_ID, 0x100);
        assert_eq!(CAN_ID_BOTH, 0x800);
        assert_eq!(ISO15765_FRAME_PAD, 0x40);
        assert_ne!(CAN_FD_BRS, 0);
        assert_ne!(FD_FRAME, 0);
        assert_ne!(CAN_FD_BRS, FD_FRAME);
        assert_eq!(
            CAN_FD_BRS & (CAN_29BIT_ID | CAN_ID_BOTH | ISO15765_FRAME_PAD),
            0
        );
        assert_eq!(
            FD_FRAME & (CAN_29BIT_ID | CAN_ID_BOTH | ISO15765_FRAME_PAD),
            0
        );
        assert_eq!(
            (
                GET_CONFIG,
                SET_CONFIG,
                READ_VBATT,
                FIVE_BAUD_INIT,
                FAST_INIT,
                CLEAR_TX_BUFFER,
                CLEAR_RX_BUFFER
            ),
            (0x01, 0x02, 0x03, 0x04, 0x05, 0x07, 0x08)
        );
        assert_eq!(DATA_RATE, 0x01);
        assert_eq!(J1962_PINS, 0x0000_8001);
        assert_eq!(SW_CAN_HS_DATA_RATE, 0x0000_8010);
        assert_eq!(SW_CAN_SPEEDCHANGE_ENABLE, 0x0000_8011);
        assert_eq!(FD_CAN_DATA_PHASE_RATE, 0x0000_805C);
        assert_eq!(FD_ISO15765_TX_DATA_LENGTH, 0x0000_805D);
        assert_eq!(FILTER_PASS, 1);
        assert_eq!(FILTER_BLOCK, 2);
        assert_eq!(FILTER_FLOW_CONTROL, 3);
        assert!(is_fd_protocol(PROTOCOL_FD_CAN_PS));
        assert!(is_fd_protocol(PROTOCOL_FD_ISO15765_PS));
        assert!(!is_fd_protocol(PROTOCOL_ISO15765_PS));
        assert!(is_iso15765_protocol(PROTOCOL_ISO15765));
        assert!(is_iso15765_protocol(PROTOCOL_ISO15765_PS));
        assert!(is_iso15765_protocol(PROTOCOL_FD_ISO15765_PS));
        assert!(!is_iso15765_protocol(PROTOCOL_FD_CAN_PS));
        let msg = PassthruMsg::new(PROTOCOL_CAN, 0, &[0xDE, 0xAD]);
        assert_eq!(msg.data_size, 2);
        assert_eq!(msg.extra_data_index, 2);
        assert_eq!(msg.data(), &[0xDE, 0xAD]);
        let big = vec![0x5A; 64];
        let fd_msg = PassthruMsg::new(PROTOCOL_FD_ISO15765_PS, FD_FRAME, &big);
        assert_eq!(fd_msg.data_size, 64);
        assert_eq!(fd_msg.data(), big.as_slice());
    }

    #[test]
    fn client_open_connect_write_read_roundtrip() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "FakeVCI").unwrap();
        client.connect(PROTOCOL_CAN, 0, 500_000).unwrap();
        assert_eq!(client.channel(), Some(7));
        assert_eq!(client.protocol(), PROTOCOL_CAN);
        assert_eq!(client.raw.opened.as_deref(), Some("FakeVCI"));
        assert_eq!(client.raw.connected_flags, Some(0));
        assert_eq!(client.raw.connected_baud, Some(500_000));
        client
            .write_frame(&Frame::standard(0x7E0, vec![0x02, 0x10, 0x03]))
            .unwrap();
        assert_eq!(client.raw.written.len(), 1);
        assert_eq!(client.raw.written[0].id, 0x7E0);
        assert_eq!(client.raw.written[0].data, vec![0x02, 0x10, 0x03]);
        assert_eq!(
            client.raw.written_msgs[0].tx_flags & (FD_FRAME | CAN_FD_BRS),
            0
        );
        let frames = client.read_frames(1, 100).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].id, 0x7E8);
        // ISO-TP single frame (len 2) around the 50 03 payload.
        assert_eq!(frames[0].data, vec![0x02, 0x50, 0x03]);
    }

    #[test]
    fn transport_runs_full_uds_over_fake_j2534() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client.connect(PROTOCOL_CAN, CAN_ID_BOTH, 500_000).unwrap();
        let mut transport = J2534Transport::with_recv_timeout(client, Duration::from_millis(500));
        let mut uds = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        assert_eq!(uds.read_vin(req).unwrap(), brand.vin);
        uds.diagnostic_session_control(req, crate::sim::SESSION_EXTENDED)
            .unwrap();
        uds.security_access(req, 0x01, crate::sim::sim_key_for_seed)
            .unwrap();
        let coding: Vec<u8> = (0..16u8).collect();
        uds.write_did(req, crate::sim::WRITABLE_CODING_DID, &coding)
            .unwrap();
        assert_eq!(
            uds.read_did(req, crate::sim::WRITABLE_CODING_DID).unwrap(),
            coding
        );
    }

    #[test]
    fn connect_rejects_nonstandard_can_baud() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        let validated_protocols = [
            PROTOCOL_CAN,
            PROTOCOL_CAN_PS,
            PROTOCOL_ISO15765,
            PROTOCOL_ISO15765_PS,
            PROTOCOL_FD_CAN_PS,
            PROTOCOL_FD_ISO15765_PS,
            PROTOCOL_SW_CAN_PS,
        ];
        for protocol in validated_protocols {
            for bad in [123_456u32, 9_600, 0, 20_000] {
                let err = client.connect(protocol, 0, bad).unwrap_err();
                assert!(
                    err.to_string().contains("baud"),
                    "protocol 0x{protocol:04X} baud {bad}: {err}"
                );
                assert!(J2534Client::<FakeJ2534>::validate_baud(protocol, bad).is_err());
            }
        }
        // Raw DLL connect must not have been attempted for invalid bauds.
        assert_eq!(client.raw.connect_calls, 0);
        assert!(client.channel().is_none());

        // Expanded rates are accepted across CAN / ISO15765 / FD / SW-CAN
        // (33_333 is now valid, including on ISO15765 channels).
        for protocol in validated_protocols {
            for good in CAN_STANDARD_BAUDS {
                J2534Client::<FakeJ2534>::validate_baud(protocol, good).unwrap();
            }
        }
        for good in CAN_STANDARD_BAUDS {
            client.connect(PROTOCOL_CAN, 0, good).unwrap();
            client.disconnect().unwrap();
        }
        let expected = CAN_STANDARD_BAUDS.len();
        assert_eq!(client.raw.connect_calls, expected);
        client.connect(PROTOCOL_ISO15765, 0, 33_333).unwrap();
        client.disconnect().unwrap();
        client
            .connect(PROTOCOL_SW_CAN_PS, CAN_ID_BOTH, 83_333)
            .unwrap();
        client.disconnect().unwrap();
        assert_eq!(client.raw.connect_calls, expected + 2);
    }

    #[test]
    fn flow_control_filter_installed_for_iso15765() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client
            .connect(PROTOCOL_ISO15765, CAN_ID_BOTH, 500_000)
            .unwrap();
        let id = client.install_flow_control_filter(0x7E8, 0x7E0).unwrap();
        assert_eq!(id, 42);
        assert_eq!(client.raw.filters.len(), 1);
        let (ftype, mask, pattern, flow) = &client.raw.filters[0];
        assert_eq!(*ftype, FILTER_FLOW_CONTROL);
        assert_eq!(FILTER_PASS, 1);
        assert_eq!(FILTER_BLOCK, 2);
        assert_eq!(mask.as_slice(), &0xFFFF_FFFFu32.to_be_bytes());
        assert_eq!(pattern.as_slice(), &0x7E8u32.to_be_bytes());
        assert_eq!(flow.as_slice(), &0x7E0u32.to_be_bytes());

        // The J2534-2 pin-switched and CAN-FD ISO15765 variants also use
        // FLOW_CONTROL_FILTER.
        for protocol in [PROTOCOL_ISO15765_PS, PROTOCOL_FD_ISO15765_PS] {
            let mut ps_client = J2534Client::open(FakeJ2534::new(brand), "").unwrap();
            ps_client.connect(protocol, CAN_ID_BOTH, 500_000).unwrap();
            assert_eq!(
                ps_client.install_flow_control_filter(0x7E8, 0x7E0).unwrap(),
                42
            );
            assert_eq!(ps_client.raw.filters.len(), 1);
        }

        // Flow-control filters only make sense on ISO15765 channels.
        for protocol in [
            PROTOCOL_CAN,
            PROTOCOL_CAN_PS,
            PROTOCOL_FD_CAN_PS,
            PROTOCOL_SW_CAN_PS,
        ] {
            let mut can_client = J2534Client::open(FakeJ2534::new(brand), "").unwrap();
            can_client.connect(protocol, 0, 500_000).unwrap();
            let err = can_client
                .install_flow_control_filter(0x7E8, 0x7E0)
                .unwrap_err();
            assert!(err.to_string().contains("ISO15765"), "{err}");
            assert!(can_client.raw.filters.is_empty());
        }
    }

    #[test]
    fn transport_extended_id_and_timeout() {
        let brand = by_id("bmw").unwrap(); // no 0x7E0 ECU in this pack
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client.connect(PROTOCOL_CAN, CAN_29BIT_ID, 500_000).unwrap();
        client
            .write_frame(&Frame::extended(0x18DAF110, vec![0x02, 0x10, 0x03]))
            .unwrap();
        assert_eq!(client.raw.written[0].id, 0x18DAF110);
        assert!(client.raw.written[0].extended);
        let mut transport = J2534Transport::with_recv_timeout(client, Duration::from_millis(300));
        let mut uds = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let start = Instant::now();
        match uds.read_vin(0x7E0) {
            Err(Error::Timeout) => {}
            other => panic!("expected Timeout, got {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn ioctl_config_vbatt_and_buffer_clears() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand).with_vbatt(13_850);
        let mut client = J2534Client::open(fake, "").unwrap();
        // READ_VBATT uses the device id before a channel is connected.
        assert_eq!(client.read_vbatt().unwrap(), 13_850);
        assert_eq!(client.raw.ioctl_calls, vec![(1, READ_VBATT)]);

        client
            .connect(PROTOCOL_CAN_PS, CAN_ID_BOTH, 500_000)
            .unwrap();
        assert_eq!(client.get_config(7, DATA_RATE).unwrap(), 500_000);
        client.set_config(7, J1962_PINS, 0x060E).unwrap();
        assert_eq!(client.get_config(7, J1962_PINS).unwrap(), 0x060E);
        assert_eq!(client.raw.set_config_calls, vec![(7, J1962_PINS, 0x060E)]);
        assert_eq!(client.raw.configs.get(&J1962_PINS), Some(&0x060E));

        // READ_VBATT uses the connected channel once available.
        assert_eq!(client.read_vbatt().unwrap(), 13_850);
        assert_eq!(
            client.raw.ioctl_calls.last().copied(),
            Some((7, READ_VBATT))
        );

        client.clear_tx_buffer().unwrap();
        client.clear_rx_buffer().unwrap();
        assert_eq!(client.raw.tx_buffer_clears, 1);
        assert_eq!(client.raw.rx_buffer_clears, 1);
        assert_eq!(
            client.raw.ioctl_calls.last().copied(),
            Some((7, CLEAR_RX_BUFFER))
        );
        let n = client.raw.ioctl_calls.len();
        assert_eq!(
            client.raw.ioctl_calls[n - 2..],
            [(7, CLEAR_TX_BUFFER), (7, CLEAR_RX_BUFFER)]
        );

        // Unknown vendor parameters pass through GET_CONFIG / SET_CONFIG.
        client.set_config(7, 0x1234, 0xABCD).unwrap();
        assert_eq!(client.get_config(7, 0x1234).unwrap(), 0xABCD);
    }

    #[test]
    fn raw_ioctl_default_reports_unsupported() {
        let mut client = J2534Client::open(NoIoctlRaw, "").unwrap();
        client.connect(PROTOCOL_CAN, 0, 500_000).unwrap();
        for err in [
            client.get_config(7, DATA_RATE).unwrap_err(),
            client.set_config(7, J1962_PINS, 0x060E).unwrap_err(),
            client.read_vbatt().unwrap_err(),
            client.clear_tx_buffer().unwrap_err(),
            client.clear_rx_buffer().unwrap_err(),
        ] {
            assert!(err.to_string().contains("PassThruIoctl"), "{err}");
        }
    }

    #[test]
    fn bus_profile_presets_route_j1962_pins_and_apply_order() {
        let cases: Vec<PresetCase> = vec![
            (
                J2534BusProfile::HsCan,
                PROTOCOL_CAN_PS,
                500_000,
                vec![(J1962_PINS, 0x060E)],
            ),
            (
                J2534BusProfile::MsCan,
                PROTOCOL_CAN_PS,
                125_000,
                vec![(J1962_PINS, 0x030B)],
            ),
            (
                J2534BusProfile::OpelMsCan95k,
                PROTOCOL_CAN_PS,
                95_238,
                vec![(J1962_PINS, 0x030B)],
            ),
            (
                J2534BusProfile::FiatBCan50k,
                PROTOCOL_CAN_PS,
                50_000,
                vec![(J1962_PINS, 0x0109)],
            ),
            (
                J2534BusProfile::FiatCanC2,
                PROTOCOL_CAN_PS,
                500_000,
                vec![(J1962_PINS, 0x0C0D)],
            ),
            (
                J2534BusProfile::GmSwCan,
                PROTOCOL_SW_CAN_PS,
                33_333,
                vec![
                    (J1962_PINS, 0x0100),
                    (SW_CAN_HS_DATA_RATE, 83_333),
                    (SW_CAN_SPEEDCHANGE_ENABLE, 1),
                ],
            ),
            (
                J2534BusProfile::KLinePin(3),
                PROTOCOL_ISO9141_PS,
                10_400,
                vec![(J1962_PINS, 0x0300)],
            ),
            (
                J2534BusProfile::KLinePin(1),
                PROTOCOL_ISO9141_PS,
                10_400,
                vec![(J1962_PINS, 0x0100)],
            ),
            (
                J2534BusProfile::KLineKwpPin(1),
                PROTOCOL_ISO14230_PS,
                10_400,
                vec![(J1962_PINS, 0x0100)],
            ),
            (
                J2534BusProfile::CanFd {
                    arb_baud: 500_000,
                    data_baud: 2_000_000,
                    pins: 0x060E,
                },
                PROTOCOL_FD_ISO15765_PS,
                500_000,
                vec![
                    (J1962_PINS, 0x060E),
                    (FD_CAN_DATA_PHASE_RATE, 2_000_000),
                    (FD_ISO15765_TX_DATA_LENGTH, 64),
                ],
            ),
            (
                J2534BusProfile::CanFd {
                    arb_baud: 500_000,
                    data_baud: 5_000_000,
                    pins: 0x030B,
                },
                PROTOCOL_FD_ISO15765_PS,
                500_000,
                vec![
                    (J1962_PINS, 0x030B),
                    (FD_CAN_DATA_PHASE_RATE, 5_000_000),
                    (FD_ISO15765_TX_DATA_LENGTH, 64),
                ],
            ),
        ];
        for (profile, protocol, baud, configs) in cases {
            assert_eq!(profile.protocol(), protocol, "{profile:?}");
            assert_eq!(profile.baud(), baud, "{profile:?}");
            assert_eq!(profile.pins().unwrap(), configs[0].1, "{profile:?}");
            profile.validate().unwrap();
            if let Some(data_baud) = profile.data_phase_baud() {
                assert_eq!(data_baud, configs[1].1, "{profile:?}");
            } else {
                assert_eq!(profile.data_phase_baud(), None, "{profile:?}");
            }

            let fake = FakeJ2534::new(by_id("renault").unwrap());
            let mut client = J2534Client::open(fake, "").unwrap();
            profile.apply(&mut client).unwrap();
            assert_eq!(client.channel(), Some(7), "{profile:?}");
            assert_eq!(client.raw.connect_calls, 1, "{profile:?}");
            assert_eq!(client.raw.connected_protocol, Some(protocol), "{profile:?}");
            assert_eq!(client.raw.connected_baud, Some(baud), "{profile:?}");
            assert_eq!(
                client.raw.connected_flags,
                Some(profile.flags()),
                "{profile:?}"
            );
            let expected_calls: Vec<SetConfigCall> =
                configs.iter().map(|(p, v)| (7, *p, *v)).collect();
            assert_eq!(client.raw.set_config_calls, expected_calls, "{profile:?}");
            for (parameter, value) in configs {
                assert_eq!(
                    client.raw.configs.get(&parameter),
                    Some(&value),
                    "{profile:?}"
                );
            }
        }

        // Flags: CAN-family profiles accept both 11-bit and 29-bit ids;
        // K-Line uses no CAN flags.
        assert_eq!(J2534BusProfile::FiatBCan50k.flags(), CAN_ID_BOTH);
        assert_eq!(J2534BusProfile::GmSwCan.flags(), CAN_ID_BOTH);
        assert_eq!(J2534BusProfile::KLinePin(3).flags(), 0);

        // Builder helpers and default preset.
        assert_eq!(
            J2534BusProfile::can_fd_default(),
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0x060E,
            }
        );
        assert_eq!(
            J2534BusProfile::default(),
            J2534BusProfile::can_fd_default()
        );
        assert_eq!(
            J2534BusProfile::can_fd(500_000, 5_000_000, 0x060E),
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 5_000_000,
                pins: 0x060E,
            }
        );

        // connect_profile on the client delegates to profile.apply.
        let fake = FakeJ2534::new(by_id("renault").unwrap());
        let mut client = J2534Client::open(fake, "").unwrap();
        client
            .connect_profile(J2534BusProfile::FiatBCan50k)
            .unwrap();
        assert_eq!(client.raw.set_config_calls, vec![(7, J1962_PINS, 0x0109)]);
    }

    #[test]
    fn bus_profile_rejects_invalid_pins_bauds_and_fd_rates() {
        let brand = by_id("renault").unwrap();
        let bad_pin_profiles = [
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0,
            },
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0x0006,
            },
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0x1100,
            },
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0x0606,
            },
            J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud: 2_000_000,
                pins: 0x040E,
            },
            J2534BusProfile::KLinePin(0),
            J2534BusProfile::KLinePin(2),
            J2534BusProfile::KLinePin(4),
            J2534BusProfile::KLinePin(5),
            J2534BusProfile::KLinePin(6),
            J2534BusProfile::KLinePin(16),
            J2534BusProfile::KLinePin(17),
            J2534BusProfile::KLineKwpPin(14),
        ];
        for profile in bad_pin_profiles {
            assert!(profile.validate().is_err(), "{profile:?}");
            let fake = FakeJ2534::new(brand);
            let mut client = J2534Client::open(fake, "").unwrap();
            let err = profile.apply(&mut client).unwrap_err();
            assert!(
                err.to_string().to_ascii_lowercase().contains("pin"),
                "{profile:?}: {err}"
            );
            assert_eq!(client.raw.connect_calls, 0, "{profile:?}");
            assert!(client.raw.set_config_calls.is_empty(), "{profile:?}");
            assert!(client.raw.ioctl_calls.is_empty(), "{profile:?}");
            assert!(client.channel().is_none(), "{profile:?}");
        }

        for data_baud in [0u32, 1_000_000, 3_000_000, 8_000_000] {
            let profile = J2534BusProfile::CanFd {
                arb_baud: 500_000,
                data_baud,
                pins: 0x060E,
            };
            let fake = FakeJ2534::new(brand);
            let mut client = J2534Client::open(fake, "").unwrap();
            let err = profile.apply(&mut client).unwrap_err();
            assert!(
                err.to_string().contains("CAN-FD data phase rate"),
                "data_baud {data_baud}: {err}"
            );
            assert_eq!(client.raw.connect_calls, 0);
            assert!(client.raw.ioctl_calls.is_empty());
            assert!(client.channel().is_none());
        }

        let bad_arb = J2534BusProfile::CanFd {
            arb_baud: 123_456,
            data_baud: 2_000_000,
            pins: 0x060E,
        };
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        let err = bad_arb.apply(&mut client).unwrap_err();
        assert!(err.to_string().contains("baud"), "{err}");
        assert_eq!(client.raw.connect_calls, 0);

        // Client-side SET_CONFIG validation rejects bad pins / FD rates
        // before invoking the driver ioctl.
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client
            .connect(PROTOCOL_CAN_PS, CAN_ID_BOTH, 500_000)
            .unwrap();
        let err = client.set_config(7, J1962_PINS, 0).unwrap_err();
        assert!(err.to_string().contains("J1962_PINS"), "{err}");
        let err = client.set_config(7, J1962_PINS, 0x0606).unwrap_err();
        assert!(err.to_string().contains("J1962_PINS"), "{err}");
        let err = client
            .set_config(7, FD_CAN_DATA_PHASE_RATE, 3_000_000)
            .unwrap_err();
        assert!(err.to_string().contains("CAN-FD data phase rate"), "{err}");
        let err = client
            .set_config(7, FD_ISO15765_TX_DATA_LENGTH, 65)
            .unwrap_err();
        assert!(err.to_string().contains("TX data length"), "{err}");
        let err = client
            .set_config(7, SW_CAN_SPEEDCHANGE_ENABLE, 2)
            .unwrap_err();
        assert!(
            err.to_string().contains("SW_CAN_SPEEDCHANGE_ENABLE"),
            "{err}"
        );
        assert!(client.raw.set_config_calls.is_empty());
        assert!(client.raw.ioctl_calls.is_empty());
    }

    #[test]
    fn fd_64_byte_tx_rx_roundtrip_over_fake_and_transport() {
        let brand = by_id("renault").unwrap();
        let profile = J2534BusProfile::CanFd {
            arb_baud: 500_000,
            data_baud: 2_000_000,
            pins: 0x060E,
        };
        let payload: Vec<u8> = (0..64u8)
            .map(|i| i.wrapping_mul(3).wrapping_add(1))
            .collect();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client.raw.loopback = true;
        profile.apply(&mut client).unwrap();

        let tx = Frame::standard(0x7E0, payload.clone());
        client.write_frame(&tx).unwrap();
        assert_eq!(client.raw.written_msgs.len(), 1);
        let raw_msg = client.raw.written_msgs[0];
        assert_eq!(raw_msg.protocol_id, PROTOCOL_FD_ISO15765_PS);
        assert_eq!(raw_msg.data_size, 4 + 64);
        assert_eq!(&raw_msg.data()[..4], &0x7E0u32.to_be_bytes());
        assert_eq!(&raw_msg.data()[4..], payload.as_slice());
        assert_eq!(
            raw_msg.tx_flags & (FD_FRAME | CAN_FD_BRS),
            FD_FRAME | CAN_FD_BRS
        );
        assert_eq!(raw_msg.tx_flags & CAN_29BIT_ID, 0);
        let rx = client.read_frames(1, 100).unwrap();
        assert_eq!(rx, vec![tx]);

        // 29-bit extended FD frame preserves id and 64-byte payload.
        let ext_payload: Vec<u8> = (0..64u8).map(|i| 0xFF - i).collect();
        let ext = Frame::extended(0x18DAF110, ext_payload);
        client.write_frame(&ext).unwrap();
        let raw_ext = client.raw.written_msgs[1];
        assert_eq!(raw_ext.tx_flags & CAN_29BIT_ID, CAN_29BIT_ID);
        assert_eq!(
            raw_ext.tx_flags & (FD_FRAME | CAN_FD_BRS),
            FD_FRAME | CAN_FD_BRS
        );
        assert_eq!(raw_ext.data_size, 4 + 64);
        let rx_ext = client.read_frames(1, 100).unwrap();
        assert_eq!(rx_ext, vec![ext]);

        // Over-64-byte FD payload is rejected before the driver write.
        let err = client
            .write_frame(&Frame::standard(0x7E0, vec![0u8; 65]))
            .unwrap_err();
        assert!(err.to_string().contains("64"), "{err}");
        assert_eq!(client.raw.written_msgs.len(), 2);

        // Classic CAN profiles never set FD flags.
        let classic_fake = FakeJ2534::new(brand);
        let mut classic = J2534Client::open(classic_fake, "").unwrap();
        J2534BusProfile::HsCan.apply(&mut classic).unwrap();
        classic.raw.loopback = true;
        let classic_frame = Frame::standard(0x7E0, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        classic.write_frame(&classic_frame).unwrap();
        assert_eq!(
            classic.raw.written_msgs[0].tx_flags & (FD_FRAME | CAN_FD_BRS),
            0
        );
        assert_eq!(classic.read_frames(1, 100).unwrap(), vec![classic_frame]);

        // 64-byte roundtrip through J2534Transport (send + recv).
        let transport_fake = FakeJ2534::new(brand);
        let mut transport_client = J2534Client::open(transport_fake, "").unwrap();
        transport_client.raw.loopback = true;
        profile.apply(&mut transport_client).unwrap();
        let mut transport =
            J2534Transport::with_recv_timeout(transport_client, Duration::from_millis(200));
        let fd_frame = Frame::extended(0x18DA10F1, (0..64u8).collect());
        transport.send(&fd_frame).unwrap();
        assert_eq!(transport.recv().unwrap(), Some(fd_frame));
        let raw_sent = transport.client().raw.written_msgs[0];
        assert_eq!(
            raw_sent.tx_flags & (CAN_29BIT_ID | FD_FRAME | CAN_FD_BRS),
            CAN_29BIT_ID | FD_FRAME | CAN_FD_BRS
        );
        assert_eq!(raw_sent.data_size, 4 + 64);
    }

    #[test]
    fn validate_j1962_pins_and_kline_pins_directly() {
        for good in [
            0x0100, 0x0300, 0x0700, 0x0800, 0x0900, 0x0C00, 0x0D00, 0x0F00, 0x060E, 0x030B, 0x0109,
            0x0C0D,
        ] {
            validate_j1962_pins(good).unwrap();
        }
        for bad in [
            0,
            0x0006,
            0x0010,
            0x0400,
            0x0500,
            0x1000,
            0x1100,
            0x0606,
            0x0100_0000,
            0xFFFF,
        ] {
            assert!(validate_j1962_pins(bad).is_err(), "0x{bad:04X}");
        }
        for pin in KLINE_ALLOWED_PINS {
            validate_kline_pin(pin).unwrap();
        }
        for pin in [0u8, 2, 4, 5, 6, 10, 11, 14, 16, 17, 255] {
            assert!(validate_kline_pin(pin).is_err(), "pin {pin}");
        }
    }
}
