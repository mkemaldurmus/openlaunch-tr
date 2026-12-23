//! Minimal dependency-free serial port stream.
//!
//! Unix: the port is configured in raw 8N1 mode at the requested baud
//! rate by invoking the system `stty` utility (no external crates).
//! Windows: native Win32 FFI against `kernel32`
//! (`CreateFileA`/`GetCommState`/`SetCommState`/`SetCommTimeouts`),
//! likewise with no external crates.

use crate::transport::Result;
#[cfg(unix)]
use crate::transport::Error;
#[cfg(unix)]
use std::fs::File;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::io::{Read, Write};

/// Owned serial port handle configured for raw binary I/O (8N1).
pub struct SerialPort {
    #[cfg(unix)]
    file: File,
    #[cfg(windows)]
    handle: win32::HANDLE,
    #[cfg(not(any(unix, windows)))]
    _unsupported: (),
}

impl SerialPort {
    /// Open and configure `path` at `baud` (raw 8N1, no echo / flow control).
    #[cfg(unix)]
    pub fn open(path: &str, baud: u32) -> Result<Self> {
        configure_tty(path, baud)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::Io(format!("open serial {path}: {e}")))?;
        Ok(SerialPort { file })
    }

    /// Open `COMx` at `baud` (raw 8N1) via Win32 (`CreateFileA` +
    /// `SetCommState` + `SetCommTimeouts`).
    #[cfg(windows)]
    pub fn open(path: &str, baud: u32) -> Result<Self> {
        Ok(SerialPort {
            handle: win32::open_serial(path, baud)?,
        })
    }

    /// Serial ports are not implemented on this platform yet.
    #[cfg(not(any(unix, windows)))]
    pub fn open(path: &str, _baud: u32) -> Result<Self> {
        Err(Error::Protocol(format!(
            "serial port {path} is not supported on this platform yet; use --elm host:port with a serial-to-TCP bridge"
        )))
    }
}

#[cfg(unix)]
fn configure_tty(path: &str, baud: u32) -> Result<()> {
    use std::process::Command;

    let speed = baud.to_string();
    let args = [
        speed.as_str(),
        "raw",
        "-echo",
        "-echoe",
        "-echok",
        "-echoctl",
        "-echoke",
        "clocal",
        "-crtscts",
    ];
    // GNU/Linux uses -F, BSD/macOS uses -f; try one then the other.
    let mut last_err = String::new();
    for flag in ["-F", "-f"] {
        match Command::new("stty").arg(flag).arg(path).args(args).output() {
            Ok(out) if out.status.success() => return Ok(()),
            Ok(out) => {
                last_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            }
            Err(e) => {
                return Err(Error::Io(format!(
                    "failed to run stty to configure {path}: {e}"
                )))
            }
        }
    }
    Err(Error::Io(format!(
        "configure serial {path} at {baud} baud: {last_err}"
    )))
}

#[cfg(unix)]
impl Read for SerialPort {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

#[cfg(windows)]
impl Read for SerialPort {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        win32::read(self.handle, buf)
    }
}

#[cfg(not(any(unix, windows)))]
impl Read for SerialPort {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "serial port not supported on this platform",
        ))
    }
}

#[cfg(unix)]
impl Write for SerialPort {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

#[cfg(windows)]
impl Write for SerialPort {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        win32::write(self.handle, buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(not(any(unix, windows)))]
impl Write for SerialPort {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "serial port not supported on this platform",
        ))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for SerialPort {
    fn drop(&mut self) {
        win32::close(self.handle);
    }
}

/// Win32 (`kernel32`) serial FFI: `CreateFileA` + `GetCommState`/
/// `SetCommState` (8N1 at `baud`) + `SetCommTimeouts`, `ReadFile`/
/// `WriteFile` byte I/O. No external crates.
#[cfg(windows)]
mod win32 {
    use crate::transport::{Error, Result};

    pub type HANDLE = *mut core::ffi::c_void;

    const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    #[repr(C)]
    struct DCB {
        dcblength: u32,
        baud_rate: u32,
        flags: u32,
        reserved: u16,
        xon_lim: u16,
        xoff_lim: u16,
        byte_size: u8,
        parity: u8,
        stop_bits: u8,
        xon_char: u8,
        xoff_char: u8,
        error_char: u8,
        eof_char: u8,
        evt_char: u8,
        reserved1: u16,
    }

