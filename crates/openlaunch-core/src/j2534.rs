//! SAE J2534 Pass-Thru support (Windows DLLs via std-only FFI).
//!
//! Layouts and constants follow the classic J2534-1 v04.04 headers
//! (`PASSTHRU_MSG` with the inline 4128-byte data union, protocol ids
//! CAN=5 / ISO15765=6 / ISO14230=4). The DLL is loaded dynamically with
//! `LoadLibraryA`/`GetProcAddress` on Windows; nothing is linked at
//! build time. Protocol logic sits behind the [`RawJ2534`] trait so the
//! full client/transport stack is testable against a fake DLL on any OS.
//!
//! [`J2534Transport`] adapts a connected channel to this crate's frame
//! [`Transport`] trait, so every UDS/OBD command works over a J2534 VCI
//! (CAN protocol, raw frames: 4-byte big-endian CAN id + payload).
//!
//! Field-hardening notes (from the J2534 literature; still to be proven
//! against a real DLL/vehicle): CAN baud rates are validated against the
//! standard set {125k, 250k, 500k, 1M} before `PassThruConnect` is
//! called, because drivers reject others with opaque errors; ISO15765
//! channels receive no messages until a FLOW_CONTROL_FILTER is installed
//! (`ERR_NO_FLOW_CONTROL`), see
//! [`J2534Client::install_flow_control_filter`]; and channel access is
//! `&mut`-gated by the client API (one user thread per channel — share a
//! client across threads only behind an external mutex).

use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const PROTOCOL_J1850_VPW: u32 = 1;
pub const PROTOCOL_J1850_PWM: u32 = 2;
pub const PROTOCOL_ISO9141: u32 = 3;
pub const PROTOCOL_ISO14230: u32 = 4;
pub const PROTOCOL_CAN: u32 = 5;
pub const PROTOCOL_ISO15765: u32 = 6;

/// Connect flag: 29-bit CAN identifiers.
pub const CAN_29BIT_ID: u32 = 0x0000_0100;
/// Connect flag: accept both standard and extended CAN ids.
pub const CAN_ID_BOTH: u32 = 0x0000_0800;
/// ISO-TP flag: pad frames to full CAN frame size with zeroes.
pub const ISO15765_FRAME_PAD: u32 = 0x0000_0040;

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

/// Raw J2534 entry points used by this crate (one connected device).
pub trait RawJ2534 {
    fn open(&mut self, name: &str) -> Result<u32>;
    fn connect(&mut self, device: u32, protocol: u32, flags: u32, baud: u32) -> Result<u32>;
    fn disconnect(&mut self, channel: u32) -> Result<()>;
    fn close(&mut self, device: u32) -> Result<()>;
    fn write_msgs(&mut self, channel: u32, msgs: &[PassthruMsg]) -> Result<()>;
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

/// Standard CAN baud rates accepted by Pass-Thru drivers.
pub const CAN_STANDARD_BAUDS: [u32; 4] = [125_000, 250_000, 500_000, 1_000_000];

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

