//! Serial port HAL backed by the `serialport` crate.
//!
//! Replaces the old `stty` / raw Win32 implementation with cross-platform
//! `serialport` 4.x configured for raw 8N1 (no flow control). The existing
//! [`SerialPort::open`] signature is preserved; it now uses a finite default
//! read timeout ([`DEFAULT_OPEN_TIMEOUT`]) instead of blocking forever, and
//! [`SerialPort::open_with_timeout`] lets callers choose the I/O timeout.
//!
//! USB diagnostic adapter discovery uses `serialport::available_ports()`.
//! Because the crate is built with `default-features = false` (no libudev on
//! Linux), Linux entries without USB metadata are enriched from
//! `/sys/class/tty/<tty>/device` walking up to the USB device directory for
//! `idVendor`/`idProduct`/`serial`/`manufacturer`/`product`. Known USB-UART
//! bridge chipsets used by diagnostic cables (FTDI `0403`, WCH CH340/CH341
//! `1a86`, Silicon Labs CP210x `10c4`, Prolific PL2303 `067b`) are classified
//! by vendor ID. Only ports actually reported by the OS are returned; no
//! devices are fabricated.

use crate::transport::{Error, Result};
use std::io::{Read, Write};
use std::time::Duration;

/// Standard K-Line diagnostic baud rate (ISO 9141-2 / ISO 14230 / KWP1281).
pub const KLINE_BAUD_RATE: u32 = 10_400;
/// Default read/write timeout for [`SerialPort::open`].
pub const DEFAULT_OPEN_TIMEOUT: Duration = Duration::from_secs(2);
/// Upper bound accepted by [`validate_baud_rate`].
pub const MAX_BAUD_RATE: u32 = 4_000_000;
/// Common serial baud rates, including the K-Line `10400` rate.
pub const COMMON_BAUD_RATES: &[u32] = &[
    50, 75, 110, 134, 150, 200, 300, 600, 1_200, 1_800, 2_400, 4_800, 9_600, 10_400, 14_400,
    19_200, 28_800, 38_400, 57_600, 115_200, 230_400, 460_800, 500_000, 576_000, 921_600,
    1_000_000, 1_500_000, 2_000_000, 3_000_000, 4_000_000,
];

/// USB vendor IDs of common diagnostic-cable bridge chipsets.
pub const FTDI_VID: u16 = 0x0403;
pub const WCH_CH34X_VID: u16 = 0x1A86;
pub const SILABS_CP210X_VID: u16 = 0x10C4;
pub const PROLIFIC_VID: u16 = 0x067B;

fn serial_error(context: &str, err: serialport::Error) -> Error {
    Error::Io(format!("{context}: {err}"))
}

/// Validate a requested baud rate before handing it to the OS/serial driver.
///
/// `10400` is accepted (it is not a standard POSIX `B*` constant on all
/// platforms, but `serialport` maps it through Linux `termios2`/`BOTHER` or
/// the driver's custom-divisor path).
pub fn validate_baud_rate(baud: u32) -> Result<()> {
    if baud == 0 {
        return Err(Error::Io("invalid serial baud rate 0".into()));
    }
    if baud > MAX_BAUD_RATE {
        return Err(Error::Io(format!(
            "invalid serial baud rate {baud}: exceeds maximum {MAX_BAUD_RATE}"
        )));
    }
    Ok(())
}

/// Whether `baud` is in the list of common serial/K-Line baud rates.
pub fn is_common_baud_rate(baud: u32) -> bool {
    COMMON_BAUD_RATES.contains(&baud)
}

/// Owned serial port handle configured for raw binary I/O (8N1, no flow
/// control).
///
/// `Read`/`Write` delegate to `serialport`; reads return an
/// `io::ErrorKind::TimedOut` error when no bytes arrive within the configured
/// timeout rather than blocking forever. `Write::flush` waits for the driver
/// to drain the output buffer.
pub struct SerialPort {
    inner: Box<dyn serialport::SerialPort>,
}

impl SerialPort {
    /// Open and configure `path` at `baud` (raw 8N1, no flow control) with
    /// [`DEFAULT_OPEN_TIMEOUT`].
    pub fn open(path: &str, baud: u32) -> Result<Self> {
        Self::open_with_timeout(path, baud, DEFAULT_OPEN_TIMEOUT)
    }

