use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Io(String),
    Timeout,
    /// A write service was attempted in real-vehicle read-only mode.
    Blocked(String),
    Protocol(String),
    /// Negative response from an ECU: UDS NRC for a given service id.
    Nrc { service: u8, code: u8 },
    /// Pre-formatted output to print verbatim (macro failure trace);
    /// callers must not wrap it in an error envelope.
    Raw(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(m) => write!(f, "io error: {m}"),
            Error::Timeout => write!(f, "timeout: no response from ECU"),
            Error::Blocked(m) => write!(f, "blocked: {m}"),
            Error::Protocol(m) => write!(f, "protocol error: {m}"),
            Error::Nrc { service, code } => {
                write!(f, "NRC 0x{code:02X} for service 0x{service:02X}")
            }
            Error::Raw(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

/// One raw CAN frame (classical CAN in the base skeleton; CAN FD later).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: u32,
    pub extended: bool,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn standard(id: u32, data: Vec<u8>) -> Self {
        Frame { id, extended: false, data }
    }

    pub fn extended(id: u32, data: Vec<u8>) -> Self {
        Frame { id, extended: true, data }
    }

    /// Build a frame from an id alone: 11-bit ids are standard CAN frames,
    /// larger ids are 29-bit extended frames.
    pub fn for_id(id: u32, data: Vec<u8>) -> Self {
        Frame { id, extended: id > 0x7FF, data }
    }
}

/// Raw-frame transport. Implementations: in-memory simulator (now),
/// SocketCAN (Linux), serial ELM/STN (Linux/Windows), DoIP/J2534 (later).
pub trait Transport {
    fn send(&mut self, frame: &Frame) -> Result<()>;
    fn recv(&mut self) -> Result<Option<Frame>>;
}

/// Safety mode. Simulation allows writes for full testing; a real vehicle
/// is read-only at the core level until an explicit future milestone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyMode {
    Simulation,
    RealReadOnly,
}

impl SafetyMode {
    /// Service-id gate applied by the clients before any frame reaches the
    /// transport. `RealReadOnly` permits read-class UDS services (0x19, 0x21,
    /// 0x22, 0x3E) and read-class SAE J1979 OBD-II modes (01, 02, 03, 06, 07,
    /// 09, 0A). `0x21` is ReadDataByLocalIdentifier, a read-only service used
    /// by older KWP/K-line ECUs (and Nissan Leaf battery records); it has no
    /// write form. OBD clear (04) and all UDS write/control services stay
    /// blocked.
    pub fn allows(self, service_id: u8) -> bool {
        match self {
            SafetyMode::Simulation => true,
            SafetyMode::RealReadOnly => matches!(
                service_id,
                0x01 | 0x02 | 0x03 | 0x06 | 0x07 | 0x09 | 0x0A | 0x19 | 0x21 | 0x22 | 0x3E
            ),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SafetyMode::Simulation => "sim",
            SafetyMode::RealReadOnly => "real",
        }
    }
}
