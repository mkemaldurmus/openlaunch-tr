//! Adapter doctor: ELM327/STN adapter classification, SGW/SFD security-gate
//! detection and a Turkish physical-cable guide.
//!
//! Everything in this module is **software-only**. Probe responses, UDS
//! outcomes and cable recommendations are diagnostic hints, never vehicle
//! verification: every report carries `vehicle_verified: false`.
//!
//! * Adapter identity/capability probing is transport-agnostic through the
//!   [`ProbeLink`] trait (with injectable [`ProbeClock`] for latency tests
//!   and a [`StreamProbeLink`] adapter for any `Read + Write` stream such as
//!   [`crate::elm327::Elm327Stream`]).
//! * SGW/SFD classification is a pure function over [`ProbeOutcome`] values;
//!   [`probe_gate_uds`] can collect them over any `Transport` while still
//!   respecting [`SafetyMode`] (in `RealReadOnly` only the `0x22` read is
//!   sent; gated operations become [`ProbeOutcome::NotRun`]).
//! * No writes are ever sent by this module: `0x2E` is never requested. The
//!   `0x14`/`0x31` probe requests are only sent when the caller passes
//!   `SafetyMode::Simulation` (mock/bench transport), never in real mode.
//! * `cable_guide` is pure string/intent mapping and never touches hardware.

use crate::json::{self, Json};
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use std::fmt;
use std::io::{Read, Write};
use std::time::Instant;

/// Conservative payload-buffer hint for STN/OBDLink-class adapters (bytes).
pub const STN_MAX_PAYLOAD_HINT: usize = 4096;
/// Conservative payload-buffer hint for standard ELM327 adapters (bytes).
pub const ELM_MAX_PAYLOAD_HINT: usize = 512;
/// Single CAN frame payload limit for restricted clones (bytes).
pub const CLONE_MAX_PAYLOAD_HINT: usize = 7;
/// Safe starting baud rate for STN/OBDLink/vLinker adapters.
pub const RECOMMENDED_BAUD_STN: u32 = 115_200;
/// Safe starting baud rate for standard ELM327 adapters and restricted clones.
pub const RECOMMENDED_BAUD_ELM: u32 = 38_400;

const SLOW_RESPONSE_MS: u64 = 250;
const MAX_PROBE_REPLY_BYTES: usize = 64 * 1024;

// ---------------------------------------------------------------------------
// Probe link / clock
// ---------------------------------------------------------------------------

/// Error returned by a [`ProbeLink`] command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeError {
    /// No reply within the link timeout.
    Timeout,
    /// Stream/IO failure or a closed connection.
    Io(String),
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProbeError::Timeout => write!(f, "probe timeout"),
            ProbeError::Io(msg) => write!(f, "probe io error: {msg}"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// Result type used by [`ProbeLink::command`].
pub type ProbeResult<T> = std::result::Result<T, ProbeError>;

/// One command/response line link to an ELM327/STN-style adapter.
///
/// Implementations send `cmd` (without trailing CR) and return the response
/// text (prompt `>` stripped by the implementation or by the classifier).
pub trait ProbeLink {
    fn command(&mut self, cmd: &str) -> ProbeResult<String>;
}

/// Injectable monotonic millisecond clock used to measure probe latency.
pub trait ProbeClock {
    fn now_ms(&mut self) -> u64;
}

/// Real monotonic clock backed by [`Instant`].
#[derive(Clone, Debug)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        SystemClock {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        SystemClock::new()
    }
}

impl ProbeClock for SystemClock {
    fn now_ms(&mut self) -> u64 {
        let ms = self.start.elapsed().as_millis();
        if ms > u64::MAX as u128 {
            u64::MAX
        } else {
            ms as u64
        }
    }
}

/// [`ProbeLink`] over any byte stream (`Read + Write`), e.g. a serial port or
/// TCP stream wrapped in `Elm327Stream`.
///
/// Reads until the ELM `>` prompt, strips an echoed command line and caps the
/// reply size to avoid unbounded buffering on garbage input.
pub struct StreamProbeLink<S: Read + Write> {
    stream: S,
}

impl<S: Read + Write> StreamProbeLink<S> {
    pub fn new(stream: S) -> Self {
        StreamProbeLink { stream }
    }

    pub fn into_inner(self) -> S {
        self.stream
    }
}

fn map_io_error(e: std::io::Error) -> ProbeError {
    match e.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => ProbeError::Timeout,
        _ => ProbeError::Io(e.to_string()),
    }
}

fn strip_command_echo(raw: &str, cmd: &str) -> String {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return raw.to_string();
    }
    let trimmed = raw.trim_start_matches(['\r', '\n']);
    let mut parts = trimmed.splitn(2, ['\r', '\n']);
    if let Some(first) = parts.next() {
        if first.trim().eq_ignore_ascii_case(cmd) {
            if let Some(rest) = parts.next() {
                return rest.trim_start_matches(['\r', '\n']).to_string();
            }
            return String::new();
        }
    }
    raw.to_string()
}

impl<S: Read + Write> ProbeLink for StreamProbeLink<S> {
    fn command(&mut self, cmd: &str) -> ProbeResult<String> {
        self.stream
            .write_all(cmd.as_bytes())
            .map_err(map_io_error)?;
        self.stream.write_all(b"\r").map_err(map_io_error)?;
        self.stream.flush().map_err(map_io_error)?;
        let mut out = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            match self.stream.read(&mut byte) {
                Ok(0) => {
                    if out.is_empty() {
                        return Err(ProbeError::Io("ELM/STN bağlantısı kapandı".into()));
                    }
                    break;
                }
                Ok(_) => {
                    if byte[0] == b'>' {
                        break;
                    }
                    out.push(byte[0]);
                    if out.len() >= MAX_PROBE_REPLY_BYTES {
                        return Err(ProbeError::Io("ELM/STN yanıtı çok uzun".into()));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(map_io_error(e)),
            }
        }
        let text = String::from_utf8_lossy(&out);
        Ok(strip_command_echo(&text, cmd))
    }
}

// ---------------------------------------------------------------------------
// Adapter classification
// ---------------------------------------------------------------------------

/// Adapter quality/trust class derived from probe responses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AdapterClass {
    /// STN/OBDLink-class adapter with multiprotocol STP support.
    StnObdLink,
    /// vLinker/Vgate firmware identity (STN-based hardware).
    VLinker,
    /// Standard/genuine ELM327 with limited buffer.
    StandardElm,
    /// Cheap ELM327 clone: no STN, >7-byte truncation, failed 29-bit/STP53
    /// or errors/timeouts.
    RestrictedClone,
}

impl AdapterClass {
    /// Stable machine-readable identifier for JSON/CLI output.
    pub fn as_str(self) -> &'static str {
        match self {
            AdapterClass::StnObdLink => "stn_obdlink",
            AdapterClass::VLinker => "vlinker",
            AdapterClass::StandardElm => "standard_elm",
            AdapterClass::RestrictedClone => "restricted_clone",
        }
    }

    /// Human-readable Turkish label.
    pub fn label(self) -> &'static str {
        match self {
            AdapterClass::StnObdLink => "STN/OBDLink (çoklu protokol, STP destekli)",
            AdapterClass::VLinker => "vLinker / Vgate (STN tabanlı)",
            AdapterClass::StandardElm => "Standart ELM327 (sınırlı tampon)",
            AdapterClass::RestrictedClone => "Kısıtlı ELM327 klonu (7 byte / eksik yetenek)",
        }
    }

    /// Human-readable Turkish trust note (always includes the
    /// `vehicle_verified: false` caveat).
    pub fn trust_note(self) -> &'static str {
        match self {
            AdapterClass::StnObdLink => {
                "STN/OBDLink sınıfı: çoklu protokol ve STP geçişi beklenir; yetenek bayrakları yalnızca bu probe yanıtlarına dayanır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
            }
            AdapterClass::VLinker => {
                "vLinker/Vgate sınıfı: STN tabanlı donanım kimliği; yetenek bayrakları probe yanıtlarına dayanır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
            }
            AdapterClass::StandardElm => {
                "Standart ELM327: temel okuma için uygun olabilir ancak tampon sınırlıdır; 7 byte üstü UDS ve MS-CAN (STP53) güvenilir değildir, gerçek araçta doğrulanmadı (vehicle_verified: false)."
            }
            AdapterClass::RestrictedClone => {
                "Kısıtlı klon: 7 byte üstü çoklu-çerçeve, 29-bit ve/veya STP53 başarısız; yazma ve uzun UDS işlemleri için güvenilmez. OBDLink EX veya vLinker FS önerilir; gerçek araçta doğrulanmadı (vehicle_verified: false)."
            }
        }
    }
}

/// Raw ELM/STN probe responses used by the pure [`classify_adapter`] function.
///
/// Each `Option<String>` holds the adapter's reply; `None` means the command
/// timed out, errored or was not run. Tests can build this struct from
/// synthetic responses without any hardware.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdapterProbe {
    /// Reply to `ATI` (adapter version).
    pub ati: Option<String>,
    /// Reply to `STI` (STN firmware identity; `?`/timeout on plain ELM or clones).
    pub sti: Option<String>,
    /// Reply to `STDI` (STN device identifier, e.g. OBDLink EX).
    pub stdi: Option<String>,
    /// Reply to `AT@1` (device description string).
    pub at_at1: Option<String>,
    /// Reply to `ATH1` (headers on check).
    pub ath: Option<String>,
    /// Reply to `STP53` (Ford MS-CAN 125 kbps bus switch).
    pub stp53: Option<String>,
    /// Reply to `ATSP7` (29-bit CAN protocol select).
    pub atsp7: Option<String>,
    /// Reply to `ATCP 18` (29-bit priority byte for FCA `18DA..` headers).
    pub atcp: Option<String>,
    /// Reply to 29-bit header check (`ATSH DA 10 F1` after `ATCP 18`,
    /// equivalent to full `ATSH 18DA10F1` header behavior where accepted).
    pub atsh_29bit: Option<String>,
    /// Reply to a read-only multi-frame test request (OBD-II Mode 09 PID 02
    /// VIN read `0902`) or a synthetic loopback/mock multi-frame response.
    pub multi_frame: Option<String>,
    /// Mean measured response latency in milliseconds, when available.
    pub latency_ms: Option<u64>,
}

/// Adapter report produced by [`probe_adapter`] / [`classify_adapter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterReport {
    pub class: AdapterClass,
    /// Joined identity responses (`ATI`, `STI`, `STDI`, `AT@1`).
    pub identity: String,
    pub supports_multi_frame: bool,
    pub supports_ms_can_stp53: bool,
    pub supports_29bit: bool,
    /// Conservative class-based payload-buffer hint in bytes.
    pub max_payload_hint: usize,
    pub warnings: Vec<String>,
    pub recommended_baud: u32,
    /// Always `false`: software-only probe, never real-vehicle verification.
    pub vehicle_verified: bool,
    /// Mean measured latency of answered probe commands in milliseconds.
    pub latency_ms: Option<u64>,
}

impl AdapterReport {
    pub fn trust_note(&self) -> &'static str {
        self.class.trust_note()
    }

    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "class".to_string(),
                Json::String(self.class.as_str().to_string()),
            ),
            (
                "label".to_string(),
                Json::String(self.class.label().to_string()),
            ),
            ("identity".to_string(), Json::String(self.identity.clone())),
            (
                "supports_multi_frame".to_string(),
                Json::Bool(self.supports_multi_frame),
            ),
            (
                "supports_ms_can_stp53".to_string(),
                Json::Bool(self.supports_ms_can_stp53),
            ),
            (
                "supports_29bit".to_string(),
                Json::Bool(self.supports_29bit),
            ),
            (
                "max_payload_hint".to_string(),
                Json::Number(self.max_payload_hint as f64),
            ),
            (
                "warnings".to_string(),
                Json::Array(
                    self.warnings
                        .iter()
                        .cloned()
                        .map(Json::String)
                        .collect(),
                ),
            ),
            (
                "recommended_baud".to_string(),
                Json::Number(self.recommended_baud as f64),
            ),
            (
                "trust_note".to_string(),
                Json::String(self.class.trust_note().to_string()),
            ),
            (
                "latency_ms".to_string(),
                match self.latency_ms {
                    Some(ms) => Json::Number(ms as f64),
                    None => Json::Null,
                },
            ),
            (
                "vehicle_verified".to_string(),
                Json::Bool(self.vehicle_verified),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

fn clean_response(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch == '\t' || ch == '\r' || ch == '\n' || !ch.is_control() {
            out.push(ch);
        }
    }
    out.trim().trim_end_matches('>').trim().to_string()
}

fn sanitize_line(raw: &str) -> String {
    let cleaned = clean_response(raw);
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn looks_like_error_reply(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed == "?" {
        return true;
    }
    let upper = trimmed.to_ascii_uppercase();
    upper.contains("ERROR")
        || upper.contains("TIMEOUT")
        || upper.contains("NO DATA")
        || upper.contains("UNABLE TO CONNECT")
        || upper.contains("STOPPED")
        || upper.contains("BUFFER FULL")
        || upper.contains("<DATA")
}

fn clean_identity_piece(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let line = sanitize_line(raw);
    if line.is_empty() || looks_like_error_reply(&line) {
        return None;
    }
    let capped: String = line.chars().take(120).collect();
    Some(capped.trim().to_string())
}

fn contains_any_upper(haystacks: &[&str], needles: &[&str]) -> bool {
    haystacks.iter().any(|hay| {
        let upper = hay.to_ascii_uppercase();
        needles.iter().any(|needle| upper.contains(needle))
    })
}

fn has_ok_token(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token.eq_ignore_ascii_case("OK"))
}

fn ack_status(resp: &Option<String>) -> Option<bool> {
    let raw = resp.as_ref()?;
    let text = sanitize_line(raw);
    if text.is_empty() {
        return None;
    }
    let upper = text.to_ascii_uppercase();
    if upper.contains("TIMEOUT") || upper.contains("TIMED OUT") {
        return None;
    }
    if upper.contains("ERROR")
        || upper.contains("NO DATA")
        || upper.contains("NOT OK")
        || upper.contains("UNABLE TO CONNECT")
    {
        return Some(false);
    }
    if has_ok_token(&text) {
        return Some(true);
    }
    Some(false)
}

fn ack_label(status: Option<bool>) -> &'static str {
    match status {
        Some(true) => "OK",
        Some(false) => "reddedildi",
        None => "yanıt yok",
    }
}

/// Parse one ELM response line into its data bytes. A leading 3-hex (11-bit)
/// or 8-hex (29-bit) token is treated as the CAN header when more tokens
/// follow. Returns `None` for garbage or non-frame lines.
fn parse_frame_line_bytes(line: &str) -> Option<Vec<u8>> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut start = 0usize;
    if tokens.len() > 1 {
        let first = tokens[0];
        if (first.len() == 3 || first.len() == 8)
            && first.chars().all(|c| c.is_ascii_hexdigit())
        {
            start = 1;
        }
    }
    let mut data = Vec::new();
    for token in &tokens[start..] {
        if token.len() % 2 != 0 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        for i in (0..token.len()).step_by(2) {
            let byte = u8::from_str_radix(&token[i..i + 2], 16).ok()?;
            data.push(byte);
        }
    }
    if data.is_empty() {
        None
    } else {
        Some(data)
    }
}

/// Classify a multi-frame probe response.
///
/// `None` means inconclusive (no test/empty/`NO DATA`); `Some(false)` means
/// an explicit error, a truncated first frame without consecutive frames, or
/// only a short single frame; `Some(true)` means a complete multi-frame
/// sequence (first + consecutive frame or a single line with > 7 data bytes).
fn parse_multiframe(resp: &Option<String>) -> Option<bool> {
    let raw = resp.as_ref()?;
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let upper = text.to_ascii_uppercase();
    if upper.contains("BUFFER FULL")
        || upper.contains("STOPPED")
        || upper.contains("ERROR")
        || upper == "?"
    {
        return Some(false);
    }
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for line in text.split(['\r', '\n']) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let line_upper = line.to_ascii_uppercase();
        if line_upper == "OK"
            || line_upper == "?"
            || line_upper.contains("SEARCHING")
            || line_upper.contains("NO DATA")
            || line_upper.starts_with("AT")
            || line_upper.starts_with("ST")
        {
            continue;
        }
        if let Some(bytes) = parse_frame_line_bytes(line) {
            frames.push(bytes);
        }
    }
    if frames.is_empty() {
        return None;
    }
    let mut saw_ff = false;
    let mut saw_cf = false;
    let mut saw_single = false;
    for data in &frames {
        if data.len() > 7 {
            return Some(true);
        }
        if let Some(&pci) = data.first() {
            match pci >> 4 {
                0 => {
                    let payload = &data[1..];
                    // A negative UDS reply (7F ...) or a frame beginning
                    // directly with 7F means the read-only test request was
                    // rejected; that is inconclusive, not clone evidence.
                    if pci == 0x7F || payload.first() == Some(&0x7F) {
                        return None;
                    }
                    saw_single = true;
                }
                1 if data.len() >= 2 => saw_ff = true,
                2 if data.len() >= 2 => saw_cf = true,
                _ => {}
            }
        }
    }
    if saw_ff && saw_cf {
        Some(true)
    } else if saw_ff || saw_single {
        Some(false)
    } else {
        None
    }
}