    /// Open and configure `path` at `baud` (raw 8N1, no flow control) with an
    /// explicit I/O timeout. A zero timeout performs non-blocking/polling I/O.
    pub fn open_with_timeout(path: &str, baud: u32, timeout: Duration) -> Result<Self> {
        validate_baud_rate(baud)?;
        let inner = serialport::new(path, baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(timeout)
            .open()
            .map_err(|e| {
                Error::Io(format!("open serial {path} at {baud} baud: {e}"))
            })?;
        Ok(SerialPort { inner })
    }

    /// Assert (`true`) or clear (`false`) the DTR control line.
    pub fn set_dtr(&mut self, on: bool) -> Result<()> {
        self.inner
            .write_data_terminal_ready(on)
            .map_err(|e| serial_error("set DTR", e))
    }

    /// Assert (`true`) or clear (`false`) the RTS control line.
    pub fn set_rts(&mut self, on: bool) -> Result<()> {
        self.inner
            .write_request_to_send(on)
            .map_err(|e| serial_error("set RTS", e))
    }

    /// Start transmitting a break (drive the TX/K-Line low).
    pub fn set_break(&mut self) -> Result<()> {
        serialport::SerialPort::set_break(self.inner.as_ref())
            .map_err(|e| serial_error("set break", e))
    }

    /// Stop transmitting a break (release the line high/idle).
    pub fn clear_break(&mut self) -> Result<()> {
        serialport::SerialPort::clear_break(self.inner.as_ref())
            .map_err(|e| serial_error("clear break", e))
    }

    /// Read back the port's current baud rate.
    pub fn baud_rate(&self) -> Result<u32> {
        self.inner
            .baud_rate()
            .map_err(|e| serial_error("query baud rate", e))
    }

    /// Change the port's baud rate at runtime.
    pub fn set_baud_rate(&mut self, baud: u32) -> Result<()> {
        validate_baud_rate(baud)?;
        self.inner
            .set_baud_rate(baud)
            .map_err(|e| serial_error(&format!("set baud rate {baud}"), e))
    }

    /// Current I/O timeout.
    pub fn timeout(&self) -> Duration {
        self.inner.timeout()
    }

    /// Update the I/O timeout for future reads/writes.
    pub fn set_timeout(&mut self, timeout: Duration) -> Result<()> {
        self.inner
            .set_timeout(timeout)
            .map_err(|e| serial_error("set timeout", e))
    }

    /// Port name as reported by `serialport`.
    pub fn name(&self) -> Option<String> {
        self.inner.name()
    }
}

impl Read for SerialPort {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Write for SerialPort {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Transport type of an enumerated serial port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortType {
    Usb,
    Pci,
    Bluetooth,
    Unknown,
}

impl PortType {
    pub fn as_str(self) -> &'static str {
        match self {
            PortType::Usb => "usb",
            PortType::Pci => "pci",
            PortType::Bluetooth => "bluetooth",
            PortType::Unknown => "unknown",
        }
    }
}

/// Classification of a serial port for diagnostic-cable discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticAdapterClass {
    /// FTDI USB-UART bridge (`0403`), used by VAG KKL 409.1 and many OBD cables.
    Ftdi,
    /// WCH CH340/CH341/CH343 (`1a86`).
    Ch34x,
    /// Silicon Labs CP210x (`10c4`).
    Cp210x,
    /// Prolific PL2303 (`067b`).
    Prolific,
    /// Bluetooth serial port (e.g. an ELM327 SPP adapter).
    Bluetooth,
    /// Native/PCI UART.
    NativeUart,
    /// USB serial device with an unrecognized vendor ID.
    UnknownUsb,
    /// Transport/VID unknown.
    Unknown,
}

impl DiagnosticAdapterClass {
    /// Human-readable chipset/transport label.
    pub fn label(self) -> &'static str {
        match self {
            DiagnosticAdapterClass::Ftdi => "FTDI USB-UART (0403)",
            DiagnosticAdapterClass::Ch34x => "WCH CH340/CH341 (1a86)",
            DiagnosticAdapterClass::Cp210x => "Silicon Labs CP210x (10c4)",
            DiagnosticAdapterClass::Prolific => "Prolific PL2303 (067b)",
            DiagnosticAdapterClass::Bluetooth => "Bluetooth serial",
            DiagnosticAdapterClass::NativeUart => "Native/PCI UART",
            DiagnosticAdapterClass::UnknownUsb => "Unrecognized USB serial",
            DiagnosticAdapterClass::Unknown => "Unknown serial port",
        }
    }

