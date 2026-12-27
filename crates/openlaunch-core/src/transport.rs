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

    /// Best-effort non-blocking drain of stale queued RX frames.
    ///
    /// [`crate::uds::UdsClient`] calls this once before putting a new request
    /// on the bus so a late reply to an earlier request cannot be mistaken for
    /// the new response. Transports that cannot drain non-blockingly keep the
    /// default no-op implementation.
    fn drain_rx(&mut self) -> Vec<Frame> {
        Vec::new()
    }
}

/// Safety mode. `Simulation` allows everything for tests and demos;
/// real-vehicle operation is tiered so the default real mode has zero write
/// risk while explicit flags unlock narrowly scoped operations.
///
/// * [`SafetyMode::RealReadOnly`] (default for `--mode real`): read-class
///   services only, plus harmless UDS DiagnosticSessionControl `0x10 0x01`
///   (default) and `0x10 0x03` (extended) reading sessions, and the
///   ISO 14229-1:2020 AuthenticationConfiguration capability probe
///   `0x29 0x08` (no mutation). Other `0x29` subfunctions stay blocked. The
///   dangerous `0x10 0x02` programming/bootloader session stays blocked in
///   every real tier.
/// * [`SafetyMode::RealClearDtc`] (`--allow-clear-dtc`): read + DTC clearing
///   only (UDS/KWP `0x14`, OBD Mode `04`, KWP1281 delete block `0x05`). Write
///   services remain blocked; the CLI saves current DTCs to a JSON backup
///   before clearing.
/// * [`SafetyMode::RealWrite`] (`--allow-write`): read-class/DTC-clear
///   services plus SecurityAccess `0x27`, backup-guarded WriteDataByIdentifier
///   `0x2E`, and guarded RoutineControl `0x31` / InputOutputControl `0x2F`
///   (callers must enforce `PreflightProfile` and `IoControlGuard`); the
///   client also enforces the battery voltage / engine-off (KOEO) preflight.
///   Remaining unbacked mutating/control services (`0x11`, `0x28`, `0x85`)
///   stay blocked in RealWrite, and programming session `0x10 0x02` stays
///   blocked in every real tier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyMode {
    Simulation,
    RealReadOnly,
    RealClearDtc,
    RealWrite,
}

impl SafetyMode {
    /// Service-id gate applied by the clients before any frame reaches the
    /// transport. The UDS client additionally applies
    /// [`allows_request`](Self::allows_request) so `0x10` subfunctions are
    /// checked per request.
    pub fn allows(self, service_id: u8) -> bool {
        match self {
            SafetyMode::Simulation => true,
            SafetyMode::RealReadOnly => matches!(
                service_id,
                0x01 | 0x02
                    | 0x03
                    | 0x06
                    | 0x07
                    | 0x09
                    | 0x0A
                    | 0x10
                    | 0x19
                    | 0x21
                    | 0x22
                    | 0x29
                    | 0x3E
            ),
            SafetyMode::RealClearDtc => {
                Self::RealReadOnly.allows(service_id) || matches!(service_id, 0x04 | 0x14)
            }
            SafetyMode::RealWrite => {
                Self::RealClearDtc.allows(service_id)
                    || matches!(service_id, 0x27 | 0x2E | 0x2F | 0x31)
            }
        }
    }

    /// UDS DiagnosticSessionControl (`0x10`) subfunction gate for real
    /// vehicles: only default `0x01` and extended `0x03` reading sessions are
    /// allowed. Programming session `0x02` (bootloader) and every other
    /// subfunction are always blocked in real modes.
    pub fn allows_session(self, subfunction: u8) -> bool {
        match self {
            SafetyMode::Simulation => true,
            _ => matches!(subfunction, 0x01 | 0x03),
        }
    }

    /// ISO 14229-1:2020 Authentication (`0x29`) subfunction gate for real
    /// vehicles: only `0x08` (`authenticationConfiguration`, a read-only
    /// capability/configuration probe) is allowed. Every other `0x29`
    /// subfunction remains blocked in all real tiers until an ODX-resolved
    /// user-supplied token binding is explicitly implemented (fail-closed).
    pub fn allows_authentication(self, subfunction: u8) -> bool {
        match self {
            SafetyMode::Simulation => true,
            _ => subfunction == 0x08,
        }
    }

