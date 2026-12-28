//! Linux SocketCAN raw-frame transport (std-only, direct libc FFI).
//!
//! Works with real CAN interfaces (`can0`, `can1`, ...) as well as virtual
//! `vcan0` buses used by the simulator. No external crates are required:
//! the few libc symbols needed (`socket`, `bind`, `setsockopt`,
//! `if_nametoindex`, `close`) are declared here and linked from the system C
//! library.
//!
//! Frame layout is the kernel's `struct canfd_frame` when the socket
//! accepts CAN FD frames (`CAN_RAW_FD_FRAMES`, 64 data bytes), falling
//! back to the classical `struct can_frame` (8 data bytes) otherwise.

use crate::transport::{Error, Frame, Result, Transport};
use std::ffi::CString;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::raw::{c_char, c_int, c_long, c_uint, c_void};
use std::time::Duration;

const AF_CAN: c_int = 29;
const SOCK_RAW: c_int = 3;
const SOCK_CLOEXEC: c_int = 0x80000;
const CAN_RAW: c_int = 1;
const SOL_SOCKET: c_int = 1;
const SOL_CAN_RAW: c_int = 101;
const CAN_RAW_FD_FRAMES: c_int = 5;
const SO_RCVTIMEO: c_int = 20;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const O_NONBLOCK: c_int = 0o4000;

const CAN_EFF_FLAG: u32 = 0x8000_0000;
const CAN_RTR_FLAG: u32 = 0x4000_0000;
const CAN_ERR_FLAG: u32 = 0x2000_0000;
const CAN_EFF_MASK: u32 = 0x1FFF_FFFF;
const CAN_SFF_MASK: u32 = 0x0000_07FF;

/// Default time a blocking [`recv`](Transport::recv) waits for a frame before
/// reporting "no frame" (`Ok(None)`).
pub const DEFAULT_READ_TIMEOUT: Duration = Duration::from_millis(250);

extern "C" {
    fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    fn bind(sockfd: c_int, addr: *const c_void, addrlen: u32) -> c_int;
    fn setsockopt(
        sockfd: c_int,
        level: c_int,
        optname: c_int,
        optval: *const c_void,
        optlen: u32,
    ) -> c_int;
    fn if_nametoindex(ifname: *const c_char) -> c_uint;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
}

/// Kernel `struct can_frame` (16 bytes, classical CAN).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CanFrameRaw {
    can_id: u32,
    len: u8,
    pad: u8,
    res0: u8,
    len8_dlc: u8,
    data: [u8; 8],
}

/// Kernel `struct sockaddr_can` (24 bytes on Linux).
#[repr(C)]
struct SockaddrCan {
    can_family: u16,
    can_ifindex: i32,
    can_addr: [u8; 16],
}

#[repr(C)]
struct Timeval {
    tv_sec: c_long,
    tv_usec: c_long,
}

/// Kernel `struct canfd_frame` (72 bytes, CAN FD).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CanFdFrameRaw {
    can_id: u32,
    len: u8,
    flags: u8,
    res0: u8,
    res1: u8,
    data: [u8; 64],
}

const _: () = assert!(std::mem::size_of::<CanFrameRaw>() == 16);
const _: () = assert!(std::mem::size_of::<CanFdFrameRaw>() == 72);
const _: () = assert!(std::mem::size_of::<SockaddrCan>() == 24);

impl CanFdFrameRaw {
    fn to_frame(self) -> Option<Frame> {
        if self.can_id & (CAN_ERR_FLAG | CAN_RTR_FLAG) != 0 {
            return None;
        }
        let len = self.len as usize;
        if len == 0 || len > 64 {
            return None;
        }
        let extended = self.can_id & CAN_EFF_FLAG != 0;
        let id = self.can_id & CAN_EFF_MASK;
        if !extended && id > CAN_SFF_MASK {
            return None;
        }
        Some(Frame {
            id,
            extended,
            data: self.data[..len].to_vec(),
        })
    }

    fn from_frame(frame: &Frame) -> Result<Self> {
        if frame.extended {
            if frame.id > CAN_EFF_MASK {
                return Err(Error::Protocol(format!(
                    "29-bit CAN id 0x{:X} out of range",
                    frame.id
                )));
            }
        } else if frame.id > CAN_SFF_MASK {
            return Err(Error::Protocol(format!(
                "11-bit CAN id 0x{:X} out of range",
                frame.id
            )));
        }
        if frame.data.len() > 64 {
            return Err(Error::Protocol(format!(
                "CAN FD frame payload {} bytes exceeds 64 bytes",
                frame.data.len()
            )));
        }
        let mut data = [0u8; 64];
        data[..frame.data.len()].copy_from_slice(&frame.data);
        let mut can_id = frame.id;
        if frame.extended {
            can_id |= CAN_EFF_FLAG;
        }
        Ok(CanFdFrameRaw {
            can_id,
            len: frame.data.len() as u8,
            flags: 0,
            res0: 0,
            res1: 0,
            data,
        })
    }