/// Pure classification of adapter probe responses into an [`AdapterReport`].
///
/// Never panics: unknown/empty/garbage responses produce a
/// [`AdapterClass::RestrictedClone`] report with explanatory warnings.
pub fn classify_adapter(probe: &AdapterProbe) -> AdapterReport {
    let ati = clean_identity_piece(probe.ati.as_deref());
    let sti = clean_identity_piece(probe.sti.as_deref());
    let stdi = clean_identity_piece(probe.stdi.as_deref());
    let at1 = clean_identity_piece(probe.at_at1.as_deref());

    let mut identity_parts: Vec<String> = Vec::new();
    for piece in [&ati, &sti, &stdi, &at1].into_iter().flatten() {
        if !identity_parts
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(piece))
        {
            identity_parts.push(piece.clone());
        }
    }
    let identity = if identity_parts.is_empty() {
        "bilinmiyor (kimlik yanıtı yok)".to_string()
    } else {
        identity_parts.join(" | ")
    };
    let ids: Vec<&str> = identity_parts.iter().map(String::as_str).collect();

    let stn_identity = sti
        .as_deref()
        .is_some_and(|s| contains_any_upper(&[s], &["STN"]))
        || contains_any_upper(&ids, &["OBDLINK", "OBD LINK", "STN"]);
    let vlinker_identity =
        contains_any_upper(&ids, &["VLINKER", "V-LINKER", "VGATE", "V-GATE"]);
    let elm_identity = contains_any_upper(&ids, &["ELM327", "ELM 327"]);

    let ath = ack_status(&probe.ath);
    let stp53 = ack_status(&probe.stp53);
    let atsp7 = ack_status(&probe.atsp7);
    let atcp = ack_status(&probe.atcp);
    let atsh = ack_status(&probe.atsh_29bit);

    let supports_ms_can_stp53 = stp53 == Some(true);
    let can29_all_ok = atsp7 == Some(true) && atcp == Some(true) && atsh == Some(true);
    let can29_any_fail = [atsp7, atcp, atsh].contains(&Some(false));
    let can29_unanswered = [atsp7, atcp, atsh].iter().filter(|s| s.is_none()).count();
    let supports_29bit = can29_all_ok;

    let multi = parse_multiframe(&probe.multi_frame);
    let multi_failed = multi == Some(false);
    let stp53_failed = stp53 == Some(false);
    let unanswered_core = [
        probe.ati.is_none(),
        probe.sti.is_none(),
        probe.stdi.is_none(),
        probe.stp53.is_none(),
        probe.atsp7.is_none(),
        probe.atcp.is_none(),
        probe.atsh_29bit.is_none(),
    ]
    .into_iter()
    .filter(|missing| *missing)
    .count();

    let mut clone_score: u32 = 0;
    if multi_failed {
        clone_score += 2;
    }
    if can29_any_fail || can29_unanswered == 3 {
        clone_score += 1;
    }
    if stp53_failed {
        clone_score += 1;
    }
    if unanswered_core >= 4 {
        clone_score += 1;
    }
    if identity_parts.is_empty() {
        clone_score += 1;
    }

    let class = if vlinker_identity || stn_identity {
        if clone_score >= 2 {
            AdapterClass::RestrictedClone
        } else if vlinker_identity {
            AdapterClass::VLinker
        } else {
            AdapterClass::StnObdLink
        }
    } else if elm_identity {
        if multi_failed || can29_any_fail || can29_unanswered == 3 || unanswered_core >= 5 {
            AdapterClass::RestrictedClone
        } else {
            AdapterClass::StandardElm
        }
    } else if clone_score >= 1 || identity_parts.is_empty() {
        AdapterClass::RestrictedClone
    } else {
        AdapterClass::StandardElm
    };

    let supports_multi_frame = match multi {
        Some(value) => value,
        None => !matches!(class, AdapterClass::RestrictedClone),
    };
    let (max_payload_hint, recommended_baud) = match class {
        AdapterClass::StnObdLink | AdapterClass::VLinker => {
            (STN_MAX_PAYLOAD_HINT, RECOMMENDED_BAUD_STN)
        }
        AdapterClass::StandardElm => (ELM_MAX_PAYLOAD_HINT, RECOMMENDED_BAUD_ELM),
        AdapterClass::RestrictedClone => (CLONE_MAX_PAYLOAD_HINT, RECOMMENDED_BAUD_ELM),
    };

    let mut warnings = Vec::new();
    if ati.is_none() {
        warnings.push(
            "ATI yanıtı alınamadı (bağlantı, baud hızı veya adaptör beslemesi kontrol edilmeli)."
                .to_string(),
        );
    }
    if identity_parts.is_empty() {
        warnings.push(
            "Adaptör kimliği okunamadı (boş/bozuk yanıt veya zaman aşımı); klon veya bağlantı sorunu olabilir."
                .to_string(),
        );
    } else if !vlinker_identity && !stn_identity && !elm_identity {
        warnings.push(format!(
            "Adaptör kimliği tanınmadı ({identity}); yetenekler probe yanıtlarına göre değerlendirildi."
        ));
    }
    if sti.is_none() {
        if stn_identity {
            warnings.push(
                "STI yanıtı yok; STN/OBDLink kimliği ATI/STDI/AT@1 yanıtlarından okundu."
                    .to_string(),
            );
        } else if elm_identity || vlinker_identity {
            warnings.push(
                "STI yanıtı yok: adaptör STN tabanlı olmayabilir veya klon olabilir.".to_string(),
            );
        }
    }
    if ath == Some(false) {
        warnings.push(
            "ATH1 (başlık açma) reddedildi; 29-bit/çoklu-çerçeve testleri güvenilir olmayabilir."
                .to_string(),
        );
    }
    if !supports_ms_can_stp53 {
        match stp53 {
            Some(false) => warnings.push(
                "STP53 (Ford MS-CAN 125 kbps) reddedildi: adaptör MS-CAN geçişini desteklemiyor (STN tabanlı OBDLink EX / vLinker FS gerekli)."
                    .to_string(),
            ),
            _ => warnings.push(
                "STP53 (Ford MS-CAN 125 kbps) testi yanıt vermedi veya çalıştırılmadı.".to_string(),
            ),
        }
    }
    if !supports_29bit {
        let detail = format!(
            "ATSP7={}, ATCP={}, ATSH={}",
            ack_label(atsp7),
            ack_label(atcp),
            ack_label(atsh)
        );
        if can29_any_fail {
            warnings.push(format!(
                "29-bit Fiat/CAN testi başarısız ({detail}); 18DA10F1 header davranışı güvenilir değil."
            ));
        } else {
            warnings.push(format!(
                "29-bit Fiat/CAN yeteneği doğrulanamadı ({detail}); testler eksik veya yanıtsız."
            ));
        }
    }
    match multi {
        Some(true) => {}
        Some(false) => warnings.push(
            "Çoklu-çerçeve (>7 byte) yanıtı kesildi/reddedildi; tampon 7 byte ile sınırlı olabilir."
                .to_string(),
        ),
        None => warnings.push(
            "Çoklu-çerçeve tampon testi çalıştırılmadı veya ECU yanıtı yok (sınıf varsayılanı kullanıldı)."
                .to_string(),
        ),
    }
    if let Some(ms) = probe.latency_ms {
        if ms >= SLOW_RESPONSE_MS {
            warnings.push(format!(
                "Ölçülen ortalama yanıt gecikmesi yüksek ({ms} ms); yavaş klon, kablo veya baud sorunu olabilir."
            ));
        }
    }
    if matches!(
        class,
        AdapterClass::StandardElm | AdapterClass::RestrictedClone
    ) {
        warnings.push(class.trust_note().to_string());
    }
    warnings.push(
        "Bu rapor yazılım probe yanıtlarına dayanır; gerçek araçta doğrulanmadı (vehicle_verified: false)."
            .to_string(),
    );

    AdapterReport {
        class,
        identity,
        supports_multi_frame,
        supports_ms_can_stp53,
        supports_29bit,
        max_payload_hint,
        warnings,
        recommended_baud,
        vehicle_verified: false,
        latency_ms: probe.latency_ms,
    }
}

fn run_probe_command<L: ProbeLink, C: ProbeClock>(
    link: &mut L,
    clock: &mut C,
    cmd: &str,
    latencies: &mut Vec<u64>,
) -> Option<String> {
    let started = clock.now_ms();
    let result = link.command(cmd);
    let finished = clock.now_ms();
    match result {
        Ok(text) => {
            latencies.push(finished.saturating_sub(started));
            Some(text)
        }
        Err(_) => None,
    }
}

/// Run the adapter probe sequence over a [`ProbeLink`] and classify it.
///
/// Commands sent (in order): `ATI`, `STI`, `STDI`, `AT@1`, `ATH1`, `STP53`,
/// `ATSP7`, `ATCP 18`, `ATSH DA 10 F1`, `0902`. The last one is a read-only
/// OBD-II Mode 09 PID 02 (VIN) request used purely to observe multi-frame
/// response behavior; `NO DATA` is inconclusive, not an error. No write
/// services are sent. Timeouts/errors are recorded as missing responses and
/// reported gracefully.
pub fn probe_adapter<L: ProbeLink, C: ProbeClock>(
    link: &mut L,
    clock: &mut C,
) -> AdapterReport {
    let mut latencies = Vec::new();
    let ati = run_probe_command(link, clock, "ATI", &mut latencies);
    let sti = run_probe_command(link, clock, "STI", &mut latencies);
    let stdi = run_probe_command(link, clock, "STDI", &mut latencies);
    let at_at1 = run_probe_command(link, clock, "AT@1", &mut latencies);
    let ath = run_probe_command(link, clock, "ATH1", &mut latencies);
    let stp53 = run_probe_command(link, clock, "STP53", &mut latencies);
    let atsp7 = run_probe_command(link, clock, "ATSP7", &mut latencies);
    let atcp = run_probe_command(link, clock, "ATCP 18", &mut latencies);
    let atsh_29bit = run_probe_command(link, clock, "ATSH DA 10 F1", &mut latencies);
    let multi_frame = run_probe_command(link, clock, "0902", &mut latencies);
    let latency_ms = if latencies.is_empty() {
        None
    } else {
        let total: u64 = latencies.iter().copied().fold(0u64, u64::saturating_add);
        Some(total / latencies.len() as u64)
    };
    let probe = AdapterProbe {
        ati,
        sti,
        stdi,
        at_at1,
        ath,
        stp53,
        atsp7,
        atcp,
        atsh_29bit,
        multi_frame,
        latency_ms,
    };
    classify_adapter(&probe)
}

/// Convenience wrapper around [`probe_adapter`] using [`SystemClock`].
pub fn probe_adapter_default_clock<L: ProbeLink>(link: &mut L) -> AdapterReport {
    let mut clock = SystemClock::new();
    probe_adapter(link, &mut clock)
}

// ---------------------------------------------------------------------------
// SGW / SFD security-gate detection
// ---------------------------------------------------------------------------

/// Security-gate family inferred from the probe pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SecurityGate {
    None,
    FcaSgw,
    RenaultSgw,
    VagSfd,
    Unknown,
}

impl SecurityGate {
    pub fn as_str(self) -> &'static str {
        match self {
            SecurityGate::None => "none",
            SecurityGate::FcaSgw => "fca_sgw",
            SecurityGate::RenaultSgw => "renault_sgw",
            SecurityGate::VagSfd => "vag_sfd",
            SecurityGate::Unknown => "unknown",
        }
    }

    pub fn label_tr(self) -> &'static str {
        match self {
            SecurityGate::None => "Belirgin güvenlik kapısı yok",
            SecurityGate::FcaSgw => "FCA SGW (Security Gateway)",
            SecurityGate::RenaultSgw => "Renault/Dacia SGW",
            SecurityGate::VagSfd => "VAG SFD (Schutz der Fahrzeugelektronik)",
            SecurityGate::Unknown => "Bilinmeyen güvenlik kapısı",
        }
    }
}

/// Outcome of one diagnostic probe request, independent of wire frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// Positive UDS response payload (e.g. `62 F1 90 ...`).
    Positive(Vec<u8>),
    /// Negative UDS response with the request service id and NRC.
    Negative { service: u8, nrc: u8 },
    /// No reply (silence/timeout).
    Timeout,
    /// Not executed (e.g. blocked by `SafetyMode::RealReadOnly` or skipped).
    #[default]
    NotRun,
    /// Transport/protocol error that is not a UDS NRC.
    Error(String),
}

fn nrc_label_tr(nrc: u8) -> &'static str {
    match nrc {
        0x11 => "serviceNotSupported",
        0x12 => "subFunctionNotSupported",
        0x13 => "incorrectMessageLengthOrInvalidFormat",
        0x22 => "conditionsNotCorrect",
        0x31 => "requestOutOfRange",
        0x33 => "securityAccessDenied",
        0x35 => "invalidKey",
        0x36 => "exceedNumberOfAttempts",
        0x37 => "requiredTimeDelayNotExpired",
        0x78 => "responsePending",
        0x7F => "serviceNotSupportedInActiveSession",
        _ => "bilinmeyen NRC",
    }
}

impl ProbeOutcome {
    /// Parse raw UDS response payload bytes into an outcome. A leading `0x7F`
    /// with service and NRC bytes becomes [`ProbeOutcome::Negative`].
    pub fn from_payload(payload: &[u8]) -> Self {
        if payload.is_empty() {
            return ProbeOutcome::Error("boş yanıt".into());
        }
        if payload[0] == 0x7F {
            if payload.len() >= 3 {
                return ProbeOutcome::Negative {
                    service: payload[1],
                    nrc: payload[2],
                };
            }
            return ProbeOutcome::Error("eksik negatif yanıt (0x7F)".into());
        }
        ProbeOutcome::Positive(payload.to_vec())
    }

    pub fn is_positive(&self) -> bool {
        matches!(self, ProbeOutcome::Positive(_))
    }

    /// True for the gate-like failures: NRC 0x33 (`securityAccessDenied`),
    /// NRC 0x7F (`serviceNotSupportedInActiveSession`) or silence/timeout.
    pub fn is_gate_denial(&self) -> bool {
        match self {
            ProbeOutcome::Negative { nrc, .. } => matches!(nrc, 0x33 | 0x7F),
            ProbeOutcome::Timeout => true,
            _ => false,
        }
    }

    /// Turkish one-line description used in `evidence`.
    pub fn describe_tr(&self) -> String {
        match self {
            ProbeOutcome::Positive(bytes) => {
                format!("olumlu yanıt ({} bayt)", bytes.len())
            }
            ProbeOutcome::Negative { service, nrc } => format!(
                "negatif yanıt (servis 0x{service:02X}, NRC 0x{nrc:02X} {})",
                nrc_label_tr(*nrc)
            ),
            ProbeOutcome::Timeout => "zaman aşımı / sessizlik (yanıt yok)".to_string(),
            ProbeOutcome::NotRun => {
                "çalıştırılmadı (salt-okunur koruması veya test atlandı)".to_string()
            }
            ProbeOutcome::Error(msg) => format!("taşıma/protokol hatası: {msg}"),
        }
    }
}

/// Structured outcomes of the security-gate probe sequence. Fields default
/// to [`ProbeOutcome::NotRun`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GateProbeResults {
    /// `0x22` DID read (expected to work behind many gates).
    pub read_did: ProbeOutcome,
    /// `0x10 0x03` extended diagnostic session.
    pub extended_session: ProbeOutcome,
    /// `0x27 0x01` security access seed request.
    pub security_access: ProbeOutcome,
    /// `0x14 FF FF FF` clear diagnostic information.
    pub clear_dtcs: ProbeOutcome,
    /// `0x31 0x01 <routine>` start routine.
    pub routine: ProbeOutcome,
    /// Optional `0x2E` write outcome supplied by the caller (e.g. bench or
    /// simulator trace). This module never sends `0x2E` itself.
    pub write_did: ProbeOutcome,
}

/// SGW/SFD classification report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityGateReport {
    pub gate: SecurityGate,
    pub evidence: Vec<String>,
    pub advice_tr: String,
    /// Always `false`: pure software classification, never vehicle-verified.
    pub vehicle_verified: bool,
}

impl SecurityGateReport {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "gate".to_string(),
                Json::String(self.gate.as_str().to_string()),
            ),
            (
                "label".to_string(),
                Json::String(self.gate.label_tr().to_string()),
            ),
            (
                "evidence".to_string(),
                Json::Array(self.evidence.iter().cloned().map(Json::String).collect()),
            ),
            (
                "advice_tr".to_string(),
                Json::String(self.advice_tr.clone()),
            ),
            (
                "vehicle_verified".to_string(),
                Json::Bool(self.vehicle_verified),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

/// Convert an [`Error`] into a [`ProbeOutcome`]. Requests blocked by the
/// [`SafetyMode`] gate were never sent, so they map to [`ProbeOutcome::NotRun`].
pub fn probe_outcome_from_error(error: &Error) -> ProbeOutcome {
    match error {
        Error::Nrc { service, code } => ProbeOutcome::Negative {
            service: *service,
            nrc: *code,
        },
        Error::Timeout => ProbeOutcome::Timeout,
        Error::Blocked(_) => ProbeOutcome::NotRun,
        other => ProbeOutcome::Error(other.to_string()),
    }
}

/// Convert a raw UDS response result (payload bytes from `UdsClient::request`)
/// into a [`ProbeOutcome`].
pub fn probe_outcome_from_result(result: Result<Vec<u8>>) -> ProbeOutcome {
    match result {
        Ok(bytes) => ProbeOutcome::from_payload(&bytes),
        Err(error) => probe_outcome_from_error(&error),
    }
}

/// Convert a status-only UDS result (`Ok(())`) into a [`ProbeOutcome`] using
/// `positive_payload` as the positive response marker.
pub fn probe_outcome_from_status(result: Result<()>, positive_payload: &[u8]) -> ProbeOutcome {
    match result {
        Ok(()) => ProbeOutcome::Positive(positive_payload.to_vec()),
        Err(error) => probe_outcome_from_error(&error),
    }
}

/// Collect [`GateProbeResults`] over a `Transport` using [`UdsClient`].
///
/// Sequence: `0x22` read DID, `0x10 0x03`, `0x27 0x01`, `0x14 FF FF FF`,
/// `0x31 0x01 <routine_id>`. `0x2E` is never sent and stays `NotRun`.
///
/// The [`SafetyMode`] gate is respected: with `SafetyMode::RealReadOnly`
/// only the `0x22` read and the harmless `0x10 0x03` extended reading session
/// are sent; the write/control probes (`0x27`, `0x14`, `0x31`) become
/// [`ProbeOutcome::NotRun`] and `0x2E` is never sent. Use
/// `SafetyMode::Simulation` only against a mock/simulator or bench transport,
/// never on a real vehicle.
pub fn probe_gate_uds<T: Transport>(
    transport: &mut T,
    mode: SafetyMode,
    request_id: u32,
    read_did: u16,
    routine_id: u16,
) -> GateProbeResults {
    let mut client = UdsClient::new(transport, mode);
    let [did_hi, did_lo] = read_did.to_be_bytes();
    let [routine_hi, routine_lo] = routine_id.to_be_bytes();
    let read_did = probe_outcome_from_result(client.request(request_id, &[0x22, did_hi, did_lo]));
    let extended_session = probe_outcome_from_result(client.request(request_id, &[0x10, 0x03]));
    let security_access = probe_outcome_from_result(client.request(request_id, &[0x27, 0x01]));
    let clear_dtcs =
        probe_outcome_from_result(client.request(request_id, &[0x14, 0xFF, 0xFF, 0xFF]));
    let routine = probe_outcome_from_result(client.request(
        request_id,
        &[0x31, 0x01, routine_hi, routine_lo],
    ));
    GateProbeResults {
        read_did,
        extended_session,
        security_access,
        clear_dtcs,
        routine,
        write_did: ProbeOutcome::NotRun,
    }
}

/// Per-module read-only observations used to derive a security-gate
/// classification during `scan --from-db` / `health --from-db`.
///
/// Only read-class services permitted in [`SafetyMode::RealReadOnly`] are
/// represented here (`0x10 0x01`, `0x10 0x03`, `0x19 0x02`, `0x22 F190`).
/// Write/control services (`0x27`, `0x14`, `0x31`, `0x2E`) are never sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadOnlyGateObservations {
    /// Observed `0x22 F190` read DID outcome.
    pub read_did: ProbeOutcome,
    /// Observed `0x10 0x01` default session outcome.
    pub default_session: ProbeOutcome,
    /// Observed `0x10 0x03` extended reading session outcome.
    pub extended_session: ProbeOutcome,
    /// Observed `0x19 0x02` read DTC information outcome.
    pub read_dtcs: ProbeOutcome,
}

