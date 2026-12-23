//! Minimal dependency-free serial port stream (Unix only for now).
//!
//! On Unix the port is configured in raw 8N1 mode at the requested baud rate
//! by invoking the system `stty` utility (no external Rust crates). On
//! Windows, serial COM ports need the Win32 API; use a TCP/serial bridge or
//! the in-process simulator until the native Windows HAL lands.

use crate::transport::{Error, Result};
use std::fs::File;
#[cfg(unix)]
use std::fs::OpenOptions;
use std::io::{Read, Write};

/// Owned serial port file handle configured for raw binary I/O.
pub struct SerialPort {
    file: File,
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

    /// Serial ports are not implemented natively on Windows yet.
    #[cfg(not(unix))]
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

impl Read for SerialPort {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Write for SerialPort {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