    fn as_bytes(&self) -> [u8; 72] {
        let mut out = [0u8; 72];
        out[..4].copy_from_slice(&self.can_id.to_ne_bytes());
        out[4] = self.len;
        out[5] = self.flags;
        out[8..72].copy_from_slice(&self.data);
        out
    }

    fn from_bytes(bytes: &[u8; 72]) -> Self {
        let mut data = [0u8; 64];
        data.copy_from_slice(&bytes[8..72]);
        CanFdFrameRaw {
            can_id: u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            len: bytes[4],
            flags: bytes[5],
            res0: bytes[6],
            res1: bytes[7],
            data,
        }
    }
}

impl CanFrameRaw {
    fn to_frame(self) -> Option<Frame> {
        if self.can_id & (CAN_ERR_FLAG | CAN_RTR_FLAG) != 0 {
            return None;
        }
        let len = self.len as usize;
        if len == 0 || len > 8 {
            return None;
        }
        let extended = self.can_id & CAN_EFF_FLAG != 0;
        let id = self.can_id & CAN_EFF_MASK;
        if !extended && id > CAN_SFF_MASK {
            return None;
        }
        Some(Frame {
            id,
            extended,
            data: self.data[..len].to_vec(),
        })
    }

    fn from_frame(frame: &Frame) -> Result<Self> {
        if frame.extended {
            if frame.id > CAN_EFF_MASK {
                return Err(Error::Protocol(format!(
                    "29-bit CAN id 0x{:X} out of range",
                    frame.id
                )));
            }
        } else if frame.id > CAN_SFF_MASK {
            return Err(Error::Protocol(format!(
                "11-bit CAN id 0x{:X} out of range",
                frame.id
            )));
        }
        if frame.data.len() > 8 {
            return Err(Error::Protocol(format!(
                "CAN frame payload {} bytes exceeds 8 bytes",
                frame.data.len()
            )));
        }
        let mut data = [0u8; 8];
        data[..frame.data.len()].copy_from_slice(&frame.data);
        let mut can_id = frame.id;
        if frame.extended {
            can_id |= CAN_EFF_FLAG;
        }
        Ok(CanFrameRaw {
            can_id,
            len: frame.data.len() as u8,
            pad: 0,
            res0: 0,
            len8_dlc: 0,
            data,
        })
    }

    fn as_bytes(&self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[..4].copy_from_slice(&self.can_id.to_ne_bytes());
        out[4] = self.len;
        out[5] = self.pad;
        out[6] = self.res0;
        out[7] = self.len8_dlc;
        out[8..16].copy_from_slice(&self.data);
        out
    }

    fn from_bytes(bytes: &[u8; 16]) -> Self {
        let mut data = [0u8; 8];
        data.copy_from_slice(&bytes[8..16]);
        CanFrameRaw {
            can_id: u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            len: bytes[4],
            pad: bytes[5],
            res0: bytes[6],
            len8_dlc: bytes[7],
            data,
        }
    }
}

fn duration_to_timeval(timeout: Duration) -> Timeval {
    Timeval {
        tv_sec: timeout.as_secs() as c_long,
        tv_usec: timeout.subsec_micros() as c_long,
    }
}

/// Linux SocketCAN raw-frame transport bound to one CAN interface.
pub struct SocketCanTransport {
    file: File,
    interface: String,
    timeout: Duration,
    fd_enabled: bool,
}

impl SocketCanTransport {
    /// Open `iface` with the default 250 ms receive timeout.
    pub fn open(iface: &str) -> Result<Self> {
        Self::open_with_timeout(iface, DEFAULT_READ_TIMEOUT)
    }