fn read_did_failure_rank(outcome: &ProbeOutcome) -> u8 {
    match outcome {
        ProbeOutcome::Positive(_) => 5,
        ProbeOutcome::Negative { .. } => 4,
        ProbeOutcome::Timeout => 3,
        ProbeOutcome::Error(_) => 2,
        ProbeOutcome::NotRun => 1,
    }
}

fn readonly_probe_rank(outcome: &ProbeOutcome) -> u8 {
    if outcome.is_gate_denial() {
        return 5;
    }
    match outcome {
        ProbeOutcome::Positive(_) => 4,
        ProbeOutcome::Negative { .. } => 3,
        ProbeOutcome::Timeout => 2,
        ProbeOutcome::Error(_) => 2,
        ProbeOutcome::NotRun => 1,
    }
}

fn merge_readonly_outcomes<'a>(
    observations: impl Iterator<Item = &'a ReadOnlyGateObservations>,
    field: fn(&ReadOnlyGateObservations) -> &ProbeOutcome,
) -> ProbeOutcome {
    let mut best: Option<&ProbeOutcome> = None;
    for observation in observations {
        let value = field(observation);
        if best.is_none_or(|current| readonly_probe_rank(value) > readonly_probe_rank(current)) {
            best = Some(value);
        }
    }
    best.cloned().unwrap_or(ProbeOutcome::NotRun)
}

impl ReadOnlyGateObservations {
    /// Convert read-only observations into the [`GateProbeResults`] shape
    /// consumed by [`detect_security_gate`].
    ///
    /// Write/control services are never sent and stay [`ProbeOutcome::NotRun`].
    /// Gate-like denials observed on read-only `0x19 0x02` / `0x10 0x01`
    /// probes are mapped onto protected-service slots purely for
    /// classification so FCA/Renault/VAG gates can be identified without
    /// sending `0x27`/`0x14`/`0x31`/`0x2E`.
    pub fn to_gate_probe_results(&self) -> GateProbeResults {
        let mut results = GateProbeResults {
            read_did: self.read_did.clone(),
            extended_session: self.extended_session.clone(),
            security_access: ProbeOutcome::NotRun,
            clear_dtcs: ProbeOutcome::NotRun,
            routine: ProbeOutcome::NotRun,
            write_did: ProbeOutcome::NotRun,
        };
        if results.read_did.is_positive() && !results.extended_session.is_gate_denial() {
            if self.read_dtcs.is_gate_denial() {
                results.clear_dtcs = self.read_dtcs.clone();
                results.routine = self.read_dtcs.clone();
            }
            if self.default_session.is_gate_denial() {
                if matches!(results.security_access, ProbeOutcome::NotRun) {
                    results.security_access = self.default_session.clone();
                }
                if matches!(results.routine, ProbeOutcome::NotRun) {
                    results.routine = self.default_session.clone();
                }
                if matches!(results.clear_dtcs, ProbeOutcome::NotRun) {
                    results.clear_dtcs = self.default_session.clone();
                }
            }
        }
        results
    }
}

/// Aggregate per-module read-only gate observations into one representative
/// observation. Modules whose `0x22 F190` read succeeded are preferred; among
/// them gate-like denials on read-only services win over positive outcomes.
pub fn aggregate_readonly_gate_observations(
    observations: &[ReadOnlyGateObservations],
) -> ReadOnlyGateObservations {
    let responding: Vec<&ReadOnlyGateObservations> = observations
        .iter()
        .filter(|obs| obs.read_did.is_positive())
        .collect();
    let pool: Vec<&ReadOnlyGateObservations> = if responding.is_empty() {
        observations.iter().collect()
    } else {
        responding
    };
    if pool.is_empty() {
        return ReadOnlyGateObservations::default();
    }
    let read_did = if pool.iter().any(|obs| obs.read_did.is_positive()) {
        pool[0].read_did.clone()
    } else {
        pool.iter()
            .max_by_key(|obs| read_did_failure_rank(&obs.read_did))
            .map(|obs| obs.read_did.clone())
            .unwrap_or_default()
    };
    ReadOnlyGateObservations {
        read_did,
        default_session: merge_readonly_outcomes(pool.iter().copied(), |o| &o.default_session),
        extended_session: merge_readonly_outcomes(pool.iter().copied(), |o| &o.extended_session),
        read_dtcs: merge_readonly_outcomes(pool.iter().copied(), |o| &o.read_dtcs),
    }
}

/// Derive [`GateProbeResults`] from per-module read-only observations without
/// touching any transport.
pub fn gate_probe_results_from_readonly(
    observations: &[ReadOnlyGateObservations],
) -> GateProbeResults {
    aggregate_readonly_gate_observations(observations).to_gate_probe_results()
}

/// Read-only SGW/SFD probe sequence that never sends write/control services
/// (`0x27`, `0x14`, `0x31`, `0x2E`).
///
/// Sends only `0x22 F190`, `0x10 0x03` (extended reading session) and
/// `0x19 0x02` (read DTC information), all permitted in
/// [`SafetyMode::RealReadOnly`] and simulation. The outcomes map into
/// [`GateProbeResults`] so [`detect_security_gate`] can classify FCA/Renault/
/// VAG gates without any write attempt.
pub fn probe_gate_readonly<T: Transport>(
    transport: &mut T,
    mode: SafetyMode,
    request_id: u32,
    read_did: u16,
) -> GateProbeResults {
    let mut client = UdsClient::new(transport, mode);
    let [did_hi, did_lo] = read_did.to_be_bytes();
    let read_did = probe_outcome_from_result(client.request(request_id, &[0x22, did_hi, did_lo]));
    let extended_session = probe_outcome_from_result(client.request(request_id, &[0x10, 0x03]));
    let read_dtcs = probe_outcome_from_result(client.request(request_id, &[0x19, 0x02, 0xFF]));
    ReadOnlyGateObservations {
        read_did,
        default_session: ProbeOutcome::NotRun,
        extended_session,
        read_dtcs,
    }
    .to_gate_probe_results()
}

/// Classify SGW/SFD from read-only per-module observations with truthful
/// Turkish evidence. Never touches hardware; statements only describe
/// read-class services (`0x22`, `0x10`, `0x19`).
pub fn detect_security_gate_readonly(
    brand: &str,
    observations: &[ReadOnlyGateObservations],
) -> SecurityGateReport {
    let aggregate = aggregate_readonly_gate_observations(observations);
    let results = aggregate.to_gate_probe_results();
    let base = detect_security_gate(brand, &results);
    let mut evidence = vec![
        format!("0x22 F190 okuması: {}", aggregate.read_did.describe_tr()),
        format!(
            "0x10 0x03 genişletilmiş oturum: {}",
            aggregate.extended_session.describe_tr()
        ),
        format!(
            "0x10 0x01 varsayılan oturum: {}",
            aggregate.default_session.describe_tr()
        ),
        format!("0x19 0x02 DTC okuma: {}", aggregate.read_dtcs.describe_tr()),
    ];
    if !aggregate.read_did.is_positive() {
        evidence.push(
            "0x22 DID okuması başarılı olmadığı için SGW/SFD ayrımı yapılamadı.".to_string(),
        );
    } else {
        let mut blocked: Vec<&str> = Vec::new();
        if aggregate.extended_session.is_gate_denial() {
            blocked.push("0x10 0x03");
        }
        if aggregate.read_dtcs.is_gate_denial() {
            blocked.push("0x19 0x02");
        }
        if aggregate.default_session.is_gate_denial() {
            blocked.push("0x10 0x01");
        }
        if !blocked.is_empty() {
            evidence.push(format!(
                "Engellenen salt-okunur servisler: {} (NRC 0x33/0x7F veya zaman aşımı).",
                blocked.join(", ")
            ));
        }
        if base.gate == SecurityGate::Unknown {
            let family = brand_family(brand);
            if !matches!(
                family,
                BrandFamily::Fca | BrandFamily::Renault | BrandFamily::Vag
            ) {
                evidence.push(
                    "Marka profili FCA/Renault/VAG güvenlik kapısı aileleriyle eşleşmedi."
                        .to_string(),
                );
            }
        }
    }
    let mapped = !matches!(results.security_access, ProbeOutcome::NotRun)
        || !matches!(results.clear_dtcs, ProbeOutcome::NotRun)
        || !matches!(results.routine, ProbeOutcome::NotRun);
    if mapped {
        evidence.push(
            "Not: 0x10/0x19 okuma reddi sınıflandırma için korumalı servis alanlarına eşlendi; 0x27/0x14/0x31/0x2E gönderilmedi.".to_string(),
        );
    }
    evidence.push(
        "0x27/0x14/0x31/0x2E yazma/kontrol servisleri salt-okunur taramada gönderilmedi."
            .to_string(),
    );
    SecurityGateReport {
        gate: base.gate,
        evidence,
        advice_tr: base.advice_tr,
        vehicle_verified: false,
    }
}