    /// Full UDS request gate including `0x10` and `0x29` subfunction checks.
    /// Empty payloads are rejected. In real tiers `0x29` must be exactly the
    /// two-byte `29 08` AuthenticationConfiguration probe.
    pub fn allows_request(self, payload: &[u8]) -> bool {
        let Some(&sid) = payload.first() else {
            return false;
        };
        if !self.allows(sid) {
            return false;
        }
        if sid == 0x10 {
            return payload
                .get(1)
                .is_some_and(|sub| self.allows_session(*sub));
        }
        if sid == 0x29 {
            return match self {
                SafetyMode::Simulation => true,
                _ => {
                    payload.len() == 2
                        && payload
                            .get(1)
                            .is_some_and(|sub| self.allows_authentication(*sub))
                }
            };
        }
        true
    }

    /// Whether this is any real-vehicle tier (not the simulator).
    pub fn is_real(self) -> bool {
        !matches!(self, SafetyMode::Simulation)
    }

    pub fn is_read_only(self) -> bool {
        matches!(self, SafetyMode::RealReadOnly)
    }

    /// Whether this tier permits explicit vehicle writes (used by helpers to
    /// decide whether to enter extended session / SecurityAccess).
    pub fn allows_real_write(self) -> bool {
        matches!(self, SafetyMode::RealWrite)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SafetyMode::Simulation => "sim",
            SafetyMode::RealReadOnly => "real",
            SafetyMode::RealClearDtc => "real-clear-dtc",
            SafetyMode::RealWrite => "real-write",
        }
    }

    /// Parse a CLI/web mode name. `sim` and `real` remain backwards
    /// compatible; the tiered names are accepted for explicit callers.
    pub fn parse_cli(value: &str) -> Option<Self> {
        match value {
            "sim" => Some(SafetyMode::Simulation),
            "real" => Some(SafetyMode::RealReadOnly),
            "real-clear-dtc" | "real_clear_dtc" => Some(SafetyMode::RealClearDtc),
            "real-write" | "real_write" => Some(SafetyMode::RealWrite),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_readonly_allows_reading_sessions_only() {
        for mode in [
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
            SafetyMode::RealWrite,
        ] {
            assert!(mode.allows(0x10));
            assert!(mode.allows_request(&[0x10, 0x01]));
            assert!(mode.allows_request(&[0x10, 0x03]));
            assert!(!mode.allows_request(&[0x10, 0x02]));
            assert!(!mode.allows_request(&[0x10, 0x04]));
            assert!(!mode.allows_request(&[0x10]));
            assert!(!mode.allows_request(&[]));
            // Only the exact 0x29 0x08 capability probe is read-only.
            assert!(mode.allows(0x29));
            assert!(mode.allows_request(&[0x29, 0x08]));
            for blocked in [
                vec![0x29],
                vec![0x29, 0x00],
                vec![0x29, 0x01],
                vec![0x29, 0x02],
                vec![0x29, 0x03],
                vec![0x29, 0x04],
                vec![0x29, 0x08, 0x00],
            ] {
                assert!(
                    !mode.allows_request(&blocked),
                    "{mode:?} must block {blocked:02X?}"
                );
            }
            assert!(mode.allows_authentication(0x08));
            assert!(!mode.allows_authentication(0x01));
        }
        // Simulation keeps allowing every service/subfunction for tests.
        assert!(SafetyMode::Simulation.allows_request(&[0x29, 0x01]));
        assert!(SafetyMode::Simulation.allows_request(&[0x29, 0x08, 0x00]));
        assert!(!SafetyMode::RealReadOnly.allows(0x14));
        assert!(!SafetyMode::RealReadOnly.allows(0x2E));
        assert!(SafetyMode::RealClearDtc.allows(0x14));
        assert!(SafetyMode::RealClearDtc.allows(0x04));
        assert!(!SafetyMode::RealClearDtc.allows(0x2E));
        assert!(SafetyMode::RealWrite.allows(0x2E));
        assert!(SafetyMode::RealWrite.allows(0x27));
        // WP28: routines (0x31) and IO control (0x2F) are permitted in
        // RealWrite only through callers that enforce PreflightProfile and
        // IoControlGuard; the service gate itself admits them.
        assert!(SafetyMode::RealWrite.allows(0x2F));
        assert!(SafetyMode::RealWrite.allows(0x31));
        assert!(SafetyMode::RealWrite.allows_request(&[0x2F, 0x00, 0x01, 0x00]));
        assert!(SafetyMode::RealWrite.allows_request(&[0x31, 0x01, 0x00, 0x01]));
        // RealWrite fail-closed: remaining unbacked mutating/control services
        // stay blocked until snapshot/rollback exists.
        for sid in [0x11, 0x28, 0x85] {
            assert!(!SafetyMode::RealWrite.allows(sid), "sid 0x{sid:02X}");
            assert!(!SafetyMode::RealWrite.allows_request(&[sid, 0x00]));
        }
        assert!(!SafetyMode::RealWrite.allows_request(&[0x10, 0x02]));
    }
}