    /// Whether this is one of the known USB-UART bridge families commonly
    /// found on diagnostic cables.
    pub fn is_known_bridge(self) -> bool {
        matches!(
            self,
            DiagnosticAdapterClass::Ftdi
                | DiagnosticAdapterClass::Ch34x
                | DiagnosticAdapterClass::Cp210x
                | DiagnosticAdapterClass::Prolific
        )
    }

    /// Whether the port is a plausible vehicle diagnostic interface.
    pub fn is_likely_diagnostic(self) -> bool {
        self.is_known_bridge() || self == DiagnosticAdapterClass::Bluetooth
    }
}

/// Classify a USB vendor ID into a known diagnostic-cable bridge family.
pub fn classify_usb_bridge(vid: u16) -> DiagnosticAdapterClass {
    match vid {
        FTDI_VID => DiagnosticAdapterClass::Ftdi,
        WCH_CH34X_VID => DiagnosticAdapterClass::Ch34x,
        SILABS_CP210X_VID => DiagnosticAdapterClass::Cp210x,
        PROLIFIC_VID => DiagnosticAdapterClass::Prolific,
        _ => DiagnosticAdapterClass::UnknownUsb,
    }
}

/// Classify a port from its optional USB vendor ID and transport type.
pub fn classify_diagnostic_adapter(
    vid: Option<u16>,
    port_type: PortType,
) -> DiagnosticAdapterClass {
    if port_type == PortType::Bluetooth {
        return DiagnosticAdapterClass::Bluetooth;
    }
    if let Some(vid) = vid {
        return classify_usb_bridge(vid);
    }
    match port_type {
        PortType::Usb => DiagnosticAdapterClass::UnknownUsb,
        PortType::Pci => DiagnosticAdapterClass::NativeUart,
        PortType::Bluetooth => DiagnosticAdapterClass::Bluetooth,
        PortType::Unknown => DiagnosticAdapterClass::Unknown,
    }
}

/// One enumerated serial port with optional USB metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerialPortInfo {
    pub port_name: String,
    pub port_type: PortType,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

impl SerialPortInfo {
    /// Classify this port's adapter chipset/transport.
    pub fn classify(&self) -> DiagnosticAdapterClass {
        classify_diagnostic_adapter(self.vid, self.port_type)
    }

    /// Whether this port looks like a diagnostic cable/interface.
    pub fn is_likely_diagnostic(&self) -> bool {
        self.classify().is_likely_diagnostic()
    }

    /// Format `vid:pid` as lowercase hex (`0403:6001`).
    pub fn vid_pid_string(&self) -> Option<String> {
        match (self.vid, self.pid) {
            (Some(vid), Some(pid)) => Some(format!("{vid:04x}:{pid:04x}")),
            _ => None,
        }
    }
}

fn map_serialport_info(info: &serialport::SerialPortInfo) -> SerialPortInfo {
    match &info.port_type {
        serialport::SerialPortType::UsbPort(usb) => SerialPortInfo {
            port_name: info.port_name.clone(),
            port_type: PortType::Usb,
            vid: Some(usb.vid),
            pid: Some(usb.pid),
            serial_number: usb.serial_number.clone(),
            manufacturer: usb.manufacturer.clone(),
            product: usb.product.clone(),
        },
        serialport::SerialPortType::PciPort => SerialPortInfo {
            port_name: info.port_name.clone(),
            port_type: PortType::Pci,
            vid: None,
            pid: None,
            serial_number: None,
            manufacturer: None,
            product: None,
        },
        serialport::SerialPortType::BluetoothPort => SerialPortInfo {
            port_name: info.port_name.clone(),
            port_type: PortType::Bluetooth,
            vid: None,
            pid: None,
            serial_number: None,
            manufacturer: None,
            product: None,
        },
        serialport::SerialPortType::Unknown => SerialPortInfo {
            port_name: info.port_name.clone(),
            port_type: PortType::Unknown,
            vid: None,
            pid: None,
            serial_number: None,
            manufacturer: None,
            product: None,
        },
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone, Debug, PartialEq, Eq)]
struct SysfsUsbInfo {
    vid: u16,
    pid: u16,
    serial_number: Option<String>,
    manufacturer: Option<String>,
    product: Option<String>,
}