fn brand_tokens(brand: &str) -> Vec<String> {
    brand
        .trim()
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_any_token(tokens: &[String], words: &[&str]) -> bool {
    tokens.iter().any(|token| words.contains(&token.as_str()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrandFamily {
    Fca,
    Renault,
    Vag,
    Bmw,
    Ford,
    Standard,
    Unknown,
}

const FCA_WORDS: &[&str] = &[
    "fiat",
    "fca",
    "stellantis",
    "alfa",
    "jeep",
    "lancia",
    "abarth",
    "maserati",
    "dodge",
    "chrysler",
    "ram",
];
const RENAULT_WORDS: &[&str] = &["renault", "dacia", "alpine"];
const VAG_WORDS: &[&str] = &[
    "vw",
    "volkswagen",
    "vag",
    "audi",
    "seat",
    "cupra",
    "skoda",
    "porsche",
    "bentley",
    "lamborghini",
];
const BMW_WORDS: &[&str] = &["bmw", "mini"];
const FORD_WORDS: &[&str] = &["ford", "lincoln"];
const STANDARD_WORDS: &[&str] = &[
    "toyota",
    "lexus",
    "honda",
    "acura",
    "hyundai",
    "kia",
    "genesis",
    "nissan",
    "infiniti",
    "mazda",
    "suzuki",
    "mitsubishi",
    "subaru",
    "isuzu",
    "daihatsu",
    "ssangyong",
    "mercedes",
    "benz",
    "smart",
    "opel",
    "vauxhall",
    "peugeot",
    "citroen",
    "ds",
    "psa",
    "gm",
    "chevrolet",
    "cadillac",
    "buick",
    "gmc",
    "tesla",
    "byd",
    "chery",
    "geely",
    "mg",
    "volvo",
    "polestar",
    "jaguar",
    "land",
    "rover",
    "lada",
    "togg",
    "proton",
    "perodua",
    "saab",
    "haval",
    "omoda",
    "jaecoo",
    "xpeng",
    "nio",
    "zeekr",
];

fn brand_family(brand: &str) -> BrandFamily {
    let tokens = brand_tokens(brand);
    if tokens.is_empty() {
        return BrandFamily::Unknown;
    }
    if has_any_token(&tokens, FCA_WORDS) {
        BrandFamily::Fca
    } else if has_any_token(&tokens, RENAULT_WORDS) {
        BrandFamily::Renault
    } else if has_any_token(&tokens, VAG_WORDS) {
        BrandFamily::Vag
    } else if has_any_token(&tokens, BMW_WORDS) {
        BrandFamily::Bmw
    } else if has_any_token(&tokens, FORD_WORDS) {
        BrandFamily::Ford
    } else if has_any_token(&tokens, STANDARD_WORDS) {
        BrandFamily::Standard
    } else {
        BrandFamily::Unknown
    }
}

fn advice_for_gate(gate: SecurityGate) -> &'static str {
    match gate {
        SecurityGate::FcaSgw => {
            "FCA SGW (Security Gateway) olasılığı yüksek: 0x22 DID okuması çalışırken 0x10 0x03 / 0x27 / 0x14 / 0x31 gibi korumalı servisler NRC 0x33, NRC 0x7F veya zaman aşımı ile engellendi. 2018+ Fiat/Alfa/Jeep modellerinde OBD soketi arkasındaki SGW için 12+8 bypass kablosu ve renkli ara kablo seti gerekir (A1 Yeşil ABS/direksiyon, A2 Kırmızı Airbag, A3 Sarı B-CAN gövde/gösterge). Önce salt-okunur teşhis yapın; arıza silme/PROXI/yazma işlemlerini yalnızca yetkili prosedür ve yedekleme ile deneyin. Bu değerlendirme yazılımsaldır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
        }
        SecurityGate::RenaultSgw => {
            "Renault/Dacia SGW olasılığı yüksek: 0x22 DID okuması çalışırken korumalı servisler NRC 0x33, NRC 0x7F veya zaman aşımı ile engellendi. 2020+ Renault/Dacia modellerinde OBD soketine 16+32 SGW adaptörü takılması gerekir. Önce salt-okunur teşhis yapın; yazma/silme işlemlerini yalnızca yetkili prosedür ve yedekleme ile deneyin. Bu değerlendirme yazılımsaldır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
        }
        SecurityGate::VagSfd => {
            "VAG SFD (Schutz der Fahrzeugelektronik) olasılığı yüksek: 0x22 DID okuması çalışırken yetkisiz yazma/rutin servisleri NRC 0x33, NRC 0x7F veya zaman aşımı ile engellendi. SFD kilidi yetkisiz yazmayı engeller; açmak için yetkili üretici tanılama onayı (ODIS çevrimiçi / SFD onayı) gerekir. Bu onay yoksa salt-okunur teşhisle sınırlı kalın; yetkisiz yazma veya kilit açma denemesi yapılmamalıdır. Bu değerlendirme yazılımsaldır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
        }
        SecurityGate::Unknown => {
            "SGW/SFD benzeri bir engel görüldü ancak marka profiliyle güvenilir şekilde eşleştirilemedi. Önce salt-okunur teşhis yapın; kontak, OBD soketi ve ECU erişimini kontrol edin, araç/ECU dokümanını doğrulayın. FCA ise 12+8 bypass + A1/A2/A3 renkli kablo, Renault/Dacia ise 16+32 SGW adaptörü, VAG ise ODIS/SFD onayı gerekir; körlemesine yazma denemeyin. Bu değerlendirme yazılımsaldır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
        }
        SecurityGate::None => {
            "Belirgin bir SGW/SFD güvenlik kapısı engeli görülmedi (veya korumalı servisler çalıştırılmadı). Yine de ilk bağlantıda salt-okunur modda ilerleyin, kontağı açık tutun ve araç/ECU doğrulaması olmadan yazma yapmayın. Bu değerlendirme yazılımsaldır, gerçek araçta doğrulanmadı (vehicle_verified: false)."
        }
    }
}

/// Pure SGW/SFD classification from a brand and structured probe outcomes.
///
/// Pattern: the `0x22` DID read works while protected operations (`0x10 0x03`,
/// `0x27`, `0x14`, `0x31`, optionally `0x2E`) fail with NRC 0x33, NRC 0x7F or
/// silence/timeout. Brand selects the gate family; the advice is Turkish and
/// keeps `vehicle_verified: false`, recommending read-only diagnostics first
/// and never encouraging unauthorized writes.
pub fn detect_security_gate(brand: &str, results: &GateProbeResults) -> SecurityGateReport {
    let family = brand_family(brand);
    let mut evidence = vec![
        format!("0x22 DID okuması: {}", results.read_did.describe_tr()),
        format!(
            "0x10 0x03 genişletilmiş oturum: {}",
            results.extended_session.describe_tr()
        ),
        format!(
            "0x27 güvenlik erişimi (seed): {}",
            results.security_access.describe_tr()
        ),
        format!("0x14 arıza silme: {}", results.clear_dtcs.describe_tr()),
        format!("0x31 rutin: {}", results.routine.describe_tr()),
    ];
    if !matches!(results.write_did, ProbeOutcome::NotRun) {
        evidence.push(format!("0x2E yazma: {}", results.write_did.describe_tr()));
    }

    if !results.read_did.is_positive() {
        evidence.push(
            "0x22 DID okuması başarılı olmadığı için SGW/SFD ayrımı yapılamadı.".to_string(),
        );
        let advice_tr = "0x22 DID okuması başarılı olmadığı için SGW/SFD değerlendirmesi yapılamadı. Kontak, OBD bağlantısı, adaptör ve doğru DID/header seçimini kontrol edin; önce salt-okunur teşhisle ECU'ya erişimi doğrulayın. Gerçek araçta doğrulanmadı (vehicle_verified: false).".to_string();
        return SecurityGateReport {
            gate: SecurityGate::Unknown,
            evidence,
            advice_tr,
            vehicle_verified: false,
        };
    }

    let protected: [(&str, &ProbeOutcome); 5] = [
        ("0x10 0x03", &results.extended_session),
        ("0x27", &results.security_access),
        ("0x14", &results.clear_dtcs),
        ("0x31", &results.routine),
        ("0x2E", &results.write_did),
    ];
    let blocked: Vec<&str> = protected
        .iter()
        .filter(|(_, outcome)| outcome.is_gate_denial())
        .map(|(name, _)| *name)
        .collect();
    let extended_blocked = results.extended_session.is_gate_denial();

    if blocked.is_empty() {
        return SecurityGateReport {
            gate: SecurityGate::None,
            evidence,
            advice_tr: advice_for_gate(SecurityGate::None).to_string(),
            vehicle_verified: false,
        };
    }

    let multiple = blocked.len() >= 2;
    let gate = match family {
        BrandFamily::Fca if extended_blocked || multiple => SecurityGate::FcaSgw,
        BrandFamily::Renault if extended_blocked || multiple => SecurityGate::RenaultSgw,
        BrandFamily::Vag
            if extended_blocked
                || multiple
                || results.write_did.is_gate_denial()
                || results.routine.is_gate_denial() =>
        {
            SecurityGate::VagSfd
        }
        _ => SecurityGate::Unknown,
    };

    evidence.push(format!(
        "Engellenen korumalı servisler: {} (NRC 0x33/0x7F veya zaman aşımı).",
        blocked.join(", ")
    ));
    if gate == SecurityGate::Unknown {
        if family == BrandFamily::Fca && !extended_blocked && !multiple {
            evidence.push(
                "Tek korumalı servis reddi spesifik SGW paterni için yetersiz; salt-okunur kalın."
                    .to_string(),
            );
        } else if family != BrandFamily::Fca
            && family != BrandFamily::Renault
            && family != BrandFamily::Vag
        {
            evidence.push(
                "Marka profili FCA/Renault/VAG güvenlik kapısı aileleriyle eşleşmedi."
                    .to_string(),
            );
        }
    }

    SecurityGateReport {
        gate,
        evidence,
        advice_tr: advice_for_gate(gate).to_string(),
        vehicle_verified: false,
    }
}

// ---------------------------------------------------------------------------
// Physical cable guide
// ---------------------------------------------------------------------------

const IFACE_STN: &str = "OBDLink EX veya vLinker FS (STN tabanlı USB adaptör)";
const SOCKETCAN_ALT: &str =
    "Linux SocketCAN/CAN-FD alternatifi: CANable 2.0 Pro + OBD2 Y-splitter";
const STEP_SOCKETCAN: &str = "Linux'ta ileri teşhis/hat dinleme için CANable 2.0 Pro (izoleli, candleLight/gs_usb) + OBD2 Y-splitter ile SocketCAN (can0) veya OEM rutin dinleme kullanılabilir.";

/// Turkish physical cable/adapter recommendation for one brand/module/gate
/// combination. Static strings keep recommendations deterministic; all
/// reports carry `vehicle_verified: false`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableGuide {
    pub brand: String,
    pub ecu_or_module: String,
    pub gate: Option<SecurityGate>,
    pub interfaces: Vec<&'static str>,
    pub cables: Vec<&'static str>,
    pub steps_tr: Vec<&'static str>,
    pub warnings_tr: Vec<&'static str>,
    pub summary_tr: String,
    /// Always `false`: static guide, never real-vehicle verification.
    pub vehicle_verified: bool,
}

impl CableGuide {
    pub fn to_json(&self) -> Json {
        let gates = match self.gate {
            Some(gate) => Json::String(gate.as_str().to_string()),
            None => Json::Null,
        };
        Json::Object(vec![
            ("brand".to_string(), Json::String(self.brand.clone())),
            (
                "ecu_or_module".to_string(),
                Json::String(self.ecu_or_module.clone()),
            ),
            ("gate".to_string(), gates),
            (
                "interfaces".to_string(),
                Json::Array(
                    self.interfaces
                        .iter()
                        .map(|s| Json::String((*s).to_string()))
                        .collect(),
                ),
            ),
            (
                "cables".to_string(),
                Json::Array(
                    self.cables
                        .iter()
                        .map(|s| Json::String((*s).to_string()))
                        .collect(),
                ),
            ),
            (
                "steps_tr".to_string(),
                Json::Array(
                    self.steps_tr
                        .iter()
                        .map(|s| Json::String((*s).to_string()))
                        .collect(),
                ),
            ),
            (
                "warnings_tr".to_string(),
                Json::Array(
                    self.warnings_tr
                        .iter()
                        .map(|s| Json::String((*s).to_string()))
                        .collect(),
                ),
            ),
            (
                "summary_tr".to_string(),
                Json::String(self.summary_tr.clone()),
            ),
            (
                "vehicle_verified".to_string(),
                Json::Bool(self.vehicle_verified),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        json::stringify(&self.to_json())
    }
}

fn push_unique(list: &mut Vec<&'static str>, item: &'static str) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn module_matches(module_lower: &str, keys: &[&str]) -> bool {
    keys.iter().any(|key| module_lower.contains(key))
}

fn contains_year_in_range(text: &str, min: u32, max: u32) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 4 {
                if let Ok(year) = text[start..i].parse::<u32>() {
                    if (min..=max).contains(&year) {
                        return true;
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

fn looks_like_old_vag_module(module_lower: &str) -> bool {
    if module_matches(
        module_lower,
        &[
            "kkl",
            "k-line",
            "kline",
            "kwp1281",
            "kwp2000",
            "kwp",
            "5-baud",
            "5 baud",
            "eski",
            "legacy",
            "old",
            "pre-2004",
            "pre2004",
            "obd1",
            "obd-i",
        ],
    ) {
        return true;
    }
    contains_year_in_range(module_lower, 1980, 2004)
}

fn looks_like_old_bmw_module(module_lower: &str) -> bool {
    module_matches(
        module_lower,
        &[
            "e-ser", "e ser", "e30", "e36", "e46", "e39", "e60", "e61", "e90", "e91", "e92",
            "e93", "e87", "e70", "e71", "e83", "e85", "k+d-can", "k-dcan", "d-can", "eski", "old",
        ],
    )
}

/// Build the Turkish physical cable guide for a brand, ECU/module and
/// optional detected [`SecurityGate`].
///
/// Never panics on unknown/empty brands or modules: unrecognized inputs fall
/// back to standard OBD2/CAN guidance with explicit warnings. All brand,
/// module and gate combinations are deterministic pure string mappings.
pub fn cable_guide(
    brand: &str,
    ecu_or_module: &str,
    gate: Option<SecurityGate>,
) -> CableGuide {
    let family = brand_family(brand);
    let tokens = brand_tokens(brand);
    let module = ecu_or_module.trim().to_lowercase();
    let mut interfaces: Vec<&'static str> = Vec::new();
    let mut cables: Vec<&'static str> = Vec::new();
    let mut steps: Vec<&'static str> = Vec::new();
    let mut warnings: Vec<&'static str> = Vec::new();

    match family {
        BrandFamily::Fca => {
            interfaces.push(IFACE_STN);
            if has_any_token(&tokens, &["stellantis"]) {
                warnings.push(
                    "Stellantis çatısı altındaki PSA/Opel modelleri (Peugeot/Citroen/Opel) FCA B-CAN renkli kablo düzenini kullanmaz; bu rehber Fiat/Alfa/Jeep (FCA) içindir."
                );
            }
            let mut matched = false;
            if module_matches(
                &module,
                &[
                    "b-can",
                    "bcan",
                    "b can",
                    "body",
                    "govde",
                    "gövde",
                    "cluster",
                    "gösterge",
                    "gosterge",
                    "instrument",
                    "dashboard",
                    "ipc",
                    "bcm",
                    "proxi",
                    "proxy",
                    "radio",
                    "uconnect",
                    "climate",
                    "klima",
                ],
            ) {
                push_unique(
                    &mut cables,
                    "Fiat MultiECUScan renkli ara kablo: A3 Sarı (B-CAN gövde/gösterge hattı)",
                );
                push_unique(
                    &mut steps,
                    "B-CAN gövde/gösterge için renkli ara kablo setinden A3 Sarı kabloyu OBD adaptörü ile araç soketi arasına kontak kapalıyken takın.",
                );
                matched = true;
            }
            if module_matches(
                &module,
                &["abs", "esp", "direksiyon", "steering", "eps"],
            ) {
                push_unique(
                    &mut cables,
                    "Fiat MultiECUScan renkli ara kablo: A1 Yeşil (ABS/direksiyon hattı)",
                );
                push_unique(
                    &mut steps,
                    "ABS/direksiyon için renkli ara kablo setinden A1 Yeşil kabloyu OBD adaptörü ile araç soketi arasına kontak kapalıyken takın.",
                );
                matched = true;
            }
            if module_matches(&module, &["airbag", "hava yast", "srs"]) {
                push_unique(
                    &mut cables,
                    "Fiat MultiECUScan renkli ara kablo: A2 Kırmızı (Airbag hattı)",
                );
                push_unique(
                    &mut steps,
                    "Airbag için renkli ara kablo setinden A2 Kırmızı kabloyu OBD adaptörü ile araç soketi arasına kontak kapalıyken takın.",
                );
                matched = true;
            }
            if module_matches(
                &module,
                &[
                    "motor",
                    "engine",
                    "ecm",
                    "ecu",
                    "powertrain",
                    "şanzıman",
                    "saniziman",
                    "gearbox",
                    "dpf",
                ],
            ) {
                push_unique(
                    &mut steps,
                    "Motor/şanzıman (ECM/TCU) için renkli ara kablo gerekmez; OBDLink EX / vLinker FS ile HS-CAN 500 kbps (FCA 29-bit UDS, örn. 18DA10F1) üzerinden salt-okunur bağlanın.",
                );
                matched = true;
            }
            if !matched {
                warnings.push(
                    "Fiat/Stellantis modülü tanınmadı; renkli kablo eşlemesi: A3 Sarı = B-CAN gövde/gösterge, A1 Yeşil = ABS/direksiyon, A2 Kırmızı = Airbag. Modüle göre doğru kabloyu seçin.",
                );
                steps.push(
                    "Önce OBD soketinden salt-okunur teşhis deneyin; modüle göre A1/A2/A3 renkli kablolardan birini kontak kapalıyken takın.",
                );
            }
            let sgw_by_module = module_matches(
                &module,
                &[
                    "sgw",
                    "security gateway",
                    "2018+",
                    "2018 ve sonrası",
                    "2018 ve sonrasi",
                ],
            );
            if gate == Some(SecurityGate::FcaSgw) || sgw_by_module {
                push_unique(
                    &mut cables,
                    "FCA 12+8 SGW bypass kablosu (2018+ Fiat/Alfa/Jeep)",
                );
                push_unique(
                    &mut steps,
                    "12+8 SGW bypass kablosunu OBD soketi ile araç SGW hattı arasına kontak kapalıyken takın; ardından OBDLink EX/vLinker FS ve gerekiyorsa renkli ara kabloyu bağlayın.",
                );
                push_unique(
                    &mut warnings,
                    "FCA SGW: 12+8 bypass olmadan arıza silme, PROXI ve korumalı rutinler çalışmaz. Önce salt-okunur okuyun; yazma/silme işlemlerini yalnızca yetkili prosedür ve yedekleme ile yapın.",
                );
            } else {
                push_unique(
                    &mut warnings,
                    "2018+ FCA modellerinde SGW olabilir; 0x22 okunurken 0x10 0x03/0x27/0x14/0x31 NRC 0x33/0x7F veya zaman aşımı verirse 12+8 SGW bypass kablosu gerekir.",
                );
            }
            push_unique(
                &mut warnings,
                "Fiat MultiECUScan 6-kablolu renk seti (WP29): A1 Yeşil = ABS/EPS/Xenon/K-Line, A2 Kırmızı = eski K-Line Airbag, A3 Sarı = B-CAN gövde/gösterge/PROXI, A4 Mor = Alfa 159/Brera/Delta TPMS & Thesis EPB, A5 Mavi = ikincil MS/BH-CAN (Giulia/Stelvio/500X/Renegade/Tipo-Egea/Ducato MCA), A6 Gri = ikincil HS-CAN C2-CAN (Giulia/Stelvio/500X/Renegade/Ducato 290MCA ABS/Tonale).",
            );
            if module_matches(&module, &["doblo", "k9"]) {
                push_unique(
                    &mut warnings,
                    "Doblo K9 = PSA EMP2 (AEE2010.ev) platformu; FCA B-CAN renkli kablo düzeni yerine PSA/PyPSADiag teşhis hattını kullanın.",
                );
            }
            if module_matches(&module, &["movano", "ducato"]) {
                push_unique(
                    &mut warnings,
                    "Movano C = Fiat Ducato X290 + FCA 12+8 SGW; Ducato 290MCA için A5 Mavi (ikincil MS-CAN) / A6 Gri (C2-CAN ABS) kablolarını ve 12+8 SGW bypass'ını kontrol edin.",
                );
            }
            if module_matches(
                &module,
                &["epb", "tpms", "thesis", "spider", "159", "brera", "delta"],
            ) {
                push_unique(
                    &mut cables,
                    "Fiat MultiECUScan renkli ara kablo: A4 Mor (Alfa 159/Brera/Delta TPMS, Thesis EPB/CDC)",
                );
            }
            if module_matches(
                &module,
                &["giulia", "stelvio", "500x", "renegade", "tipo", "egea", "tonale", "secondary", "c2-can"],
            ) {
                push_unique(
                    &mut cables,
                    "Fiat MultiECUScan renkli ara kablo: A5 Mavi (ikincil MS/BH-CAN) veya A6 Gri (ikincil HS-CAN C2-CAN)",
                );
            }
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
        BrandFamily::Renault => {
            interfaces.push(IFACE_STN);
            let sgw_by_module = module_matches(&module, &["sgw", "security gateway"]);
            if gate == Some(SecurityGate::RenaultSgw) || sgw_by_module {
                push_unique(
                    &mut cables,
                    "Renault/Dacia 16+32 SGW adaptörü (OBD2 araya adaptör)",
                );
                push_unique(
                    &mut steps,
                    "16+32 SGW adaptörünü kontak kapalıyken OBD soketi ile OBDLink EX/vLinker FS arasına takın.",
                );
                push_unique(
                    &mut warnings,
                    "Renault/Dacia SGW: 16+32 adaptör olmadan korumalı servisler (arıza silme, yazma, bazı rutinler) engellenir. Önce salt-okunur okuyun; yazma işlemlerini yetkili prosedür ve yedekleme ile yapın.",
                );
            } else {
                push_unique(
                    &mut warnings,
                    "2020+ Renault/Dacia modellerinde SGW olabilir; 0x22 okunurken korumalı servisler NRC 0x33/0x7F veya zaman aşımı verirse 16+32 SGW adaptörü gerekir.",
                );
            }
            push_unique(
                &mut steps,
                "Renault/Dacia için OBDLink EX veya vLinker FS ile HS-CAN üzerinden salt-okunur teşhisle başlayın.",
            );
            if module_matches(&module, &["townstar"]) {
                push_unique(
                    &mut cables,
                    "Renault/Nissan Townstar için 16+32 SGW adaptörü (OBD2 araya adaptör)",
                );
                push_unique(
                    &mut warnings,
                    "Townstar = Renault (Kangoo tabanlı) platformu; 16+32 SGW adaptörü gerekir.",
                );
            }
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
        BrandFamily::Bmw => {
            if looks_like_old_bmw_module(&module) {
                interfaces.push(IFACE_STN);
                push_unique(
                    &mut cables,
                    "BMW E serisi için K+D-CAN USB / uygun OBD adaptörü",
                );
                push_unique(
                    &mut steps,
                    "E serisi için OBDLink EX/vLinker FS veya K+D-CAN kablosunu bağlayıp salt-okunur teşhis yapın.",
                );
                push_unique(
                    &mut warnings,
                    "BMW E serisi (ör. E46/E90) ENET (OBD2→RJ45) ile çalışmaz; ENET yalnızca F/G serisi ve sonrası içindir.",
                );
            } else {
                interfaces.push("BMW ENET kablosu (OBD2 → RJ45 Ethernet) + laptop Ethernet/DoIP");
                push_unique(
                    &mut cables,
                    "BMW ENET kablosu (OBD2 → RJ45 Ethernet)",
                );
                push_unique(
                    &mut steps,
                    "ENET kablosunun OBD2 ucunu araca, RJ45 ucunu laptop Ethernet portuna takın; F/G serisi için IPv4/DoIP ayarlarını doğrulayın.",
                );
                push_unique(
                    &mut steps,
                    "ENET erişimi yoksa yedek olarak OBDLink EX/vLinker FS ile salt-okunur OBD/CAN teşhisi yapılabilir.",
                );
                push_unique(
                    &mut warnings,
                    "BMW ENET yalnızca F/G serisi ve sonrası içindir; E serisinde çalışmaz. İlk bağlantıda salt-okunur ilerleyin.",
                );
            }
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
        BrandFamily::Vag => {
            if looks_like_old_vag_module(&module) {
                interfaces.push("Orijinal FTDI FT232RL çipli VAG KKL 409.1 USB kablo (FTKKL)");
                push_unique(&mut cables, "FTDI FTKKL / FT232RL 409.1 USB (VAG KKL)");
                push_unique(
                    &mut steps,
                    "Kontak açık, motor çalışmıyor konumda FTDI KKL 409.1 USB kabloyu OBD soketine takın; K-Line (10400 baud / 5-baud KWP1281) teşhisini başlatın.",
                );
                push_unique(
                    &mut warnings,
                    "CH340 klon kablo alınmamalı; 5-baud KWP1281 ve 10400 baud K-Line için orijinal FTDI FT232RL (FTKKL 409.1) şarttır.",
                );
                if gate == Some(SecurityGate::VagSfd) {
                    push_unique(
                        &mut warnings,
                        "Eski VAG K-Line araçlarda SFD beklenmez; SFD raporu modern MQB-Evo/MEB araçlar içindir, profili doğrulayın.",
                    );
                }
            } else {
                interfaces.push(IFACE_STN);
                let sfd = gate == Some(SecurityGate::VagSfd) || module_matches(&module, &["sfd"]);
                if sfd {
                    push_unique(
                        &mut warnings,
                        "VAG SFD (Schutz der Fahrzeugelektronik): yetkisiz yazma ve korumalı rutinler engellenir. SFD kilidi yetkili ODIS çevrimiçi / SFD onayı olmadan açılmamalıdır; onay yoksa salt-okunur teşhisle sınırlı kalın.",
                    );
                    push_unique(
                        &mut steps,
                        "SFD'li modülde önce salt-okunur DID/DTC okuması yapın; yazma gerekiyorsa yetkili ODIS/SFD onay prosedürünü uygulayın.",
                    );
                } else {
                    push_unique(
                        &mut warnings,
                        "2020+ MQB-Evo/MEB VAG araçlarında SFD olabilir; yazma/rutin öncesi SFD durumunu kontrol edin, onay yoksa salt-okunur kalın.",
                    );
                }
                push_unique(
                    &mut steps,
                    "Modern VAG için OBDLink EX veya vLinker FS ile HS-CAN üzerinden salt-okunur teşhisle başlayın.",
                );
            }
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
        BrandFamily::Ford => {
            interfaces.push(IFACE_STN);
            let ms_can = module_matches(
                &module,
                &[
                    "ms-can",
                    "mscan",
                    "ms can",
                    "medium speed",
                    "bcm",
                    "ipc",
                    "apim",
                    "hvac",
                    "dsm",
                    "pam",
                    "cluster",
                    "gösterge",
                    "gosterge",
                    "instrument",
                ],
            );
            if ms_can {
                push_unique(
                    &mut cables,
                    "Ford MS-CAN 125 kbps bağlantısı (STP53) — STN tabanlı OBDLink EX / vLinker FS gerekli",
                );
                push_unique(
                    &mut steps,
                    "Ford MS-CAN modülü için STN adaptörde STP53 (MS-CAN 125 kbps) seçin; HS-CAN ↔ MS-CAN elektronik geçişi kullanılır (pim 3/11 MS-CAN hattı).",
                );
                push_unique(
                    &mut warnings,
                    "Ford MS-CAN (STP53) düz ELM327 klonlarında çalışmaz; OBDLink EX veya vLinker FS kullanın. Adaptör probe raporunda STP53 desteği yoksa MS-CAN okuması yapılamaz.",
                );
            } else {
                push_unique(
                    &mut steps,
                    "Motor/PCM için HS-CAN 500 kbps üzerinden OBDLink EX / vLinker FS ile salt-okunur teşhis yapın.",
                );
                push_unique(
                    &mut warnings,
                    "Ford araçlarda BCM/IPC/APIM/HVAC gibi MS-CAN modülleri için STP53 destekli STN adaptör (OBDLink EX / vLinker FS) gerekir; motor/PCM HS-CAN üzerindedir.",
                );
            }
            if module_matches(&module, &["transit connect", "transitconnect"]) {
                push_unique(
                    &mut warnings,
                    "Transit Connect 2022+ = VW MQB + SFD (VAG tabanlı); Ford MS-CAN (STP53) ve Ford UDS profili yerine VW MQB/SFD prosedürü gerekir.",
                );
                push_unique(
                    &mut steps,
                    "Transit Connect 2022+ için VW MQB HS-CAN ve yetkili SFD onayı gerekir; onay yoksa salt-okunur kalın.",
                );
            }
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
        BrandFamily::Standard => {
            interfaces.push(IFACE_STN);
            interfaces.push(SOCKETCAN_ALT);
            push_unique(
                &mut steps,
                "OBDLink EX veya vLinker FS ile HS-CAN 500 kbps üzerinden salt-okunur teşhisle başlayın.",
            );
            push_unique(&mut steps, STEP_SOCKETCAN);
            push_unique(
                &mut warnings,
                "Standart OBD2/CAN markası: ek renkli kablo gerekmez; 7 byte üstü UDS ve çoklu-çerçeve için STN tabanlı adaptör (OBDLink EX / vLinker FS) tercih edin.",
            );
            if has_any_token(&tokens, &["opel", "vauxhall", "peugeot", "citroen", "ds", "psa"]) {
                push_unique(
                    &mut warnings,
                    "Opel/PSA platform eşleşmeleri (WP29): Corsa F / Astra L / Mokka B / Combo E = PSA (AEE2010.ev, PyPSADiag/psa-re; FCA renkli kablo kullanılmaz); Doblo K9 = PSA EMP2; Movano C = Fiat Ducato X290 + FCA 12+8 SGW.",
                );
                if module_matches(&module, &["movano"]) {
                    push_unique(
                        &mut cables,
                        "FCA 12+8 SGW bypass kablosu (Movano C = Fiat Ducato X290 tabanlı)",
                    );
                    push_unique(
                        &mut steps,
                        "Movano C için FCA 12+8 SGW bypass kablosunu takın; PSA/PyPSADiag teşhis hattını 12+8 sonrası kullanın.",
                    );
                }
                if module_matches(&module, &["corsa", "astra", "mokka", "combo", "doblo"]) {
                    push_unique(
                        &mut steps,
                        "Corsa F / Astra L / Mokka B / Combo E / Doblo K9 PSA grubudur; PyPSADiag/psa-re BSI2010/EMP2 hattını kullanın, FCA B-CAN renkli kablo takmayın.",
                    );
                }
            }
            if has_any_token(&tokens, &["toyota", "lexus"]) && module_matches(&module, &["proace"]) {
                push_unique(
                    &mut warnings,
                    "Toyota Proace = PSA (Citroen Jumpy / Peugeot Expert K0, EMP2) platformu; PSA/PyPSADiag hattı kullanılır, Toyota profili değil.",
                );
            }
            if has_any_token(&tokens, &["nissan", "infiniti"]) && module_matches(&module, &["townstar"]) {
                push_unique(
                    &mut warnings,
                    "Nissan Townstar = Renault (Kangoo tabanlı) platformu; Renault 16+32 SGW adaptörü gerekir.",
                );
            }
        }
        BrandFamily::Unknown => {
            interfaces.push(IFACE_STN);
            interfaces.push(SOCKETCAN_ALT);
            push_unique(
                &mut warnings,
                "Marka profili tanınmadı; standart OBD2/CAN (OBDLink EX / vLinker FS) varsayıldı. Araç özel kablo veya pin düzeni gerektirebilir; önce salt-okunur teşhis yapın.",
            );
            push_unique(
                &mut steps,
                "OBDLink EX veya vLinker FS ile salt-okunur bağlanıp araç/ECU kimliğini doğrulayın.",
            );
            push_unique(&mut steps, STEP_SOCKETCAN);
        }
    }

    match gate {
        Some(SecurityGate::FcaSgw) if family != BrandFamily::Fca => {
            push_unique(
                &mut warnings,
                "Güvenlik kapısı raporu FCA SGW diyor ancak marka FCA/Stellantis profiliyle uyuşmuyor; 12+8 bypass kablosu yalnızca FCA araçlar içindir, profili doğrulayın.",
            );
        }
        Some(SecurityGate::RenaultSgw) if family != BrandFamily::Renault => {
            push_unique(
                &mut warnings,
                "Güvenlik kapısı raporu Renault SGW diyor ancak marka Renault/Dacia profiliyle uyuşmuyor; 16+32 SGW adaptörü yalnızca Renault/Dacia araçlar içindir, profili doğrulayın.",
            );
        }
        Some(SecurityGate::VagSfd) if family != BrandFamily::Vag => {
            push_unique(
                &mut warnings,
                "Güvenlik kapısı raporu VAG SFD diyor ancak marka VAG profiliyle uyuşmuyor; SFD yalnızca VAG araçlar içindir, profili doğrulayın.",
            );
        }
        Some(SecurityGate::Unknown) => {
            push_unique(
                &mut warnings,
                "Güvenlik kapısı türü bilinmiyor; önce salt-okunur teşhis yapın ve araç/ECU dokümanını doğrulayın.",
            );
        }
        _ => {}
    }

    let brand_display = if brand.trim().is_empty() {
        "bilinmeyen marka"
    } else {
        brand.trim()
    };
    let module_display = if ecu_or_module.trim().is_empty() {
        "belirtilmeyen modül"
    } else {
        ecu_or_module.trim()
    };
    let summary_tr = if cables.is_empty() {
        format!(
            "{brand_display} / {module_display} için öneri: {} (uyarı: {}).",
            interfaces.join("; "),
            warnings
                .first()
                .copied()
                .unwrap_or("önce salt-okunur teşhis yapın")
        )
    } else {
        format!(
            "{brand_display} / {module_display} için öneri: {} + {} (uyarı: {}).",
            interfaces.first().copied().unwrap_or(IFACE_STN),
            cables.join(" + "),
            warnings
                .first()
                .copied()
                .unwrap_or("önce salt-okunur teşhis yapın")
        )
    };

    CableGuide {
        brand: brand.to_string(),
        ecu_or_module: ecu_or_module.to_string(),
        gate,
        interfaces,
        cables,
        steps_tr: steps,
        warnings_tr: warnings,
        summary_tr,
        vehicle_verified: false,
    }
}

/// Combine optional adapter, security-gate and cable-guide reports into one
/// JSON document for CLI/Web integration. Missing sections serialize as
/// `null`; every present section keeps `"vehicle_verified":false`.
pub fn doctor_report_json(
    adapter: Option<&AdapterReport>,
    gate: Option<&SecurityGateReport>,
    guide: Option<&CableGuide>,
) -> String {
    let value = Json::Object(vec![
        (
            "adapter".to_string(),
            adapter.map_or(Json::Null, AdapterReport::to_json),
        ),
        (
            "security_gate".to_string(),
            gate.map_or(Json::Null, SecurityGateReport::to_json),
        ),
        (
            "cable_guide".to_string(),
            guide.map_or(Json::Null, CableGuide::to_json),
        ),
    ]);
    json::stringify(&value)
}

// ---------------------------------------------------------------------------
// Tests (all deterministic/synthetic; no real hardware or network)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Frame;
    use std::cell::Cell;
    use std::collections::{HashMap, VecDeque};
    use std::rc::Rc;

    const VIN_MULTIFRAME_RESPONSE: &str = "7E8 10 14 49 02 01 31 47 31\r7E8 21 4A 43 35 34 34 34 52\r7E8 22 37 32 35 32 33 36 37";
    const TRUNCATED_MULTIFRAME_RESPONSE: &str = "7E8 10 14 49 02 01 55 4C";

    fn stn_probe() -> AdapterProbe {
        AdapterProbe {
            ati: Some("ELM327 v1.5".into()),
            sti: Some("STN2120 v5.1.0".into()),
            stdi: Some("OBDLink EX".into()),
            at_at1: Some("OBDLink EX".into()),
            ath: Some("OK".into()),
            stp53: Some("OK".into()),
            atsp7: Some("OK".into()),
            atcp: Some("OK".into()),
            atsh_29bit: Some("OK".into()),
            multi_frame: Some(VIN_MULTIFRAME_RESPONSE.into()),
            latency_ms: Some(12),
        }
    }

    fn elm_probe() -> AdapterProbe {
        AdapterProbe {
            ati: Some("ELM327 v1.5".into()),
            sti: Some("?".into()),
            stdi: Some("?".into()),
            at_at1: Some("OBDII".into()),
            ath: Some("OK".into()),
            stp53: Some("?".into()),
            atsp7: Some("OK".into()),
            atcp: Some("OK".into()),
            atsh_29bit: Some("OK".into()),
            multi_frame: None,
            latency_ms: Some(20),
        }
    }

    // ----- mock probe link / clock ----------------------------------------

    struct MockProbeLink {
        responses: HashMap<String, ProbeResult<String>>,
        sent: Vec<String>,
        now: Rc<Cell<u64>>,
        step_ms: u64,
    }

    impl MockProbeLink {
        fn new(step_ms: u64) -> (Self, Rc<Cell<u64>>) {
            let now = Rc::new(Cell::new(0));
            (
                MockProbeLink {
                    responses: HashMap::new(),
                    sent: Vec::new(),
                    now: Rc::clone(&now),
                    step_ms,
                },
                now,
            )
        }

        fn with(mut self, cmd: &str, reply: ProbeResult<&str>) -> Self {
            self.responses
                .insert(cmd.to_string(), reply.map(str::to_string));
            self
        }

        fn with_ok(self, cmd: &str, reply: &str) -> Self {
            self.with(cmd, Ok(reply))
        }

        fn with_timeout(self, cmd: &str) -> Self {
            self.with(cmd, Err(ProbeError::Timeout))
        }
    }

    impl ProbeLink for MockProbeLink {
        fn command(&mut self, cmd: &str) -> ProbeResult<String> {
            self.sent.push(cmd.to_string());
            self.now.set(self.now.get() + self.step_ms);
            match self.responses.get(cmd) {
                Some(Ok(reply)) => Ok(reply.clone()),
                Some(Err(ProbeError::Timeout)) => Err(ProbeError::Timeout),
                Some(Err(ProbeError::Io(msg))) => Err(ProbeError::Io(msg.clone())),
                None => Err(ProbeError::Timeout),
            }
        }
    }

    struct SharedClock {
        now: Rc<Cell<u64>>,
    }

    impl ProbeClock for SharedClock {
        fn now_ms(&mut self) -> u64 {
            self.now.get()
        }
    }

    fn full_stn_link(step_ms: u64) -> (MockProbeLink, Rc<Cell<u64>>) {
        let (link, now) = MockProbeLink::new(step_ms);
        let link = link
            .with_ok("ATI", "ELM327 v1.5")
            .with_ok("STI", "STN2120 v5.1.0")
            .with_ok("STDI", "OBDLink EX")
            .with_ok("AT@1", "OBDLink EX")
            .with_ok("ATH1", "OK")
            .with_ok("STP53", "OK")
            .with_ok("ATSP7", "OK")
            .with_ok("ATCP 18", "OK")
            .with_ok("ATSH DA 10 F1", "OK")
            .with_ok("0902", VIN_MULTIFRAME_RESPONSE);
        (link, now)
    }

    // ----- adapter classification -----------------------------------------

    #[test]
    fn classifies_synthetic_stn_obdlink_responses() {
        let report = classify_adapter(&stn_probe());
        assert_eq!(report.class, AdapterClass::StnObdLink);
        assert!(report.identity.contains("STN2120"));
        assert!(report.identity.contains("OBDLink EX"));
        assert!(report.supports_multi_frame);
        assert!(report.supports_ms_can_stp53);
        assert!(report.supports_29bit);
        assert_eq!(report.max_payload_hint, STN_MAX_PAYLOAD_HINT);
        assert_eq!(report.recommended_baud, RECOMMENDED_BAUD_STN);
        assert_eq!(report.latency_ms, Some(12));
        assert!(!report.vehicle_verified);
        assert_eq!(report.class.as_str(), "stn_obdlink");
        assert!(report.class.label().contains("STN"));
        assert!(report.class.trust_note().contains("vehicle_verified: false"));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("vehicle_verified: false")));
    }

    #[test]
    fn classifies_vlinker_and_vgate_identities() {
        let vlinker = AdapterProbe {
            ati: Some("ELM327 v1.5".into()),
            sti: Some("STN2255 v5.6.2".into()),
            stdi: Some("vLinker FS".into()),
            at_at1: Some("vLinker FS".into()),
            ath: Some("OK".into()),
            stp53: Some("OK".into()),
            atsp7: Some("OK".into()),
            atcp: Some("OK".into()),
            atsh_29bit: Some("OK".into()),
            multi_frame: Some(VIN_MULTIFRAME_RESPONSE.into()),
            latency_ms: Some(8),
        };
        let report = classify_adapter(&vlinker);
        assert_eq!(report.class, AdapterClass::VLinker);
        assert!(report.identity.to_lowercase().contains("vlinker"));
        assert!(report.supports_ms_can_stp53);
        assert!(report.supports_29bit);
        assert!(report.supports_multi_frame);
        assert_eq!(report.max_payload_hint, STN_MAX_PAYLOAD_HINT);
        assert_eq!(report.recommended_baud, RECOMMENDED_BAUD_STN);
        assert!(!report.vehicle_verified);

        let vgate = AdapterProbe {
            ati: Some("Vgate vLinker MC+".into()),
            sti: None,
            stdi: None,
            at_at1: None,
            ath: Some("OK".into()),
            stp53: Some("OK".into()),
            atsp7: Some("OK".into()),
            atcp: Some("OK".into()),
            atsh_29bit: Some("OK".into()),
            multi_frame: Some(VIN_MULTIFRAME_RESPONSE.into()),
            latency_ms: Some(15),
        };
        let report = classify_adapter(&vgate);
        assert_eq!(report.class, AdapterClass::VLinker);
        assert!(report.warnings.iter().any(|w| w.contains("STI")));
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn classifies_standard_elm_with_limited_buffer() {
        let report = classify_adapter(&elm_probe());
        assert_eq!(report.class, AdapterClass::StandardElm);
        assert!(report.identity.contains("ELM327 v1.5"));
        assert!(report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        assert!(report.supports_29bit);
        assert_eq!(report.max_payload_hint, ELM_MAX_PAYLOAD_HINT);
        assert_eq!(report.recommended_baud, RECOMMENDED_BAUD_ELM);
        assert!(!report.vehicle_verified);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("STP53") && w.contains("reddedildi")));
        assert!(report.warnings.iter().any(|w| w.contains("sınırlı")));
    }

    #[test]
    fn restricted_clone_with_truncated_multiframe() {
        let mut probe = elm_probe();
        probe.multi_frame = Some(TRUNCATED_MULTIFRAME_RESPONSE.into());
        let report = classify_adapter(&probe);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert!(!report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        // 29-bit probe replies were OK, so the capability flag stays honest.
        assert!(report.supports_29bit);
        assert_eq!(report.max_payload_hint, CLONE_MAX_PAYLOAD_HINT);
        assert_eq!(report.recommended_baud, RECOMMENDED_BAUD_ELM);
        assert!(!report.vehicle_verified);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("kesildi") && w.contains("7 byte")));
        assert!(report.warnings.iter().any(|w| w.contains("Kısıtlı klon")));
    }

    #[test]
    fn restricted_clone_with_failed_29bit_and_stp53() {
        let probe = AdapterProbe {
            ati: Some("ELM327 v1.5".into()),
            sti: Some("?".into()),
            stdi: Some("?".into()),
            at_at1: Some("OBDII".into()),
            ath: Some("OK".into()),
            stp53: Some("?".into()),
            atsp7: Some("?".into()),
            atcp: Some("?".into()),
            atsh_29bit: Some("?".into()),
            multi_frame: None,
            latency_ms: Some(45),
        };
        let report = classify_adapter(&probe);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert!(!report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        assert!(!report.supports_29bit);
        assert_eq!(report.max_payload_hint, CLONE_MAX_PAYLOAD_HINT);
        assert!(!report.vehicle_verified);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("29-bit") && w.contains("başarısız")));
        assert!(report.warnings.iter().any(|w| w.contains("STP53")));
    }

    #[test]
    fn fake_stn_identity_with_failed_capabilities_is_restricted_clone() {
        let probe = AdapterProbe {
            ati: Some("ELM327 v1.5".into()),
            sti: Some("STN2120 v5.1.0".into()),
            stdi: Some("OBDLink EX".into()),
            at_at1: Some("OBDLink EX".into()),
            ath: Some("OK".into()),
            stp53: Some("?".into()),
            atsp7: Some("?".into()),
            atcp: Some("?".into()),
            atsh_29bit: Some("?".into()),
            multi_frame: Some(TRUNCATED_MULTIFRAME_RESPONSE.into()),
            latency_ms: Some(900),
        };
        let report = classify_adapter(&probe);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert!(!report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        assert!(!report.supports_29bit);
        assert!(!report.vehicle_verified);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("gecikme") && w.contains("900 ms")));
        assert!(report.warnings.iter().any(|w| w.contains("Kısıtlı klon")));
    }

    #[test]
    fn stn_identity_without_stp53_keeps_class_but_flags_capability() {
        let mut probe = stn_probe();
        probe.stp53 = Some("?".into());
        let report = classify_adapter(&probe);
        assert_eq!(report.class, AdapterClass::StnObdLink);
        assert!(!report.supports_ms_can_stp53);
        assert!(report.supports_29bit);
        assert!(report.supports_multi_frame);
        assert!(report.warnings.iter().any(|w| w.contains("STP53")));
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn empty_and_garbage_responses_never_panic() {
        let empty = classify_adapter(&AdapterProbe::default());
        assert_eq!(empty.class, AdapterClass::RestrictedClone);
        assert!(empty.identity.contains("bilinmiyor"));
        assert!(!empty.supports_multi_frame);
        assert!(!empty.supports_ms_can_stp53);
        assert!(!empty.supports_29bit);
        assert_eq!(empty.max_payload_hint, CLONE_MAX_PAYLOAD_HINT);
        assert!(!empty.vehicle_verified);
        assert!(!empty.warnings.is_empty());

        let garbage = AdapterProbe {
            ati: Some("\u{0}\u{1}???\r\n".into()),
            sti: Some("ÿþ garbage".into()),
            stdi: Some("???".into()),
            at_at1: Some("!!!".into()),
            ath: Some("garbage".into()),
            stp53: Some("garbage".into()),
            atsp7: Some("\u{7f}".into()),
            atcp: Some("ERROR".into()),
            atsh_29bit: Some("NO DATA".into()),
            multi_frame: Some("not hex at all\r??\r".into()),
            latency_ms: Some(9999),
        };
        let report = classify_adapter(&garbage);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert!(!report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        assert!(!report.supports_29bit);
        assert!(!report.vehicle_verified);
        assert!(report.warnings.iter().any(|w| w.contains("gecikme")));
    }

    #[test]
    fn multiframe_parser_handles_sequences_errors_and_garbage() {
        assert_eq!(
            parse_multiframe(&Some(VIN_MULTIFRAME_RESPONSE.into())),
            Some(true)
        );
        // CAF1-style single line with more than 7 data bytes.
        assert_eq!(
            parse_multiframe(&Some(
                "7E8 49 02 01 31 47 31 4A 43 35 34 34 34 52".into()
            )),
            Some(true)
        );
        assert_eq!(
            parse_multiframe(&Some(TRUNCATED_MULTIFRAME_RESPONSE.into())),
            Some(false)
        );
        assert_eq!(
            parse_multiframe(&Some("7E8 10 14 49 02 01 55 4C\rBUFFER FULL".into())),
            Some(false)
        );
        assert_eq!(parse_multiframe(&Some("NO DATA".into())), None);
        assert_eq!(parse_multiframe(&Some("SEARCHING...\r".into())), None);
        assert_eq!(parse_multiframe(&Some("7E8 03 7F 09 12".into())), None);
        assert_eq!(parse_multiframe(&Some("7E8 7F 09 12".into())), None);
        assert_eq!(parse_multiframe(&Some("zz zz".into())), None);
        assert_eq!(parse_multiframe(&None), None);
        // A rejected VIN request is inconclusive, not clone evidence.
        let mut probe = elm_probe();
        probe.multi_frame = Some("7E8 03 7F 09 12".into());
        assert_eq!(classify_adapter(&probe).class, AdapterClass::StandardElm);
    }

    #[test]
    fn ack_and_identity_helpers_handle_noise() {
        assert_eq!(ack_status(&Some("OK".into())), Some(true));
        assert_eq!(ack_status(&Some("OK\r".into())), Some(true));
        assert_eq!(ack_status(&Some("STP53 OK".into())), Some(true));
        assert_eq!(ack_status(&Some("?".into())), Some(false));
        assert_eq!(ack_status(&Some("ERROR".into())), Some(false));
        assert_eq!(ack_status(&Some("BROKEN".into())), Some(false));
        assert_eq!(ack_status(&Some("NOT OK".into())), Some(false));
        assert_eq!(ack_status(&Some("NO DATA".into())), Some(false));
        assert_eq!(ack_status(&Some("TIMEOUT".into())), None);
        assert_eq!(ack_status(&Some("   ".into())), None);
        assert_eq!(ack_status(&None), None);
        assert_eq!(clean_identity_piece(Some("  ELM327   v1.5  ")).as_deref(), Some("ELM327 v1.5"));
        assert_eq!(clean_identity_piece(Some("?")), None);
        assert_eq!(clean_identity_piece(Some("")), None);
        assert_eq!(clean_identity_piece(None), None);
    }

    // ----- probe_adapter / probe link -------------------------------------

    #[test]
    fn mock_probe_runs_expected_commands_and_measures_latency() {
        let (mut link, now) = full_stn_link(10);
        let mut clock = SharedClock { now };
        let report = probe_adapter(&mut link, &mut clock);
        let sent: Vec<&str> = link.sent.iter().map(String::as_str).collect();
        assert_eq!(
            sent,
            vec![
                "ATI",
                "STI",
                "STDI",
                "AT@1",
                "ATH1",
                "STP53",
                "ATSP7",
                "ATCP 18",
                "ATSH DA 10 F1",
                "0902"
            ]
        );
        assert_eq!(report.class, AdapterClass::StnObdLink);
        assert_eq!(report.latency_ms, Some(10));
        assert!(report.supports_multi_frame);
        assert!(report.supports_ms_can_stp53);
        assert!(report.supports_29bit);
        assert!(!report.vehicle_verified);
        // Probe is read-only: no write service ids are ever sent.
        assert!(sent.iter().all(|cmd| {
            !cmd.starts_with("2E") && !cmd.starts_with("14") && !cmd.starts_with("31")
        }));
    }

    #[test]
    fn mock_probe_reports_capability_timeouts_gracefully() {
        let (base, now) = MockProbeLink::new(5);
        let mut link = base
            .with_ok("ATI", "ELM327 v1.5")
            .with_ok("STI", "?")
            .with_ok("STDI", "?")
            .with_ok("AT@1", "?")
            .with_ok("ATH1", "OK")
            .with_ok("STP53", "?")
            .with_timeout("ATSP7")
            .with_timeout("ATCP 18")
            .with_timeout("ATSH DA 10 F1")
            .with_timeout("0902");
        let mut clock = SharedClock { now };
        let report = probe_adapter(&mut link, &mut clock);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert!(!report.supports_ms_can_stp53);
        assert!(!report.supports_29bit);
        assert!(!report.supports_multi_frame);
        assert_eq!(report.max_payload_hint, CLONE_MAX_PAYLOAD_HINT);
        assert_eq!(report.latency_ms, Some(5));
        assert!(!report.vehicle_verified);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("29-bit") && w.contains("doğrulanamadı")));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("Çoklu-çerçeve") || w.contains("çoklu-çerçeve")));
    }

    #[test]
    fn mock_probe_slow_responses_produce_latency_warning() {
        let (mut link, now) = full_stn_link(400);
        let mut clock = SharedClock { now };
        let report = probe_adapter(&mut link, &mut clock);
        assert_eq!(report.class, AdapterClass::StnObdLink);
        assert_eq!(report.latency_ms, Some(400));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("gecikme") && w.contains("400 ms")));
    }

    #[test]
    fn mock_probe_all_timeouts_is_restricted_clone_without_panic() {
        let (mut link, now) = MockProbeLink::new(7);
        let mut clock = SharedClock { now };
        let report = probe_adapter(&mut link, &mut clock);
        assert_eq!(report.class, AdapterClass::RestrictedClone);
        assert_eq!(report.latency_ms, None);
        assert!(report.identity.contains("bilinmiyor"));
        assert!(!report.supports_multi_frame);
        assert!(!report.supports_ms_can_stp53);
        assert!(!report.supports_29bit);
        assert!(!report.vehicle_verified);
        assert!(report.warnings.iter().any(|w| w.contains("ATI")));
        assert!(report.warnings.iter().any(|w| w.contains("kimliği okunamadı")));
    }

    #[test]
    fn default_clock_probe_is_safe_with_mock_link() {
        let (mut link, _now) = full_stn_link(0);
        let report = probe_adapter_default_clock(&mut link);
        assert_eq!(report.class, AdapterClass::StnObdLink);
        assert!(report.latency_ms.is_some());
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn system_clock_is_monotonic() {
        let mut clock = SystemClock::default();
        let first = clock.now_ms();
        let second = clock.now_ms();
        assert!(second >= first);
    }

    struct MemoryStream {
        input: Vec<u8>,
        pos: usize,
        written: Vec<u8>,
    }

    impl MemoryStream {
        fn new(input: &[u8]) -> Self {
            MemoryStream {
                input: input.to_vec(),
                pos: 0,
                written: Vec::new(),
            }
        }
    }

    impl Read for MemoryStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let remaining = &self.input[self.pos..];
            if remaining.is_empty() {
                return Ok(0);
            }
            let n = remaining.len().min(buf.len());
            buf[..n].copy_from_slice(&remaining[..n]);
            self.pos += n;
            Ok(n)
        }
    }

    impl Write for MemoryStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct TimeoutStream;

    impl Read for TimeoutStream {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "mock timeout",
            ))
        }
    }

    impl Write for TimeoutStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn stream_probe_link_reads_prompt_writes_cr_and_strips_echo() {
        let mut link = StreamProbeLink::new(MemoryStream::new(b"ELM327 v1.5\r>"));
        let reply = link.command("ATI").unwrap();
        assert_eq!(reply.trim(), "ELM327 v1.5");
        assert_eq!(link.into_inner().written, b"ATI\r");

        let mut link = StreamProbeLink::new(MemoryStream::new(b"ATI\rELM327 v1.5\r\r>"));
        let reply = link.command("ATI").unwrap();
        assert_eq!(reply.trim(), "ELM327 v1.5");
    }

    #[test]
    fn stream_probe_link_maps_eof_and_timeout_errors() {
        let mut link = StreamProbeLink::new(MemoryStream::new(b""));
        assert_eq!(
            link.command("ATI"),
            Err(ProbeError::Io("ELM/STN bağlantısı kapandı".into()))
        );
        let mut link = StreamProbeLink::new(TimeoutStream);
        assert_eq!(link.command("STI"), Err(ProbeError::Timeout));
        assert_eq!(
            ProbeError::Timeout.to_string(),
            "probe timeout"
        );
        assert!(ProbeError::Io("x".into()).to_string().contains("x"));
    }

    // ----- SGW / SFD gate detection ---------------------------------------

    fn fca_gate_results() -> GateProbeResults {
        GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, b'V']),
            extended_session: ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33,
            },
            security_access: ProbeOutcome::Negative {
                service: 0x27,
                nrc: 0x33,
            },
            clear_dtcs: ProbeOutcome::Timeout,
            routine: ProbeOutcome::Negative {
                service: 0x31,
                nrc: 0x33,
            },
            write_did: ProbeOutcome::NotRun,
        }
    }

    #[test]
    fn probe_outcome_helpers_and_nrc_labels() {
        assert_eq!(
            ProbeOutcome::from_payload(&[0x7F, 0x22, 0x31]),
            ProbeOutcome::Negative {
                service: 0x22,
                nrc: 0x31
            }
        );
        assert_eq!(
            ProbeOutcome::from_payload(&[0x62, 0xF1, 0x90]),
            ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90])
        );
        assert!(matches!(
            ProbeOutcome::from_payload(&[]),
            ProbeOutcome::Error(_)
        ));
        assert!(matches!(
            ProbeOutcome::from_payload(&[0x7F, 0x22]),
            ProbeOutcome::Error(_)
        ));
        assert_eq!(ProbeOutcome::default(), ProbeOutcome::NotRun);
        assert!(ProbeOutcome::Positive(vec![0x62]).is_positive());
        assert!(ProbeOutcome::Negative {
            service: 0x10,
            nrc: 0x33
        }
        .is_gate_denial());
        assert!(ProbeOutcome::Negative {
            service: 0x10,
            nrc: 0x7F
        }
        .is_gate_denial());
        assert!(ProbeOutcome::Timeout.is_gate_denial());
        assert!(!ProbeOutcome::Negative {
            service: 0x22,
            nrc: 0x31
        }
        .is_gate_denial());
        assert!(!ProbeOutcome::NotRun.is_gate_denial());
        assert!(!ProbeOutcome::Error("x".into()).is_gate_denial());
        let denied = ProbeOutcome::Negative {
            service: 0x31,
            nrc: 0x33,
        }
        .describe_tr();
        assert!(denied.contains("NRC 0x33"));
        assert!(denied.contains("securityAccessDenied"));
        let session = ProbeOutcome::Negative {
            service: 0x10,
            nrc: 0x7F,
        }
        .describe_tr();
        assert!(session.contains("serviceNotSupportedInActiveSession"));
        assert!(ProbeOutcome::Timeout
            .describe_tr()
            .contains("zaman aşımı"));
        assert!(ProbeOutcome::NotRun.describe_tr().contains("çalıştırılmadı"));
        assert!(ProbeOutcome::Error("boom".into())
            .describe_tr()
            .contains("boom"));
        assert!(ProbeOutcome::Positive(vec![1, 2, 3])
            .describe_tr()
            .contains("3 bayt"));
    }

    #[test]
    fn detects_fca_sgw_and_advises_12_plus_8_with_colored_cables() {
        let results = fca_gate_results();
        for brand in ["fiat", "alfa romeo", "jeep", "stellantis", "FIAT"] {
            let report = detect_security_gate(brand, &results);
            assert_eq!(report.gate, SecurityGate::FcaSgw, "brand {brand}");
            assert!(report.advice_tr.contains("12+8"));
            assert!(report.advice_tr.contains("A1"));
            assert!(report.advice_tr.contains("A2"));
            assert!(report.advice_tr.contains("A3"));
            assert!(report.advice_tr.contains("SGW"));
            assert!(report.advice_tr.contains("salt-okunur"));
            assert!(report.advice_tr.contains("vehicle_verified: false"));
            assert!(!report.vehicle_verified);
            assert!(report
                .evidence
                .iter()
                .any(|e| e.contains("0x22") && e.contains("olumlu")));
            assert!(report
                .evidence
                .iter()
                .any(|e| e.contains("NRC 0x33") && e.contains("securityAccessDenied")));
            assert!(report
                .evidence
                .iter()
                .any(|e| e.contains("zaman aşımı")));
        }
    }

    #[test]
    fn detects_renault_sgw_with_nrc_and_silence() {
        let results = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, 0x41]),
            extended_session: ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x7F,
            },
            security_access: ProbeOutcome::Timeout,
            clear_dtcs: ProbeOutcome::Negative {
                service: 0x14,
                nrc: 0x33,
            },
            routine: ProbeOutcome::Negative {
                service: 0x31,
                nrc: 0x7F,
            },
            write_did: ProbeOutcome::NotRun,
        };
        for brand in ["renault", "dacia", "RENAULT"] {
            let report = detect_security_gate(brand, &results);
            assert_eq!(report.gate, SecurityGate::RenaultSgw, "brand {brand}");
            assert!(report.advice_tr.contains("16+32"));
            assert!(report.advice_tr.contains("SGW"));
            assert!(report.advice_tr.contains("salt-okunur"));
            assert!(report.advice_tr.contains("vehicle_verified: false"));
            assert!(!report.vehicle_verified);
            assert!(report
                .evidence
                .iter()
                .any(|e| e.contains("NRC 0x7F") && e.contains("serviceNotSupportedInActiveSession")));
            assert!(report.evidence.iter().any(|e| e.contains("zaman aşımı")));
        }
    }

    #[test]
    fn detects_vag_sfd_read_ok_but_write_and_routine_blocked() {
        let results = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, 0x42]),
            extended_session: ProbeOutcome::Positive(vec![0x50, 0x03]),
            security_access: ProbeOutcome::Positive(vec![0x67, 0x01, 0xAA, 0xBB]),
            clear_dtcs: ProbeOutcome::Positive(vec![0x54]),
            routine: ProbeOutcome::Negative {
                service: 0x31,
                nrc: 0x33,
            },
            write_did: ProbeOutcome::Negative {
                service: 0x2E,
                nrc: 0x33,
            },
        };
        for brand in ["vw", "volkswagen", "audi", "skoda", "seat", "cupra", "porsche"] {
            let report = detect_security_gate(brand, &results);
            assert_eq!(report.gate, SecurityGate::VagSfd, "brand {brand}");
            assert!(report.advice_tr.contains("SFD"));
            assert!(report.advice_tr.contains("ODIS"));
            assert!(report.advice_tr.contains("salt-okunur"));
            assert!(report.advice_tr.contains("yetkisiz yazma"));
            assert!(report.advice_tr.contains("vehicle_verified: false"));
            assert!(!report.vehicle_verified);
            assert!(report.evidence.iter().any(|e| e.contains("0x2E")));
        }
    }

    #[test]
    fn detects_vag_sfd_from_routine_only_failure() {
        let results = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90]),
            extended_session: ProbeOutcome::Positive(vec![0x50, 0x03]),
            security_access: ProbeOutcome::Positive(vec![0x67, 0x01, 0x00]),
            clear_dtcs: ProbeOutcome::Positive(vec![0x54]),
            routine: ProbeOutcome::Negative {
                service: 0x31,
                nrc: 0x33,
            },
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("bmw", &results);
        // Non-VAG brand with only a routine denial is not labelled SFD.
        assert_eq!(report.gate, SecurityGate::Unknown);
        assert!(!report.vehicle_verified);

        let report = detect_security_gate("vw", &results);
        assert_eq!(report.gate, SecurityGate::VagSfd);
        assert!(report.advice_tr.contains("ODIS"));
    }

    #[test]
    fn no_gate_when_read_and_protected_services_are_fine_or_not_run() {
        let all_good = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90]),
            extended_session: ProbeOutcome::Positive(vec![0x50, 0x03]),
            security_access: ProbeOutcome::Negative {
                service: 0x27,
                nrc: 0x12,
            },
            clear_dtcs: ProbeOutcome::Positive(vec![0x54]),
            routine: ProbeOutcome::Positive(vec![0x71, 0x01]),
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("toyota", &all_good);
        assert_eq!(report.gate, SecurityGate::None);
        assert!(report.advice_tr.contains("Belirgin"));
        assert!(report.advice_tr.contains("salt-okunur"));
        assert!(report.advice_tr.contains("vehicle_verified: false"));
        assert!(!report.vehicle_verified);
        assert!(report
            .evidence
            .iter()
            .any(|e| e.contains("subFunctionNotSupported")));

        let not_run = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90]),
            ..Default::default()
        };
        let report = detect_security_gate("fiat", &not_run);
        assert_eq!(report.gate, SecurityGate::None);
        assert!(report
            .evidence
            .iter()
            .any(|e| e.contains("0x10 0x03") && e.contains("çalıştırılmadı")));
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn unknown_gate_for_unprofiled_brand_and_single_ambiguous_denial() {
        let repeated = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90]),
            extended_session: ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33,
            },
            security_access: ProbeOutcome::Negative {
                service: 0x27,
                nrc: 0x7F,
            },
            clear_dtcs: ProbeOutcome::Timeout,
            routine: ProbeOutcome::NotRun,
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("toyota", &repeated);
        assert_eq!(report.gate, SecurityGate::Unknown);
        assert!(report.advice_tr.contains("marka profiliyle"));
        assert!(report.advice_tr.contains("salt-okunur"));
        assert!(report.advice_tr.contains("vehicle_verified: false"));
        assert!(!report.vehicle_verified);
        assert!(report
            .evidence
            .iter()
            .any(|e| e.contains("Marka profili")));

        let single = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90]),
            extended_session: ProbeOutcome::Positive(vec![0x50, 0x03]),
            security_access: ProbeOutcome::Negative {
                service: 0x27,
                nrc: 0x33,
            },
            clear_dtcs: ProbeOutcome::NotRun,
            routine: ProbeOutcome::NotRun,
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("fiat", &single);
        assert_eq!(report.gate, SecurityGate::Unknown);
        assert!(report
            .evidence
            .iter()
            .any(|e| e.contains("Tek korumalı servis")));
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn failed_or_unrun_read_did_returns_unknown_with_guidance() {
        let read_failed = GateProbeResults {
            read_did: ProbeOutcome::Negative {
                service: 0x22,
                nrc: 0x31,
            },
            extended_session: ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33,
            },
            security_access: ProbeOutcome::Negative {
                service: 0x27,
                nrc: 0x33,
            },
            clear_dtcs: ProbeOutcome::Timeout,
            routine: ProbeOutcome::Timeout,
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("fiat", &read_failed);
        assert_eq!(report.gate, SecurityGate::Unknown);
        assert!(report.advice_tr.contains("0x22"));
        assert!(report.advice_tr.contains("vehicle_verified: false"));
        assert!(report
            .evidence
            .iter()
            .any(|e| e.contains("SGW/SFD ayrımı yapılamadı")));
        assert!(!report.vehicle_verified);

        let default_report = detect_security_gate("renault", &GateProbeResults::default());
        assert_eq!(default_report.gate, SecurityGate::Unknown);
        assert!(default_report.advice_tr.contains("0x22"));
        assert!(default_report
            .evidence
            .iter()
            .any(|e| e.contains("çalıştırılmadı")));
        assert!(!default_report.vehicle_verified);
    }

    struct ScriptedGateTransport {
        sent_sids: Vec<u8>,
        queue: VecDeque<Frame>,
        respond: HashMap<u8, Option<Vec<u8>>>,
    }

    impl ScriptedGateTransport {
        fn new(responses: Vec<(u8, Option<Vec<u8>>)>) -> Self {
            ScriptedGateTransport {
                sent_sids: Vec::new(),
                queue: VecDeque::new(),
                respond: responses.into_iter().collect(),
            }
        }
    }

    impl Transport for ScriptedGateTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            let sid = frame.data.get(1).copied().unwrap_or(0);
            self.sent_sids.push(sid);
            if let Some(Some(payload)) = self.respond.get(&sid) {
                if let Ok(encoded) = crate::isotp::encode_frames(payload) {
                    for f in encoded {
                        self.queue.push_back(Frame::for_id(0x7E8, f));
                    }
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn probe_gate_uds_collects_mock_transport_outcomes_and_detects_fca_sgw() {
        let mut transport = ScriptedGateTransport::new(vec![
            (0x22, Some(vec![0x62, 0xF1, 0x90, 0x41, 0x42])),
            (0x10, Some(vec![0x7F, 0x10, 0x33])),
            (0x27, None),
            (0x14, Some(vec![0x7F, 0x14, 0x33])),
            (0x31, Some(vec![0x7F, 0x31, 0x33])),
        ]);
        let results = probe_gate_uds(
            &mut transport,
            SafetyMode::Simulation,
            0x7E0,
            0xF190,
            0x0203,
        );
        assert_eq!(
            results.read_did,
            ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, 0x41, 0x42])
        );
        assert_eq!(
            results.extended_session,
            ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33
            }
        );
        assert_eq!(results.security_access, ProbeOutcome::Timeout);
        assert_eq!(
            results.clear_dtcs,
            ProbeOutcome::Negative {
                service: 0x14,
                nrc: 0x33
            }
        );
        assert_eq!(
            results.routine,
            ProbeOutcome::Negative {
                service: 0x31,
                nrc: 0x33
            }
        );
        assert_eq!(results.write_did, ProbeOutcome::NotRun);
        assert_eq!(transport.sent_sids, vec![0x22, 0x10, 0x27, 0x14, 0x31]);
        assert!(!transport.sent_sids.contains(&0x2E));

        let report = detect_security_gate("fiat", &results);
        assert_eq!(report.gate, SecurityGate::FcaSgw);
        assert!(report.advice_tr.contains("12+8"));
        assert!(report.advice_tr.contains("A1"));
        assert!(!report.vehicle_verified);
    }

    #[test]
    fn probe_gate_uds_real_read_only_sends_read_did_and_extended_session_only() {
        let mut transport = ScriptedGateTransport::new(vec![
            (0x22, Some(vec![0x62, 0xF1, 0x90, 0x41])),
            (0x10, Some(vec![0x7F, 0x10, 0x33])),
            (0x27, Some(vec![0x7F, 0x27, 0x33])),
            (0x14, Some(vec![0x7F, 0x14, 0x33])),
            (0x31, Some(vec![0x7F, 0x31, 0x33])),
        ]);
        let results = probe_gate_uds(
            &mut transport,
            SafetyMode::RealReadOnly,
            0x7E0,
            0xF190,
            0x0203,
        );
        // 0x10 0x03 is a harmless reading session and is now probed; all
        // write/control services stay blocked before the transport.
        assert_eq!(transport.sent_sids, vec![0x22, 0x10]);
        assert!(results.read_did.is_positive());
        assert_eq!(
            results.extended_session,
            ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33
            }
        );
        assert_eq!(results.security_access, ProbeOutcome::NotRun);
        assert_eq!(results.clear_dtcs, ProbeOutcome::NotRun);
        assert_eq!(results.routine, ProbeOutcome::NotRun);
        assert_eq!(results.write_did, ProbeOutcome::NotRun);
        let report = detect_security_gate("fiat", &results);
        assert_eq!(report.gate, SecurityGate::FcaSgw);
        assert!(!report.vehicle_verified);
    }

    /// Fault-injecting read-only transport: positive 0x22 F190 while the
    /// extended session / DTC read returns NRC or silence as configured.
    /// Records every single-frame UDS payload sent by the client.
    struct ReadOnlyFaultTransport {
        sent_payloads: Vec<Vec<u8>>,
        queue: VecDeque<Frame>,
        extended_denial: Option<u8>,
        dtc_denial: Option<u8>,
    }

    impl ReadOnlyFaultTransport {
        fn new(extended_denial: Option<u8>, dtc_denial: Option<u8>) -> Self {
            ReadOnlyFaultTransport {
                sent_payloads: Vec::new(),
                queue: VecDeque::new(),
                extended_denial,
                dtc_denial,
            }
        }
    }

    impl Transport for ReadOnlyFaultTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            if frame.data.first().is_some_and(|b| b >> 4 == 0) {
                let len = (frame.data[0] & 0x0F) as usize;
                let payload = frame
                    .data
                    .get(1..1 + len)
                    .map(<[u8]>::to_vec)
                    .unwrap_or_default();
                self.sent_payloads.push(payload.clone());
                let sid = payload.first().copied().unwrap_or(0);
                let response: Option<Vec<u8>> = match sid {
                    0x22 => Some(vec![0x62, 0xF1, 0x90, b'T', b'E', b'S', b'T']),
                    0x10 => {
                        let sub = payload.get(1).copied().unwrap_or(0);
                        match sub {
                            0x01 => Some(vec![0x50, 0x01]),
                            0x03 => match self.extended_denial {
                                Some(0) => None,
                                Some(nrc) => Some(vec![0x7F, 0x10, nrc]),
                                None => Some(vec![0x50, 0x03]),
                            },
                            _ => Some(vec![0x7F, 0x10, 0x12]),
                        }
                    }
                    0x19 => match self.dtc_denial {
                        Some(0) => None,
                        Some(nrc) => Some(vec![0x7F, 0x19, nrc]),
                        None => Some(vec![0x59, 0x02, 0xFF]),
                    },
                    0x3E => Some(vec![0x7E, 0x00]),
                    other => Some(vec![0x7F, other, 0x11]),
                };
                if let Some(resp) = response {
                    if let Ok(encoded) = crate::isotp::encode_frames(&resp) {
                        for frame in encoded {
                            self.queue.push_back(Frame::for_id(0x7E8, frame));
                        }
                    }
                }
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    fn assert_only_readonly_services_sent(transport: &ReadOnlyFaultTransport) {
        assert!(!transport.sent_payloads.is_empty());
        for payload in &transport.sent_payloads {
            let sid = *payload.first().expect("non-empty payload");
            assert!(
                matches!(sid, 0x22 | 0x10 | 0x19 | 0x3E),
                "forbidden service 0x{sid:02X} sent: {payload:02X?}"
            );
            if sid == 0x10 {
                let sub = payload.get(1).copied().unwrap_or(0);
                assert!(
                    matches!(sub, 0x01 | 0x03),
                    "forbidden session subfunction 0x{sub:02X} sent"
                );
            }
        }
        for forbidden in [0x27u8, 0x14, 0x31, 0x2E] {
            assert!(
                transport.sent_payloads.iter().all(|p| p.first() != Some(&forbidden)),
                "forbidden service 0x{forbidden:02X} was sent"
            );
        }
    }

    #[test]
    fn probe_gate_readonly_classifies_fca_renault_vag_without_write_services() {
        type GateCase = (
            &'static str,
            Option<u8>,
            Option<u8>,
            SecurityGate,
            &'static str,
        );
        let cases: [GateCase; 6] = [
            ("fiat", Some(0x33), Some(0x7F), SecurityGate::FcaSgw, "12+8"),
            ("alfa", Some(0), Some(0x33), SecurityGate::FcaSgw, "12+8"),
            (
                "renault",
                Some(0x7F),
                Some(0x33),
                SecurityGate::RenaultSgw,
                "16+32",
            ),
            ("dacia", Some(0), Some(0), SecurityGate::RenaultSgw, "16+32"),
            ("vag", Some(0x33), Some(0x33), SecurityGate::VagSfd, "SFD"),
            ("vw", None, Some(0x7F), SecurityGate::VagSfd, "SFD"),
        ];
        for (brand, extended_denial, dtc_denial, expected_gate, wire) in cases {
            let mut transport = ReadOnlyFaultTransport::new(extended_denial, dtc_denial);
            let results =
                probe_gate_readonly(&mut transport, SafetyMode::RealReadOnly, 0x7E0, 0xF190);
            assert_only_readonly_services_sent(&transport);
            assert!(results.read_did.is_positive(), "{brand}");
            assert_eq!(results.write_did, ProbeOutcome::NotRun);
            if extended_denial.is_some() {
                assert_eq!(results.security_access, ProbeOutcome::NotRun);
                assert_eq!(results.clear_dtcs, ProbeOutcome::NotRun);
                assert_eq!(results.routine, ProbeOutcome::NotRun);
            } else {
                // Extended session succeeded; the read-only 0x19 gate denial
                // is mapped onto protected slots purely for classification.
                assert!(results.clear_dtcs.is_gate_denial());
                assert!(results.routine.is_gate_denial());
                assert_eq!(results.security_access, ProbeOutcome::NotRun);
            }

            let report = detect_security_gate(brand, &results);
            assert_eq!(report.gate, expected_gate, "{brand}");
            assert!(report.advice_tr.contains(wire), "{brand}: {}", report.advice_tr);
            assert!(report.advice_tr.contains("salt-okunur"));
            assert!(report.advice_tr.contains("vehicle_verified: false"));
            assert!(!report.vehicle_verified);
        }
    }

    #[test]
    fn probe_gate_readonly_simulator_reports_none_and_detect_readonly_evidence() {
        for brand_id in ["fiat", "renault", "vag"] {
            let profile = crate::brands::by_id(brand_id).unwrap();
            let mut sim = crate::sim::MockTransport::new(profile);
            let results =
                probe_gate_readonly(&mut sim, SafetyMode::RealReadOnly, 0x7E0, 0xF190);
            let report = detect_security_gate(brand_id, &results);
            assert_eq!(report.gate, SecurityGate::None, "{brand_id}");
            assert!(report.advice_tr.contains("Belirgin"));
            assert!(!report.vehicle_verified);
        }

        let observations = vec![ReadOnlyGateObservations {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, b'T']),
            default_session: ProbeOutcome::Positive(vec![0x50, 0x01]),
            extended_session: ProbeOutcome::Positive(vec![0x50, 0x03]),
            read_dtcs: ProbeOutcome::Negative {
                service: 0x19,
                nrc: 0x33,
            },
        }];
        let results = gate_probe_results_from_readonly(&observations);
        assert_eq!(results.security_access, ProbeOutcome::NotRun);
        assert_eq!(results.write_did, ProbeOutcome::NotRun);
        assert!(results.clear_dtcs.is_gate_denial());
        let report = detect_security_gate_readonly("fiat", &observations);
        assert_eq!(report.gate, SecurityGate::FcaSgw);
        assert!(report.advice_tr.contains("12+8"));
        assert!(!report.vehicle_verified);
        assert!(report
            .evidence
            .iter()
            .any(|line| line.contains("0x19 0x02") && line.contains("NRC 0x33")));
        assert!(report
            .evidence
            .iter()
            .any(|line| line.contains("gönderilmedi")));
        assert!(!report
            .evidence
            .iter()
            .any(|line| line.starts_with("0x27 güvenlik erişimi")));

        let unknown = detect_security_gate_readonly(
            "toyota",
            &[ReadOnlyGateObservations {
                read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, b'T']),
                default_session: ProbeOutcome::Positive(vec![0x50, 0x01]),
                extended_session: ProbeOutcome::Negative {
                    service: 0x10,
                    nrc: 0x33,
                },
                read_dtcs: ProbeOutcome::Timeout,
            }],
        );
        assert_eq!(unknown.gate, SecurityGate::Unknown);
        assert!(unknown
            .evidence
            .iter()
            .any(|line| line.contains("Marka profili")));
        assert!(!unknown.vehicle_verified);
    }

    // ----- cable guide ----------------------------------------------------

    fn guide_text(guide: &CableGuide) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(guide.interfaces.iter().map(|s| (*s).to_string()));
        parts.extend(guide.cables.iter().map(|s| (*s).to_string()));
        parts.extend(guide.steps_tr.iter().map(|s| (*s).to_string()));
        parts.extend(guide.warnings_tr.iter().map(|s| (*s).to_string()));
        parts.push(guide.summary_tr.clone());
        parts.join("\n")
    }

    #[test]
    fn fiat_colored_cables_for_body_abs_and_airbag() {
        for (brand, module) in [
            ("fiat", "body computer"),
            ("fiat", "instrument cluster"),
            ("fiat", "B-CAN gövde"),
            ("stellantis", "gövde"),
            ("alfa", "proxy"),
            ("jeep", "gösterge paneli"),
        ] {
            let guide = cable_guide(brand, module, None);
            assert!(
                guide
                    .cables
                    .iter()
                    .any(|c| c.contains("A3") && c.contains("Sarı")),
                "{brand}/{module} cables: {:?}",
                guide.cables
            );
            assert!(!guide.cables.iter().any(|c| c.contains("A1")));
            assert!(!guide.cables.iter().any(|c| c.contains("A2")));
            assert!(!guide.vehicle_verified);
            assert!(guide
                .interfaces
                .iter()
                .any(|i| i.contains("OBDLink EX") && i.contains("vLinker FS")));
            assert!(guide.steps_tr.iter().any(|s| s.contains("A3")));
        }

        for (brand, module) in [
            ("fiat", "ABS"),
            ("fiat", "ESP"),
            ("fiat", "direksiyon"),
            ("alfa", "steering"),
            ("fiat", "EPS"),
        ] {
            let guide = cable_guide(brand, module, None);
            assert!(
                guide
                    .cables
                    .iter()
                    .any(|c| c.contains("A1") && c.contains("Yeşil")),
                "{brand}/{module} cables: {:?}",
                guide.cables
            );
            assert!(!guide.cables.iter().any(|c| c.contains("A2")));
            assert!(!guide.cables.iter().any(|c| c.contains("A3")));
            assert!(!guide.vehicle_verified);
        }

        for (brand, module) in [
            ("fiat", "airbag"),
            ("fiat", "hava yastığı"),
            ("jeep", "SRS"),
            ("alfa", "Airbag"),
        ] {
            let guide = cable_guide(brand, module, None);
            assert!(
                guide
                    .cables
                    .iter()
                    .any(|c| c.contains("A2") && c.contains("Kırmızı")),
                "{brand}/{module} cables: {:?}",
                guide.cables
            );
            assert!(!guide.cables.iter().any(|c| c.contains("A1")));
            assert!(!guide.cables.iter().any(|c| c.contains("A3")));
            assert!(!guide.vehicle_verified);
        }
    }

    #[test]
    fn fiat_sgw_gate_adds_12_plus_8_bypass_and_keeps_read_only_advice() {
        let guide = cable_guide("fiat", "body computer", Some(SecurityGate::FcaSgw));
        assert!(guide
            .cables
            .iter()
            .any(|c| c.contains("A3") && c.contains("Sarı")));
        assert!(guide.cables.iter().any(|c| c.contains("12+8")));
        assert!(guide.steps_tr.iter().any(|s| s.contains("12+8")));
        assert!(guide.warnings_tr.iter().any(|w| w.contains("SGW")));
        assert!(guide.warnings_tr.iter().any(|w| w.contains("salt-okunur")));
        assert!(!guide.vehicle_verified);
        assert!(guide.summary_tr.contains("için öneri"));

        let abs_guide = cable_guide("fiat", "ABS", Some(SecurityGate::FcaSgw));
        assert!(abs_guide
            .cables
            .iter()
            .any(|c| c.contains("A1") && c.contains("Yeşil")));
        assert!(abs_guide.cables.iter().any(|c| c.contains("12+8")));

        let airbag_guide = cable_guide("alfa", "airbag", Some(SecurityGate::FcaSgw));
        assert!(airbag_guide
            .cables
            .iter()
            .any(|c| c.contains("A2") && c.contains("Kırmızı")));
        assert!(airbag_guide.cables.iter().any(|c| c.contains("12+8")));

        let by_module = cable_guide("stellantis", "2018+ body", None);
        assert!(by_module.cables.iter().any(|c| c.contains("12+8")));
        assert!(by_module
            .cables
            .iter()
            .any(|c| c.contains("A3") && c.contains("Sarı")));

        let engine = cable_guide("fiat", "engine", None);
        assert!(engine.cables.is_empty());
        assert!(engine.warnings_tr.iter().any(|w| w.contains("SGW")));
        assert!(guide_text(&engine).contains("12+8"));
        assert!(guide_text(&engine).contains("OBDLink EX"));
    }

    #[test]
    fn renault_sgw_uses_16_plus_32_adapter() {
        let guide = cable_guide("renault", "body", Some(SecurityGate::RenaultSgw));
        assert!(guide.cables.iter().any(|c| c.contains("16+32")));
        assert!(guide.steps_tr.iter().any(|s| s.contains("16+32")));
        assert!(guide.warnings_tr.iter().any(|w| w.contains("SGW")));
        assert!(guide.warnings_tr.iter().any(|w| w.contains("salt-okunur")));
        assert!(!guide.vehicle_verified);
        assert!(!guide_text(&guide).contains("12+8"));

        let dacia = cable_guide("dacia", "abs", None);
        assert!(!dacia.cables.iter().any(|c| c.contains("16+32")));
        assert!(dacia
            .warnings_tr
            .iter()
            .any(|w| w.contains("16+32") && w.contains("SGW")));
        assert!(dacia.interfaces.iter().any(|i| i.contains("OBDLink EX")));
        assert!(!dacia.vehicle_verified);

        let by_module = cable_guide("renault", "SGW modülü", None);
        assert!(by_module.cables.iter().any(|c| c.contains("16+32")));
    }

    #[test]
    fn bmw_f_g_series_uses_enet_and_e_series_warns() {
        for (brand, module) in [
            ("bmw", "F30 FEM"),
            ("BMW", "G20 BDC"),
            ("mini", "F56"),
            ("bmw", "F/G serisi"),
        ] {
            let guide = cable_guide(brand, module, None);
            assert!(
                guide.cables.iter().any(|c| c.contains("ENET")),
                "{brand}/{module}: {:?}",
                guide.cables
            );
            assert!(guide.interfaces.iter().any(|i| i.contains("ENET")));
            assert!(guide.warnings_tr.iter().any(|w| w.contains("F/G")));
            assert!(guide.steps_tr.iter().any(|s| s.contains("RJ45")));
            assert!(!guide.vehicle_verified);
        }

        let old = cable_guide("bmw", "E90", None);
        assert!(!old.cables.iter().any(|c| c.contains("ENET")));
        assert!(old
            .warnings_tr
            .iter()
            .any(|w| w.contains("E serisi") && w.contains("ENET")));
        assert!(old.interfaces.iter().any(|i| i.contains("OBDLink EX")));
        assert!(!old.vehicle_verified);
    }

    #[test]
    fn old_vag_uses_ftdi_kkl_and_modern_vag_mentions_sfd() {
        for (brand, module) in [
            ("vw", "Golf 4 KWP1281"),
            ("audi", "A3 8L 2001"),
            ("skoda", "K-Line"),
            ("seat", "eski kombi"),
            ("vag", "KKL 409.1"),
        ] {
            let guide = cable_guide(brand, module, None);
            let text = guide_text(&guide);
            assert!(
                guide
                    .cables
                    .iter()
                    .any(|c| c.contains("FTKKL") && c.contains("FT232RL") && c.contains("409.1")),
                "{brand}/{module}: {:?}",
                guide.cables
            );
            assert!(text.contains("FTDI"));
            assert!(text.contains("CH340"));
            assert!(text.contains("KWP1281"));
            assert!(!text.contains("ENET"));
            assert!(!guide.vehicle_verified);
        }

        let modern = cable_guide("vw", "Golf 8", None);
        let text = guide_text(&modern);
        assert!(modern
            .interfaces
            .iter()
            .any(|i| i.contains("OBDLink EX") && i.contains("vLinker FS")));
        assert!(text.contains("SFD"));
        assert!(!text.contains("FTDI"));
        assert!(!text.contains("FTKKL"));
        assert!(!modern.vehicle_verified);

        let sfd = cable_guide("audi", "MQB Evo", Some(SecurityGate::VagSfd));
        assert!(sfd
            .warnings_tr
            .iter()
            .any(|w| w.contains("SFD") && w.contains("ODIS")));
        assert!(sfd
            .warnings_tr
            .iter()
            .any(|w| w.contains("salt-okunur")));
        assert!(sfd.steps_tr.iter().any(|s| s.contains("SFD")));
        assert!(!guide_text(&sfd).contains("FTDI"));
        assert!(!sfd.vehicle_verified);

        let by_module = cable_guide("vw", "SFD korumalı modül", None);
        assert!(by_module
            .warnings_tr
            .iter()
            .any(|w| w.contains("SFD") && w.contains("ODIS")));
    }

    #[test]
    fn ford_ms_can_requires_stp53_capable_stn_adapter() {
        for module in ["BCM (MS-CAN)", "IPC", "APIM", "HVAC", "instrument cluster"] {
            let guide = cable_guide("ford", module, None);
            assert!(
                guide
                    .cables
                    .iter()
                    .any(|c| c.contains("STP53") && c.contains("MS-CAN")),
                "module {module}: {:?}",
                guide.cables
            );
            assert!(guide.steps_tr.iter().any(|s| s.contains("STP53")));
            assert!(guide.interfaces.iter().any(|i| i.contains("OBDLink EX")));
            assert!(!guide.vehicle_verified);
        }

        let engine = cable_guide("ford", "engine", None);
        assert!(engine.interfaces.iter().any(|i| i.contains("OBDLink EX")));
        assert!(engine.warnings_tr.iter().any(|w| w.contains("STP53")));
        assert!(engine.steps_tr.iter().any(|s| s.contains("HS-CAN")));
        assert!(engine.cables.is_empty());
        assert!(!engine.vehicle_verified);
    }

    #[test]
    fn standard_can_brands_use_obdlink_or_vlinker_and_mentions_socketcan() {
        for brand in ["toyota", "hyundai", "honda", "opel", "peugeot", "mercedes-benz", "TOYOTA"] {
            let guide = cable_guide(brand, "engine", None);
            let text = guide_text(&guide);
            assert!(
                guide
                    .interfaces
                    .iter()
                    .any(|i| i.contains("OBDLink EX") && i.contains("vLinker FS")),
                "{brand}: {:?}",
                guide.interfaces
            );
            assert!(text.contains("CANable 2.0 Pro"));
            assert!(text.contains("Y-splitter"));
            assert!(text.contains("SocketCAN"));
            assert!(guide.warnings_tr.iter().any(|w| w.contains("OBDLink EX")));
            assert!(guide.cables.is_empty());
            assert!(!guide.vehicle_verified);
        }

        let hyundai_abs = cable_guide("hyundai", "ABS", None);
        assert!(!hyundai_abs.cables.iter().any(|c| c.contains("A1")));
        assert!(guide_text(&hyundai_abs).contains("CANable 2.0 Pro"));
        assert!(!hyundai_abs.vehicle_verified);
    }

    #[test]
    fn unknown_brands_and_empty_inputs_never_panic() {
        let empty = cable_guide("", "", None);
        assert!(empty.warnings_tr.iter().any(|w| w.contains("tanınmadı")));
        assert!(empty.interfaces.iter().any(|i| i.contains("OBDLink EX")));
        assert!(empty.summary_tr.contains("için öneri"));
        assert!(empty.summary_tr.contains("bilinmeyen marka"));
        assert!(!empty.vehicle_verified);

        let unknown = cable_guide("bilinmeyen-marka", "modül", Some(SecurityGate::Unknown));
        assert!(guide_text(&unknown).contains("CANable 2.0 Pro"));
        assert!(guide_text(&unknown).contains("Y-splitter"));
        assert!(unknown.warnings_tr.iter().any(|w| w.contains("bilinmiyor")));
        assert!(!unknown.vehicle_verified);

        let garbage = cable_guide("???\n\t", "\u{0}garbage", Some(SecurityGate::FcaSgw));
        assert!(garbage.warnings_tr.iter().any(|w| w.contains("FCA")));
        assert!(!garbage.cables.iter().any(|c| c.contains("12+8")));
        assert!(!garbage.vehicle_verified);
    }

    #[test]
    fn mismatched_gate_and_brand_adds_warning_without_wrong_cable() {
        let fiat_renault = cable_guide("fiat", "body", Some(SecurityGate::RenaultSgw));
        assert!(fiat_renault
            .cables
            .iter()
            .any(|c| c.contains("A3") && c.contains("Sarı")));
        assert!(!fiat_renault.cables.iter().any(|c| c.contains("16+32")));
        assert!(fiat_renault
            .warnings_tr
            .iter()
            .any(|w| w.contains("16+32") && w.contains("uyuşmuyor")));

        let fiat_sfd = cable_guide("fiat", "body", Some(SecurityGate::VagSfd));
        assert!(!fiat_sfd.cables.iter().any(|c| c.contains("12+8")));
        assert!(fiat_sfd
            .warnings_tr
            .iter()
            .any(|w| w.contains("SFD") && w.contains("uyuşmuyor")));

        let toyota_fca = cable_guide("toyota", "engine", Some(SecurityGate::FcaSgw));
        assert!(!toyota_fca.cables.iter().any(|c| c.contains("12+8")));
        assert!(toyota_fca
            .warnings_tr
            .iter()
            .any(|w| w.contains("12+8") && w.contains("uyuşmuyor")));

        let bmw_sfd = cable_guide("bmw", "F30", Some(SecurityGate::VagSfd));
        assert!(bmw_sfd.cables.iter().any(|c| c.contains("ENET")));
        assert!(bmw_sfd
            .warnings_tr
            .iter()
            .any(|w| w.contains("SFD") && w.contains("uyuşmuyor")));
    }

    // ----- JSON helpers ---------------------------------------------------

    #[test]
    fn adapter_report_json_is_valid_and_keeps_vehicle_verified_false() {
        let report = classify_adapter(&stn_probe());
        let text = report.to_json_string();
        assert!(text.contains("\"vehicle_verified\":false"));
        assert!(!text.contains("\"vehicle_verified\":true"));
        let parsed = json::parse(&text).unwrap();
        assert_eq!(
            parsed.get("class").and_then(Json::as_str),
            Some("stn_obdlink")
        );
        assert_eq!(
            parsed.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            parsed.get("supports_ms_can_stp53"),
            Some(&Json::Bool(true))
        );
        assert_eq!(parsed.get("supports_29bit"), Some(&Json::Bool(true)));
        assert_eq!(
            parsed.get("supports_multi_frame"),
            Some(&Json::Bool(true))
        );
        assert_eq!(parsed.get("max_payload_hint").and_then(Json::as_u32), Some(4096));
        assert_eq!(
            parsed.get("recommended_baud").and_then(Json::as_u32),
            Some(115_200)
        );
        assert_eq!(parsed.get("latency_ms").and_then(Json::as_u32), Some(12));
        assert!(parsed
            .get("identity")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("STN2120")));
        assert!(parsed
            .get("label")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("STN")));
        assert!(parsed
            .get("trust_note")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("vehicle_verified: false")));
        assert!(parsed
            .get("warnings")
            .and_then(Json::as_array)
            .is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn security_gate_report_json_is_valid_and_keeps_vehicle_verified_false() {
        let report = detect_security_gate("fiat", &fca_gate_results());
        let text = report.to_json_string();
        assert!(text.contains("\"vehicle_verified\":false"));
        assert!(!text.contains("\"vehicle_verified\":true"));
        let parsed = json::parse(&text).unwrap();
        assert_eq!(parsed.get("gate").and_then(Json::as_str), Some("fca_sgw"));
        assert_eq!(parsed.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(parsed
            .get("label")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("FCA SGW")));
        assert!(parsed
            .get("advice_tr")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("12+8") && s.contains("A1") && s.contains("A3")));
        assert!(parsed
            .get("evidence")
            .and_then(Json::as_array)
            .is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn cable_guide_json_escapes_special_characters_and_keeps_false() {
        let brand = "fiat\"satır\\\n";
        let module = "body\t\"x\"";
        let guide = cable_guide(brand, module, Some(SecurityGate::FcaSgw));
        let text = guide.to_json_string();
        assert!(text.contains("\"vehicle_verified\":false"));
        let parsed = json::parse(&text).unwrap();
        assert_eq!(parsed.get("brand").and_then(Json::as_str), Some(brand));
        assert_eq!(
            parsed.get("ecu_or_module").and_then(Json::as_str),
            Some(module)
        );
        assert_eq!(
            parsed.get("gate").and_then(Json::as_str),
            Some("fca_sgw")
        );
        assert_eq!(parsed.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(parsed
            .get("summary_tr")
            .and_then(Json::as_str)
            .is_some_and(|s| s.contains("için öneri")));
        assert!(parsed
            .get("cables")
            .and_then(Json::as_array)
            .is_some_and(|a| a.iter().any(|v| v
                .as_str()
                .is_some_and(|s| s.contains("12+8")))));

        let no_gate = cable_guide("toyota", "engine", None);
        let parsed = json::parse(&no_gate.to_json_string()).unwrap();
        assert_eq!(parsed.get("gate"), Some(&Json::Null));
        assert_eq!(parsed.get("vehicle_verified"), Some(&Json::Bool(false)));
    }

    #[test]
    fn combined_doctor_report_json_contains_all_sections_and_false_flag() {
        let adapter = classify_adapter(&stn_probe());
        let gate = detect_security_gate("fiat", &fca_gate_results());
        let guide = cable_guide("fiat", "body", Some(SecurityGate::FcaSgw));
        let text = doctor_report_json(Some(&adapter), Some(&gate), Some(&guide));
        assert!(text.contains("\"vehicle_verified\":false"));
        assert!(!text.contains("\"vehicle_verified\":true"));
        let parsed = json::parse(&text).unwrap();
        for key in ["adapter", "security_gate", "cable_guide"] {
            let section = parsed.get(key).expect("section present");
            assert_eq!(
                section.get("vehicle_verified"),
                Some(&Json::Bool(false)),
                "section {key}"
            );
        }
        assert_eq!(
            parsed
                .get("adapter")
                .and_then(|v| v.get("class"))
                .and_then(Json::as_str),
            Some("stn_obdlink")
        );
        assert_eq!(
            parsed
                .get("security_gate")
                .and_then(|v| v.get("gate"))
                .and_then(Json::as_str),
            Some("fca_sgw")
        );

        let empty = doctor_report_json(None, None, None);
        let parsed = json::parse(&empty).unwrap();
        assert_eq!(parsed.get("adapter"), Some(&Json::Null));
        assert_eq!(parsed.get("security_gate"), Some(&Json::Null));
        assert_eq!(parsed.get("cable_guide"), Some(&Json::Null));
    }
}