    #[repr(C)]
    struct CommTimeouts {
        read_interval_timeout: u32,
        read_total_timeout_multiplier: u32,
        read_total_timeout_constant: u32,
        write_total_timeout_multiplier: u32,
        write_total_timeout_constant: u32,
    }

    extern "system" {
        fn CreateFileA(
            file_name: *const u8,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *const core::ffi::c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: HANDLE,
        ) -> HANDLE;
        fn GetCommState(file: HANDLE, dcb: *mut DCB) -> i32;
        fn SetCommState(file: HANDLE, dcb: *const DCB) -> i32;
        fn SetCommTimeouts(file: HANDLE, timeouts: *const CommTimeouts) -> i32;
        fn ReadFile(
            file: HANDLE,
            buffer: *mut u8,
            to_read: u32,
            read: *mut u32,
            overlapped: *const core::ffi::c_void,
        ) -> i32;
        fn WriteFile(
            file: HANDLE,
            buffer: *const u8,
            to_write: u32,
            written: *mut u32,
            overlapped: *const core::ffi::c_void,
        ) -> i32;
        fn CloseHandle(file: HANDLE) -> i32;
        fn GetLastError() -> u32;
    }

    fn last_error(context: &str) -> Error {
        Error::Io(format!("{context}: GetLastError={}", unsafe {
            GetLastError()
        }))
    }

    pub fn open_serial(path: &str, baud: u32) -> Result<HANDLE> {
        let mut name = path.as_bytes().to_vec();
        name.push(0);
        let handle = unsafe {
            CreateFileA(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                core::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(last_error(&format!("open serial {path}")));
        }
        let mut dcb = DCB {
            dcblength: std::mem::size_of::<DCB>() as u32,
            baud_rate: baud,
            // fBinary | fDtrControl=enable | fRtsControl=enable; all flow
            // control bits clear (raw), matching the Unix stty setup.
            flags: 0x0001 | 0x0010 | 0x1000,
            reserved: 0,
            xon_lim: 0,
            xoff_lim: 0,
            byte_size: 8,
            parity: 0,    // NOPARITY
            stop_bits: 0, // ONESTOPBIT
            xon_char: 0x11,
            xoff_char: 0x13,
            error_char: 0,
            eof_char: 0,
            evt_char: 0,
            reserved1: 0,
        };
        unsafe {
            if GetCommState(handle, &mut dcb) == 0 {
                CloseHandle(handle);
                return Err(last_error("GetCommState"));
            }
            dcb.baud_rate = baud;
            dcb.byte_size = 8;
            dcb.parity = 0;
            dcb.stop_bits = 0;
            if SetCommState(handle, &dcb) == 0 {
                CloseHandle(handle);
                return Err(last_error("SetCommState"));
            }
            let timeouts = CommTimeouts {
                read_interval_timeout: 0,
                read_total_timeout_multiplier: 0,
                read_total_timeout_constant: 2000,
                write_total_timeout_multiplier: 0,
                write_total_timeout_constant: 2000,
            };
            if SetCommTimeouts(handle, &timeouts) == 0 {
                CloseHandle(handle);
                return Err(last_error("SetCommTimeouts"));
            }
        }
        Ok(handle)
    }

    pub fn read(handle: HANDLE, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut read: u32 = 0;
        let ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
                core::ptr::null(),
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(read as usize)
        }
    }

    pub fn write(handle: HANDLE, buf: &[u8]) -> std::io::Result<usize> {
        let mut written: u32 = 0;
        let ok = unsafe {
            WriteFile(
                handle,
                buf.as_ptr(),
                buf.len() as u32,
                &mut written,
                core::ptr::null(),
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(written as usize)
        }
    }

    pub fn close(handle: HANDLE) {
        unsafe {
            CloseHandle(handle);
        }
    }
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use crate::transport::Error;

    #[test]
    fn windows_open_bogus_path_is_io_error_not_stub() {
        // The native HAL reports a real OS error (Io); the old stub
        // returned a Protocol "not supported" error.
        match SerialPort::open("COM999", 115_200) {
            Err(Error::Io(_)) => {}
            Err(other) => panic!("expected Io error from CreateFileA, got {other:?}"),
            Ok(_) => panic!("expected Io error from CreateFileA, got Ok(port)"),
        }
    }
}