#[cfg(target_os = "linux")]
fn read_trimmed_file(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(target_os = "linux")]
fn parse_hex_u16(text: &str) -> Option<u16> {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if digits.is_empty() {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

#[cfg(target_os = "linux")]
fn read_sysfs_hex_u16(dir: &std::path::Path, file: &str) -> Option<u16> {
    parse_hex_u16(&std::fs::read_to_string(dir.join(file)).ok()?)
}

/// Walk from `/sys/class/tty/<tty>/device` up to the USB device directory and
/// read `idVendor`/`idProduct` plus optional strings. Used when `serialport`
/// (built without libudev) reports a port without USB metadata.
#[cfg(target_os = "linux")]
fn read_sysfs_usb_info(
    sys_tty_root: &std::path::Path,
    port_name: &str,
) -> Option<SysfsUsbInfo> {
    let tty_name = std::path::Path::new(port_name).file_name()?.to_str()?;
    let mut dir =
        std::fs::canonicalize(sys_tty_root.join(tty_name).join("device")).ok()?;
    for _ in 0..8 {
        if let (Some(vid), Some(pid)) = (
            read_sysfs_hex_u16(&dir, "idVendor"),
            read_sysfs_hex_u16(&dir, "idProduct"),
        ) {
            return Some(SysfsUsbInfo {
                vid,
                pid,
                serial_number: read_trimmed_file(&dir.join("serial")),
                manufacturer: read_trimmed_file(&dir.join("manufacturer")),
                product: read_trimmed_file(&dir.join("product")),
            });
        }
        dir = dir.parent()?.to_path_buf();
    }
    None
}

/// Enumerate serial ports present on the host, enriched with USB VID/PID and
/// diagnostic-cable classification.
///
/// Returns only real ports reported by `serialport::available_ports()` (plus
/// Linux sysfs enrichment for missing USB metadata); never invents entries.
pub fn list_diagnostic_ports() -> Result<Vec<SerialPortInfo>> {
    #[cfg(target_os = "linux")]
    if !std::path::Path::new("/sys/class/tty").is_dir() {
        return Ok(Vec::new());
    }
    // serialport's Linux fallback enumerator calls `expect()` on
    // `/sys/class/tty`; convert any unexpected panic into an empty list.
    let raw = match std::panic::catch_unwind(serialport::available_ports) {
        Ok(Ok(ports)) => ports,
        Ok(Err(e)) => return Err(Error::Io(format!("enumerate serial ports: {e}"))),
        Err(_) => return Ok(Vec::new()),
    };
    let mut ports: Vec<SerialPortInfo> = raw.iter().map(map_serialport_info).collect();
    #[cfg(target_os = "linux")]
    for port in &mut ports {
        let missing = port.vid.is_none()
            || port.pid.is_none()
            || port.serial_number.is_none()
            || port.manufacturer.is_none()
            || port.product.is_none();
        if missing {
            if let Some(usb) =
                read_sysfs_usb_info(std::path::Path::new("/sys/class/tty"), &port.port_name)
            {
                if port.vid.is_none() {
                    port.vid = Some(usb.vid);
                }
                if port.pid.is_none() {
                    port.pid = Some(usb.pid);
                }
                if port.serial_number.is_none() {
                    port.serial_number = usb.serial_number;
                }
                if port.manufacturer.is_none() {
                    port.manufacturer = usb.manufacturer;
                }
                if port.product.is_none() {
                    port.product = usb.product;
                }
                if port.port_type == PortType::Unknown {
                    port.port_type = PortType::Usb;
                }
            }
        }
    }
    ports.sort_by(|a, b| a.port_name.cmp(&b.port_name));
    ports.dedup_by(|a, b| a.port_name == b.port_name);
    Ok(ports)
}

/// Filter [`list_diagnostic_ports`] to ports classified as likely diagnostic
/// adapters (known USB-UART bridges or Bluetooth SPP).
pub fn list_likely_diagnostic_ports() -> Result<Vec<SerialPortInfo>> {
    Ok(list_diagnostic_ports()?
        .into_iter()
        .filter(SerialPortInfo::is_likely_diagnostic)
        .collect())
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;
    use serialport::SerialPort as _;
    use std::time::Instant;

    struct PtyPair {
        master: serialport::TTYPort,
        #[allow(dead_code)]
        slave: serialport::TTYPort,
        path: String,
    }

    fn pty_pair() -> Option<PtyPair> {
        let (master, slave) = serialport::TTYPort::pair().ok()?;
        let path = slave.name()?;
        Some(PtyPair {
            master,
            slave,
            path,
        })
    }

    #[test]
    fn baud_validation_accepts_kline_10400() {
        assert_eq!(KLINE_BAUD_RATE, 10_400);
        assert!(validate_baud_rate(KLINE_BAUD_RATE).is_ok());
        assert!(is_common_baud_rate(KLINE_BAUD_RATE));
        assert!(is_common_baud_rate(115_200));
        assert!(!is_common_baud_rate(12_345));
        assert!(validate_baud_rate(0).is_err());
        assert!(validate_baud_rate(MAX_BAUD_RATE + 1).is_err());
        assert!(validate_baud_rate(MAX_BAUD_RATE).is_ok());
        // Invalid baud is rejected before touching the device path.
        match SerialPort::open_with_timeout("/dev/null", 0, Duration::from_millis(10)) {
            Err(Error::Io(msg)) => assert!(msg.contains("baud rate 0"), "{msg}"),
            Err(other) => panic!("expected clean baud error, got {other:?}"),
            Ok(_) => panic!("expected clean baud error, got Ok(port)"),
        }
    }

    #[test]
    fn open_missing_port_is_io_error() {
        let path = format!("/dev/openlaunch-missing-{}", std::process::id());
        match SerialPort::open_with_timeout(&path, 115_200, Duration::from_millis(50)) {
            Err(Error::Io(msg)) => assert!(msg.contains("open serial"), "{msg}"),
            Err(other) => panic!("expected Io error, got {other:?}"),
            Ok(_) => panic!("expected Io error for missing path"),
        }
    }

    #[test]
    fn pty_timeout_and_loopback_roundtrip() {
        let Some(pty) = pty_pair() else {
            eprintln!("skipping PTY test: no pseudo-terminal available");
            return;
        };
        let mut pty = pty;
        let mut port = SerialPort::open_with_timeout(
            &pty.path,
            115_200,
            Duration::from_millis(80),
        )
        .expect("open pty via serialport");
        assert_eq!(port.timeout(), Duration::from_millis(80));

        // No data available: read must time out promptly, not block forever.
        let mut buf = [0u8; 32];
        let start = Instant::now();
        let first = port.read(&mut buf);
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "read blocked too long: {elapsed:?}"
        );
        match first {
            Err(e) => assert!(
                matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ),
                "unexpected read error kind: {:?}",
                e.kind()
            ),
            Ok(0) => {}
            Ok(n) => panic!("unexpected {n} bytes on idle pty"),
        }

        // master -> slave (SerialPort read)
        pty.master.write_all(b"ATZ\r").unwrap();
        let mut got = Vec::new();
        while got.len() < 4 {
            let n = port.read(&mut buf).expect("read from pty");
            assert!(n > 0, "unexpected EOF");
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, b"ATZ\r");

        // slave (SerialPort write) -> master
        port.write_all(b"OK\r").unwrap();
        port.flush().unwrap();
        let mut reply = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while reply.len() < 3 && Instant::now() < deadline {
            match pty.master.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => reply.extend_from_slice(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) => {}
                Err(e) => panic!("master read failed: {e}"),
            }
        }
        assert_eq!(reply, b"OK\r");
    }

    #[test]
    fn pty_10400_baud_opens_and_reports_rate() {
        let Some(pty) = pty_pair() else {
            eprintln!("skipping PTY 10400 test: no pseudo-terminal available");
            return;
        };
        match SerialPort::open_with_timeout(
            &pty.path,
            KLINE_BAUD_RATE,
            Duration::from_millis(80),
        ) {
            Ok(port) => {
                // Linux PTYs accept custom baud rates through termios2/BOTHER
                // and report the configured rate back.
                match port.baud_rate() {
                    Ok(rate) => assert_eq!(rate, KLINE_BAUD_RATE),
                    Err(e) => panic!("opened at 10400 but baud_rate() failed: {e}"),
                }
            }
            Err(Error::Io(msg)) => {
                // If a kernel/PTY rejects the custom rate, the error must be
                // clean and mention the requested rate.
                assert!(msg.contains("10400"), "clean error expected, got: {msg}");
            }
            Err(other) => panic!("unexpected error opening 10400 baud: {other:?}"),
        }
    }

    #[test]
    fn pty_control_lines_and_break_are_clean() {
        let Some(pty) = pty_pair() else {
            eprintln!("skipping PTY control-line test: no pseudo-terminal available");
            return;
        };
        let mut port = SerialPort::open_with_timeout(
            &pty.path,
            115_200,
            Duration::from_millis(80),
        )
        .expect("open pty");
        let results = [
            port.set_dtr(true),
            port.set_dtr(false),
            port.set_rts(true),
            port.set_rts(false),
            port.set_break(),
            port.clear_break(),
            port.set_baud_rate(9_600),
            port.set_baud_rate(115_200),
            port.set_timeout(Duration::from_millis(40)),
        ];
        for res in results {
            match res {
                Ok(()) => {}
                Err(Error::Io(msg)) => assert!(!msg.is_empty()),
                Err(other) => panic!("control operation returned unexpected error: {other:?}"),
            }
        }
        assert_eq!(port.timeout(), Duration::from_millis(40));
        assert!(port.name().is_some());
    }

    #[test]
    fn pty_serial_port_drives_elm327_server() {
        use crate::brands::by_id;
        use crate::elm327::{handle_elm327_connection, Elm327Stream, Elm327Transport};
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;

        let Some(pty) = pty_pair() else {
            eprintln!("skipping ELM327 PTY test: no pseudo-terminal available");
            return;
        };
        let PtyPair {
            master,
            slave: _slave,
            path,
        } = pty;
        let brand = by_id("renault").unwrap();
        let server = std::thread::spawn(move || {
            handle_elm327_connection(master, MockTransport::new(brand))
        });
        let port = SerialPort::open_with_timeout(
            &path,
            115_200,
            Duration::from_millis(500),
        )
        .expect("open pty for ELM327");
        let mut elm = Elm327Transport::new(Elm327Stream::Serial(port))
            .expect("ELM327 handshake over PTY");
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::Simulation);
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
        }
        drop(elm);
        // Closing the slave side makes the PTY master read end; the server
        // may report EIO instead of clean EOF on Linux PTYs.
        let _ = server.join().expect("ELM327 server thread panicked");
    }

    #[test]
    fn list_diagnostic_ports_smoke() {
        let ports = list_diagnostic_ports().expect("enumerate serial ports");
        let mut names = std::collections::HashSet::new();
        for port in &ports {
            assert!(!port.port_name.is_empty());
            assert!(names.insert(port.port_name.clone()), "duplicate port entry");
            let class = port.classify();
            assert_eq!(class.is_likely_diagnostic(), port.is_likely_diagnostic());
        }
        let likely = list_likely_diagnostic_ports().expect("enumerate diagnostic ports");
        assert!(likely.iter().all(SerialPortInfo::is_likely_diagnostic));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_info(
        port_type: PortType,
        vid: Option<u16>,
        pid: Option<u16>,
    ) -> SerialPortInfo {
        SerialPortInfo {
            port_name: "/dev/ttyUSB0".into(),
            port_type,
            vid,
            pid,
            serial_number: Some("A1B2".into()),
            manufacturer: Some("FTDI".into()),
            product: Some("FT232R USB UART".into()),
        }
    }

    #[test]
    fn classifies_known_diagnostic_bridge_vids() {
        let ftdi = sample_info(PortType::Usb, Some(0x0403), Some(0x6001));
        assert_eq!(ftdi.classify(), DiagnosticAdapterClass::Ftdi);
        assert!(ftdi.classify().is_known_bridge());
        assert!(ftdi.is_likely_diagnostic());
        assert_eq!(ftdi.vid_pid_string().as_deref(), Some("0403:6001"));

        let ch340 = sample_info(PortType::Usb, Some(0x1A86), Some(0x7523));
        assert_eq!(ch340.classify(), DiagnosticAdapterClass::Ch34x);
        assert_eq!(ch340.classify().label(), "WCH CH340/CH341 (1a86)");

        let cp2102 = sample_info(PortType::Usb, Some(0x10C4), Some(0xEA60));
        assert_eq!(cp2102.classify(), DiagnosticAdapterClass::Cp210x);

        let pl2303 = sample_info(PortType::Usb, Some(0x067B), Some(0x2303));
        assert_eq!(pl2303.classify(), DiagnosticAdapterClass::Prolific);

        let unknown_usb = sample_info(PortType::Usb, Some(0x1234), Some(0x5678));
        assert_eq!(
            unknown_usb.classify(),
            DiagnosticAdapterClass::UnknownUsb
        );
        assert!(!unknown_usb.is_likely_diagnostic());

        let bt = sample_info(PortType::Bluetooth, None, None);
        assert_eq!(bt.classify(), DiagnosticAdapterClass::Bluetooth);
        assert!(bt.is_likely_diagnostic());

        let native = sample_info(PortType::Pci, None, None);
        assert_eq!(native.classify(), DiagnosticAdapterClass::NativeUart);
        assert!(!native.is_likely_diagnostic());
        assert_eq!(native.vid_pid_string(), None);

        let unknown = sample_info(PortType::Unknown, None, None);
        assert_eq!(unknown.classify(), DiagnosticAdapterClass::Unknown);
        assert_eq!(classify_diagnostic_adapter(Some(0x0403), PortType::Usb), DiagnosticAdapterClass::Ftdi);
        assert_eq!(classify_usb_bridge(0x1A86), DiagnosticAdapterClass::Ch34x);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sysfs_hex_and_usb_info_fallback() {
        assert_eq!(parse_hex_u16("0403\n"), Some(0x0403));
        assert_eq!(parse_hex_u16("1a86"), Some(0x1A86));
        assert_eq!(parse_hex_u16("0xEA60"), Some(0xEA60));
        assert_eq!(parse_hex_u16(""), None);
        assert_eq!(parse_hex_u16("zzzz"), None);

        let root = std::env::temp_dir().join(format!(
            "openlaunch-sysfs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let device = root.join("ttyUSB7").join("device");
        std::fs::create_dir_all(&device).unwrap();
        let usb_dev = root.join("ttyUSB7");
        std::fs::write(usb_dev.join("idVendor"), "0403\n").unwrap();
        std::fs::write(usb_dev.join("idProduct"), "6001\n").unwrap();
        std::fs::write(usb_dev.join("serial"), "OL123\n").unwrap();
        std::fs::write(usb_dev.join("manufacturer"), "FTDI\n").unwrap();
        std::fs::write(usb_dev.join("product"), "FT232R USB UART\n").unwrap();

        let info = read_sysfs_usb_info(&root, "/dev/ttyUSB7").expect("sysfs fallback");
        assert_eq!(info.vid, 0x0403);
        assert_eq!(info.pid, 0x6001);
        assert_eq!(info.serial_number.as_deref(), Some("OL123"));
        assert_eq!(info.manufacturer.as_deref(), Some("FTDI"));
        assert_eq!(info.product.as_deref(), Some("FT232R USB UART"));

        assert!(read_sysfs_usb_info(&root, "/dev/ttyUSB9").is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(all(windows, test))]
mod windows_tests {
    use super::*;

    #[test]
    fn windows_open_bogus_path_is_io_error_not_stub() {
        // The serialport HAL reports a real OS error (Io); the old stub
        // returned a Protocol "not supported" error.
        match SerialPort::open("COM999", 115_200) {
            Err(Error::Io(_)) => {}
            Err(other) => panic!("expected Io error from serialport, got {other:?}"),
            Ok(_) => panic!("expected Io error from serialport, got Ok(port)"),
        }
    }
}