    /// Open and bind a raw CAN socket on `iface`. Fails with a helpful message
    /// when the interface does not exist (e.g. `vcan0` not created yet).
    pub fn open_with_timeout(iface: &str, timeout: Duration) -> Result<Self> {
        if iface.is_empty() {
            return Err(Error::Protocol("empty CAN interface name".into()));
        }
        let c_iface = CString::new(iface)
            .map_err(|_| Error::Protocol(format!("invalid CAN interface name '{iface}'")))?;
        let ifindex = unsafe { if_nametoindex(c_iface.as_ptr()) };
        if ifindex == 0 {
            return Err(Error::Io(format!(
                "CAN interface '{iface}' not found (for a virtual bus: sudo modprobe vcan; sudo ip link add dev {iface} type vcan; sudo ip link set up {iface})"
            )));
        }

        let fd = unsafe { socket(AF_CAN, SOCK_RAW | SOCK_CLOEXEC, CAN_RAW) };
        if fd < 0 {
            return Err(Error::Io(format!(
                "socket(AF_CAN, CAN_RAW): {}",
                std::io::Error::last_os_error()
            )));
        }
        let addr = SockaddrCan {
            can_family: AF_CAN as u16,
            can_ifindex: ifindex as i32,
            can_addr: [0u8; 16],
        };
        let rc = unsafe {
            bind(
                fd,
                &addr as *const SockaddrCan as *const c_void,
                std::mem::size_of::<SockaddrCan>() as u32,
            )
        };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            unsafe { close(fd) };
            return Err(Error::Io(format!("bind CAN socket to '{iface}': {err}")));
        }

        let tv = Timeval {
            tv_sec: timeout.as_secs() as c_long,
            tv_usec: timeout.subsec_micros() as c_long,
        };
        let rc = unsafe {
            setsockopt(
                fd,
                SOL_SOCKET,
                SO_RCVTIMEO,
                &tv as *const Timeval as *const c_void,
                std::mem::size_of::<Timeval>() as u32,
            )
        };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            unsafe { close(fd) };
            return Err(Error::Io(format!("set CAN receive timeout: {err}")));
        }

        // Best-effort CAN FD enable; classical framing still works when
        // the kernel/interface does not accept it.
        let fd_enabled = unsafe {
            let one: c_int = 1;
            setsockopt(
                fd,
                SOL_CAN_RAW,
                CAN_RAW_FD_FRAMES,
                &one as *const c_int as *const c_void,
                std::mem::size_of::<c_int>() as u32,
            ) == 0
        };

        let file = unsafe { File::from_raw_fd(fd as RawFd) };
        Ok(SocketCanTransport {
            file,
            interface: iface.to_string(),
            timeout,
            fd_enabled,
        })
    }

    pub fn interface(&self) -> &str {
        &self.interface
    }

    /// Whether CAN FD frames were enabled on this socket.
    pub fn fd_enabled(&self) -> bool {
        self.fd_enabled
    }

    fn write_raw(&mut self, bytes: &[u8]) -> Result<()> {
        let mut written = 0;
        while written < bytes.len() {
            match self.file.write(&bytes[written..]) {
                Ok(0) => return Err(Error::Io("CAN socket write returned 0".into())),
                Ok(n) => written += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::Io(format!("CAN send on {}: {e}", self.interface))),
            }
        }
        Ok(())
    }

    fn set_read_timeout(&self, timeout: Duration) -> Result<()> {
        let tv = duration_to_timeval(timeout);
        let rc = unsafe {
            setsockopt(
                self.file.as_raw_fd(),
                SOL_SOCKET,
                SO_RCVTIMEO,
                &tv as *const Timeval as *const c_void,
                std::mem::size_of::<Timeval>() as u32,
            )
        };
        if rc != 0 {
            return Err(Error::Io(format!(
                "set CAN receive timeout on {}: {}",
                self.interface,
                std::io::Error::last_os_error()
            )));
        }
        Ok(())
    }

    /// Decode one raw read buffer into a Frame using the socket's framing mode.
    fn decode_read(&self, buf: &[u8; 72], len: usize) -> Option<Frame> {
        match len {
            72 if self.fd_enabled => CanFdFrameRaw::from_bytes(buf).to_frame(),
            16 => {
                let mut classic = [0u8; 16];
                classic.copy_from_slice(&buf[..16]);
                CanFrameRaw::from_bytes(&classic).to_frame()
            }
            _ => None,
        }
    }
}