    /// CAN/ISO15765 channels only accept the standard baud rates; other
    /// protocols keep their own rates and are not validated here.
    pub fn validate_baud(protocol: u32, baud: u32) -> Result<()> {
        if (protocol == PROTOCOL_CAN || protocol == PROTOCOL_ISO15765)
            && !CAN_STANDARD_BAUDS.contains(&baud) {
                return Err(Error::Protocol(format!(
                    "unsupported CAN baud {baud} (supported: {})",
                    CAN_STANDARD_BAUDS
                        .iter()
                        .map(|b| b.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )));
            }
        Ok(())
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

    /// Install the FLOW_CONTROL_FILTER an ISO15765 channel needs before
    /// it delivers ECU responses: pattern = `rx_id` (the ECU id we listen
    /// to), flow-control = `tx_id` (the id flow-control frames are sent
    /// to). Filter messages carry just the 4-byte big-endian CAN id, as
    /// in classic J2534 examples. Returns the driver filter id.
    pub fn install_flow_control_filter(&mut self, rx_id: u32, tx_id: u32) -> Result<u32> {
        if self.protocol != PROTOCOL_ISO15765 {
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

    /// Queue one CAN frame: data = 4-byte big-endian CAN id + payload.
    pub fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        let channel = self.channel_or_err()?;
        let mut bytes = Vec::with_capacity(4 + frame.data.len());
        bytes.extend_from_slice(&frame.id.to_be_bytes());
        bytes.extend_from_slice(&frame.data);
        let tx_flags = if frame.extended || frame.id > 0x7FF {
            CAN_29BIT_ID
        } else {
            0
        };
        let msg = PassthruMsg::new(self.protocol, tx_flags, &bytes);
        self.raw.write_msgs(channel, &[msg])
    }

    /// Read up to `max` CAN frames within `timeout_ms` (empty = none).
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
    Some(Frame {
        id,
        extended: id > 0x7FF,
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
    connect: unsafe extern "system" fn(u32, u32, u32, u32, ResourceStruct, *mut u32) -> i32,
    disconnect: unsafe extern "system" fn(u32) -> i32,
    read_msgs: unsafe extern "system" fn(u32, *mut PassthruMsg, *mut u32, u32) -> i32,
    write_msgs: unsafe extern "system" fn(u32, *const PassthruMsg, *mut u32) -> i32,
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
    get_last_error: Option<unsafe extern "system" fn(*mut u8) -> i32>,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct ResourceStruct {
    connector: u32,
    num_resources: u32,
    resources: *mut u32,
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
                    return Err(Error::Protocol(format!(
                        "{path} does not export {}",
                        $proc
                    )));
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
        // PassThruStartMsgFilter is optional in some older drivers;
        // resolve it without failing the whole load.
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
        Ok(WinJ2534 {
            module,
            fns: WinFns {
                open: sym!("PassThruOpen", unsafe extern "system" fn(*const u8, *mut u32) -> i32),
                close: sym!("PassThruClose", unsafe extern "system" fn(u32) -> i32),
                connect: sym!(
                    "PassThruConnect",
                    unsafe extern "system" fn(u32, u32, u32, u32, ResourceStruct, *mut u32) -> i32
                ),
                disconnect: sym!("PassThruDisconnect", unsafe extern "system" fn(u32) -> i32),
                read_msgs: sym!(
                    "PassThruReadMsgs",
                    unsafe extern "system" fn(u32, *mut PassthruMsg, *mut u32, u32) -> i32
                ),
                write_msgs: sym!(
                    "PassThruWriteMsgs",
                    unsafe extern "system" fn(u32, *const PassthruMsg, *mut u32) -> i32
                ),
                start_filter,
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
        let resources = ResourceStruct {
            connector: 1, // J1962_CONNECTOR
            num_resources: 0,
            resources: core::ptr::null_mut(),
        };
        let status = unsafe {
            (self.fns.connect)(
                device,
                protocol,
                flags,
                baud,
                resources,
                &mut channel_id,
            )
        };
        self.check(status as u32)?;
        Ok(channel_id)
    }

    fn disconnect(&mut self, channel: u32) -> Result<()> {
        self.check(unsafe { (self.fns.disconnect)(channel) } as u32)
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
        let status = unsafe {
            (self.fns.write_msgs)(channel, msgs.as_ptr(), &mut count)
        };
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
        let status = unsafe {
            (self.fns.read_msgs)(channel, buffer.as_mut_ptr(), &mut count, timeout_ms)
        } as u32;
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

    type FilterRecord = (u32, Vec<u8>, Vec<u8>, Vec<u8>);

    struct FakeJ2534 {
        bus: MockTransport,
        opened: Option<String>,
        connected_protocol: Option<u32>,
        connect_calls: usize,
        written: Vec<Frame>,
        // (filter_type, mask_data, pattern_data, flow_data)
        filters: Vec<FilterRecord>,
    }

    impl FakeJ2534 {
        fn new(brand: &'static crate::brands::BrandProfile) -> Self {
            FakeJ2534 {
                bus: MockTransport::new(brand),
                opened: None,
                connected_protocol: None,
                connect_calls: 0,
                written: Vec::new(),
                filters: Vec::new(),
            }
        }
    }

    impl RawJ2534 for FakeJ2534 {
        fn open(&mut self, name: &str) -> Result<u32> {
            self.opened = Some(name.to_string());
            Ok(1)
        }
        fn connect(&mut self, _device: u32, protocol: u32, _flags: u32, _baud: u32) -> Result<u32> {
            self.connected_protocol = Some(protocol);
            self.connect_calls += 1;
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
                if let Some(frame) = msg_to_frame(msg) {
                    self.written.push(frame.clone());
                    self.bus.send(&frame)?;
                }
            }
            Ok(())
        }
        fn read_msgs(
            &mut self,
            _channel: u32,
            max: usize,
            _timeout_ms: u32,
        ) -> Result<Option<Vec<PassthruMsg>>> {
            let mut out = Vec::new();
            while out.len() < max {
                match self.bus.recv()? {
                    Some(frame) => {
                        let mut bytes = frame.id.to_be_bytes().to_vec();
                        bytes.extend_from_slice(&frame.data);
                        out.push(PassthruMsg::new(PROTOCOL_CAN, 0, &bytes));
                    }
                    None => break,
                }
            }
            Ok(if out.is_empty() { None } else { Some(out) })
        }
    }

    #[test]
    fn msg_layout_and_protocol_constants() {
        assert_eq!(std::mem::size_of::<PassthruMsg>(), 24 + 4128);
        assert_eq!(PROTOCOL_CAN, 5);
        assert_eq!(PROTOCOL_ISO15765, 6);
        assert_eq!(PROTOCOL_ISO14230, 4);
        assert_eq!(CAN_29BIT_ID, 0x100);
        assert_eq!(ISO15765_FRAME_PAD, 0x40);
        let msg = PassthruMsg::new(PROTOCOL_CAN, 0, &[0xDE, 0xAD]);
        assert_eq!(msg.data_size, 2);
        assert_eq!(msg.extra_data_index, 2);
        assert_eq!(msg.data(), &[0xDE, 0xAD]);
    }

    #[test]
    fn client_open_connect_write_read_roundtrip() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "FakeVCI").unwrap();
        client.connect(PROTOCOL_CAN, 0, 500_000).unwrap();
        assert_eq!(client.channel(), Some(7));
        assert_eq!(client.protocol(), PROTOCOL_CAN);
        client
            .write_frame(&Frame::standard(0x7E0, vec![0x02, 0x10, 0x03]))
            .unwrap();
        assert_eq!(client.raw.written.len(), 1);
        assert_eq!(client.raw.written[0].id, 0x7E0);
        assert_eq!(client.raw.written[0].data, vec![0x02, 0x10, 0x03]);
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
        let mut transport =
            J2534Transport::with_recv_timeout(client, Duration::from_millis(500));
        let mut uds = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        assert_eq!(uds.read_vin(req).unwrap(), brand.vin);
        uds.diagnostic_session_control(req, crate::sim::SESSION_EXTENDED)
            .unwrap();
        uds.security_access(req, 0x01, crate::sim::sim_key_for_seed)
            .unwrap();
        let coding: Vec<u8> = (0..16u8).collect();
        uds.write_did(req, crate::sim::WRITABLE_CODING_DID, &coding).unwrap();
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
        for bad in [123_456u32, 9_600, 0] {
            let err = client.connect(PROTOCOL_CAN, 0, bad).unwrap_err();
            assert!(err.to_string().contains("baud"), "baud {bad}: {err}");
        }
        // Raw DLL connect must not have been attempted for invalid bauds.
        assert_eq!(client.raw.connect_calls, 0);
        assert!(client.channel().is_none());
        let err = client.connect(PROTOCOL_ISO15765, 0, 33_333).unwrap_err();
        assert!(err.to_string().contains("baud"), "{err}");
        assert_eq!(client.raw.connect_calls, 0);

        for good in [125_000u32, 250_000, 500_000, 1_000_000] {
            client.connect(PROTOCOL_CAN, 0, good).unwrap();
            client.disconnect().unwrap();
        }
        assert_eq!(client.raw.connect_calls, 4);
    }

    #[test]
    fn flow_control_filter_installed_for_iso15765() {
        let brand = by_id("renault").unwrap();
        let fake = FakeJ2534::new(brand);
        let mut client = J2534Client::open(fake, "").unwrap();
        client.connect(PROTOCOL_ISO15765, CAN_ID_BOTH, 500_000).unwrap();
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

        // Flow-control filters only make sense on ISO15765 channels.
        let mut can_client = J2534Client::open(FakeJ2534::new(brand), "").unwrap();
        can_client.connect(PROTOCOL_CAN, 0, 500_000).unwrap();
        let err = can_client.install_flow_control_filter(0x7E8, 0x7E0).unwrap_err();
        assert!(err.to_string().contains("ISO15765"), "{err}");
        assert!(can_client.raw.filters.is_empty());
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
        let mut transport =
            J2534Transport::with_recv_timeout(client, Duration::from_millis(300));
        let mut uds = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let start = Instant::now();
        match uds.read_vin(0x7E0) {
            Err(Error::Timeout) => {}
            other => panic!("expected Timeout, got {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