impl Transport for SocketCanTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        // Keep small payloads in classic `can_frame` form even when the
        // socket accepts CAN FD: CAN FD frame structures with <=8 data bytes
        // are ignored by Linux kernel ISO-TP sockets and by classic CAN
        // listeners. Only payloads that need >8 bytes use `canfd_frame`.
        if self.fd_enabled && frame.data.len() > 8 {
            let raw = CanFdFrameRaw::from_frame(frame)?;
            self.write_raw(&raw.as_bytes())
        } else {
            let raw = CanFrameRaw::from_frame(frame)?;
            self.write_raw(&raw.as_bytes())
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        let mut buf = [0u8; 72];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return Ok(None),
                Ok(n) => {
                    if let Some(frame) = self.decode_read(&buf, n) {
                        return Ok(Some(frame));
                    }
                    // Error/RTR/empty/wrong-size frame: ignore and keep waiting.
                }
                Err(e)
                    if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut =>
                {
                    return Ok(None)
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => {
                    return Err(Error::Io(format!(
                        "CAN receive on {}: {e}",
                        self.interface
                    )))
                }
            }
        }
    }

    fn drain_rx(&mut self) -> Vec<Frame> {
        // Linux treats SO_RCVTIMEO=0 as "wait forever", so also put the socket
        // in O_NONBLOCK mode for the duration of the drain: reads then stop
        // at the first WouldBlock instead of blocking on an idle bus.
        let mut drained = Vec::new();
        let fd = self.file.as_raw_fd();
        let flags = unsafe { fcntl(fd, F_GETFL) };
        if flags < 0 {
            return drained;
        }
        if unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } < 0 {
            return drained;
        }
        let timeout_zero = self.set_read_timeout(Duration::ZERO).is_ok();
        let mut buf = [0u8; 72];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(frame) = self.decode_read(&buf, n) {
                        drained.push(frame);
                    }
                }
                Err(e)
                    if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut =>
                {
                    break
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if timeout_zero {
            let _ = self.set_read_timeout(self.timeout);
        }
        let _ = unsafe { fcntl(fd, F_SETFL, flags) };
        drained
    }
}

impl crate::auto_detect::AutoTransport for SocketCanTransport {
    fn prepare_auto_phase(&mut self, _phase: crate::auto_detect::AutoPhase) -> Result<()> {
        // SocketCAN baud/bus mode is configured on the Linux interface (or by
        // the external CANable adapter); the probe simply sends frames on the
        // open interface. K-Line is not available over CAN.
        Ok(())
    }
}

/// Strict receive-only SocketCAN handle for passive sniffing.
///
/// The inner socket is never written to: this type exposes no `send` method
/// and does not implement [`Transport`], so `sniff-learn` physically cannot
/// put a frame on the bus through it. For extra safety configure the Linux
/// interface itself with `ip link set <iface> type can listen-only on`.
pub struct ListenOnlySocketCan {
    inner: SocketCanTransport,
}

impl ListenOnlySocketCan {
    /// Open `iface` in receive-only mode with the default 250 ms timeout.
    pub fn open(iface: &str) -> Result<Self> {
        Self::open_with_timeout(iface, DEFAULT_READ_TIMEOUT)
    }

    /// Open `iface` in receive-only mode with an explicit read timeout.
    pub fn open_with_timeout(iface: &str, timeout: Duration) -> Result<Self> {
        let inner = SocketCanTransport::open_with_timeout(iface, timeout)?;
        Ok(Self { inner })
    }

    /// Bound interface label.
    pub fn interface(&self) -> &str {
        self.inner.interface()
    }

    /// Receive the next bus frame; never transmits.
    pub fn recv_frame(&mut self) -> Result<Option<Frame>> {
        self.inner.recv()
    }
}

/// Serve a raw-frame backend (typically `MockTransport` / virtual ECU) on a
/// SocketCAN interface: every CAN frame received from the bus is fed into
/// `transport.send`, and whatever the backend queues is written back to the
/// bus. Runs until an I/O error occurs.
///
/// The simulator socket does not enable `CAN_RAW_RECV_OWN_MSGS`, so responses
/// written back to the bus are not echoed into its own receive path.
pub fn serve_socketcan_ecu<T: Transport>(iface: &str, transport: T) -> Result<()> {
    serve_socketcan_ecu_with_ready(iface, transport, || {})
}

/// Like [`serve_socketcan_ecu`], but invokes `on_ready` only after the raw
/// SocketCAN socket is bound, so callers can safely log readiness before the
/// receive loop starts (frames sent after the callback are queued by the
/// kernel and not lost).
pub fn serve_socketcan_ecu_with_ready<T: Transport, F: FnOnce()>(
    iface: &str,
    mut transport: T,
    on_ready: F,
) -> Result<()> {
    let mut bus = SocketCanTransport::open(iface)?;
    on_ready();
    loop {
        match bus.recv()? {
            Some(frame) => {
                // Frames not addressed to this backend's ECUs are ignored by
                // the backend (MockTransport returns Ok with no responses).
                if let Err(e) = transport.send(&frame) {
                    // A malformed/foreign ISO-TP sequence must not kill the
                    // bus server; skip that frame.
                    if matches!(e, Error::Io(_)) {
                        return Err(e);
                    }
                    continue;
                }
                while let Some(resp) = transport.recv()? {
                    if let Err(e) = bus.send(&resp) {
                        if matches!(e, Error::Io(_)) {
                            return Err(e);
                        }
                    }
                }
            }
            None => continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_layout_matches_kernel_struct() {
        assert_eq!(std::mem::size_of::<CanFrameRaw>(), 16);
        let raw = CanFrameRaw::from_frame(&Frame::standard(0x7E0, vec![2, 0x3E, 0x00])).unwrap();
        assert_eq!(raw.can_id, 0x7E0);
        assert_eq!(raw.len, 3);
        assert_eq!(raw.data[..3], [2, 0x3E, 0x00]);
        let bytes = raw.as_bytes();
        assert_eq!(u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]), 0x7E0);
        assert_eq!(bytes[4], 3);
        assert_eq!(bytes[8], 2);
        let back = CanFrameRaw::from_bytes(&bytes).to_frame().unwrap();
        assert_eq!(back, Frame::standard(0x7E0, vec![2, 0x3E, 0x00]));
    }

    #[test]
    fn extended_ids_roundtrip_with_eff_flag() {
        let frame = Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x00]);
        let raw = CanFrameRaw::from_frame(&frame).unwrap();
        assert_eq!(raw.can_id, 0x98DA10F1);
        assert_eq!(raw.to_frame().unwrap(), frame);
        let bytes = raw.as_bytes();
        assert_eq!(CanFrameRaw::from_bytes(&bytes).to_frame().unwrap(), frame);
    }

    #[test]
    fn rejects_invalid_ids_and_oversize_payloads() {
        assert!(CanFrameRaw::from_frame(&Frame::standard(0x800, vec![1])).is_err());
        assert!(CanFrameRaw::from_frame(&Frame::extended(0x2000_0000, vec![1])).is_err());
        assert!(CanFrameRaw::from_frame(&Frame::standard(0x7E0, vec![0; 9])).is_err());
        assert!(CanFrameRaw::from_frame(&Frame::standard(0x7E0, vec![])).is_ok());
    }

    #[test]
    fn skips_error_remote_and_empty_frames() {
        let err = CanFrameRaw {
            can_id: CAN_ERR_FLAG | 0x001,
            len: 8,
            pad: 0,
            res0: 0,
            len8_dlc: 0,
            data: [0; 8],
        };
        assert!(err.to_frame().is_none());
        let rtr = CanFrameRaw {
            can_id: CAN_RTR_FLAG | 0x7E0,
            len: 0,
            pad: 0,
            res0: 0,
            len8_dlc: 0,
            data: [0; 8],
        };
        assert!(rtr.to_frame().is_none());
        let empty = CanFrameRaw {
            can_id: 0x7E0,
            len: 0,
            pad: 0,
            res0: 0,
            len8_dlc: 0,
            data: [0; 8],
        };
        assert!(empty.to_frame().is_none());
    }

    #[test]
    fn fd_layout_and_conversion() {
        assert_eq!(std::mem::size_of::<CanFdFrameRaw>(), 72);
        let data: Vec<u8> = (0..64u8).collect();
        let frame = Frame::standard(0x7E0, data.clone());
        let raw = CanFdFrameRaw::from_frame(&frame).unwrap();
        assert_eq!(raw.len, 64);
        assert_eq!(raw.to_frame().unwrap(), frame);
        assert!(CanFdFrameRaw::from_frame(&Frame::standard(0x7E0, vec![0; 65])).is_err());
        let ext = Frame::extended(0x18DA10F1, vec![0xAA; 62]);
        let raw = CanFdFrameRaw::from_frame(&ext).unwrap();
        assert_eq!(raw.can_id, 0x98DA10F1);
        assert_eq!(raw.to_frame().unwrap(), ext);
    }

    #[test]
    fn duration_to_timeval_splits_seconds_and_micros() {
        let tv = duration_to_timeval(Duration::from_millis(250));
        assert_eq!(tv.tv_sec, 0);
        assert_eq!(tv.tv_usec, 250_000);
        let tv = duration_to_timeval(Duration::from_micros(1_500_250));
        assert_eq!(tv.tv_sec, 1);
        assert_eq!(tv.tv_usec, 500_250);
    }

    #[test]
    fn nonexistent_interface_reports_helpful_error() {
        let err = match SocketCanTransport::open("ol_nope0") {
            Ok(_) => panic!("expected missing interface error"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("not found"), "unexpected error: {err}");
        assert!(err.contains("vcan"), "unexpected error: {err}");
    }
}
