//! Brand-less automatic vehicle detection ("one-click Auto-VIN").
//!
//! Tries the common diagnostic links in order within a 3-second budget:
//!
//! 1. 11-bit CAN 500 kbps: OBD-II functional `0x7DF` Mode 09 PID 02 VIN,
//!    then UDS physical `0x7E0` DID `0xF190`;
//! 2. 29-bit CAN 500 kbps: OBD-II functional `0x18DB33F1` Mode 09 PID 02,
//!    then UDS physical `0x18DA10F1` (Fiat Egea/Doblo and other 29-bit
//!    Stellantis ECUs);
//! 3. 11-bit CAN 250 kbps (`0x7DF` / `0x7E0`);
//! 4. K-Line: ISO 9141-2 (`ATSP3`), KWP2000 5-baud (`ATSP4`) and KWP2000
//!    fast-init (`ATSP5`) via ELM327 Mode 09 PID 02.
//!
//! The transport adapter (`Elm327Transport`, SocketCAN, ...) reconfigures the
//! physical link in [`AutoTransport::prepare_auto_phase`]. The returned VIN
//! is decoded with ISO 3779; callers enrich it with the unified SQLite WMI
//! table (913 WMIs), the vPIC VDS rules (398,670 patterns) and the brand
//! pack ECU list. `vehicle_verified` is always `false`.

use crate::adapter_doctor::{cable_guide, SecurityGate, SecurityGateReport};
use crate::json::Json;
use crate::serial::{DiagnosticAdapterClass, SerialPortInfo};
use crate::transport::{Error, Result, Transport};
#[cfg(test)]
use crate::transport::Frame;
use crate::uds::UdsClient;
use crate::vin::{decode_vin, find_vin_in_bytes};
use std::time::{Duration, Instant};

/// Total nominal auto-detection budget across all phases.
pub const AUTO_VIN_BUDGET: Duration = Duration::from_secs(3);
/// OBD-II functional request id, 11-bit CAN.
pub const OBD_FUNCTIONAL_11: u32 = 0x7DF;
/// UDS physical request id, 11-bit CAN (generic engine ECU).
pub const UDS_PHYSICAL_11: u32 = 0x7E0;
/// OBD-II functional request id, 29-bit CAN (ISO 15765-4 normal fixed).
pub const OBD_FUNCTIONAL_29: u32 = 0x18DB33F1;
/// UDS physical request id, 29-bit CAN (tester 0xF1 -> ECU 0x10, Fiat Egea).
pub const UDS_PHYSICAL_29: u32 = 0x18DA10F1;

/// Link phase probed by [`auto_detect_vin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoPhase {
    Can11Bit500k,
    Can29Bit500k,
    Can11Bit250k,
    KLine,
}

impl AutoPhase {
    pub const ALL: [AutoPhase; 4] = [
        AutoPhase::Can11Bit500k,
        AutoPhase::Can29Bit500k,
        AutoPhase::Can11Bit250k,
        AutoPhase::KLine,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoPhase::Can11Bit500k => "11bit_500k",
            AutoPhase::Can29Bit500k => "29bit_500k",
            AutoPhase::Can11Bit250k => "11bit_250k",
            AutoPhase::KLine => "kline",
        }
    }

    pub fn protocol_description(self) -> &'static str {
        match self {
            AutoPhase::Can11Bit500k => "ISO 15765-4 CAN 11-bit 500 kbps",
            AutoPhase::Can29Bit500k => "ISO 15765-4 CAN 29-bit 500 kbps",
            AutoPhase::Can11Bit250k => "ISO 15765-4 CAN 11-bit 250 kbps",
            AutoPhase::KLine => "ISO 9141-2 / ISO 14230 K-Line",
        }
    }
}

/// Transport capability needed by automatic VIN detection.
pub trait AutoTransport: Transport {
    /// Configure the underlying link for `phase` (ELM `ATSP6`/`ATSP7`/
    /// `ATSP8`/K-Line protocols, etc.). Fixed transports can leave the
    /// default no-op implementation.
    fn prepare_auto_phase(&mut self, _phase: AutoPhase) -> Result<()> {
        Ok(())
    }

    /// Attempt the K-Line phase: try ISO 9141-2 (`ATSP3`), KWP2000 5-baud
    /// (`ATSP4`) and KWP2000 fast-init (`ATSP5`) with `0902`, restoring
    /// `ATH1` + `ATSP6` afterwards. The default reports that the transport
    /// has no K-Line support.
    fn probe_kline_vin(&mut self) -> Result<String> {
        Err(Error::Protocol(
            "K-Line VIN probe is not supported by this transport".into(),
        ))
    }
}

/// One probed method/phase in the auto-detection sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoAttempt {
    pub phase: &'static str,
    pub method: &'static str,
    pub request_id: Option<u32>,
    pub ok: bool,
    pub vin: Option<String>,
    pub error: Option<String>,
    pub elapsed_ms: u128,
}

impl AutoAttempt {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("phase".into(), Json::String(self.phase.to_string())),
            ("method".into(), Json::String(self.method.to_string())),
            (
                "request_id".into(),
                self.request_id
                    .map(|id| Json::String(format!("0x{id:X}")))
                    .unwrap_or(Json::Null),
            ),
            ("ok".into(), Json::Bool(self.ok)),
            (
                "vin".into(),
                self.vin.clone().map(Json::String).unwrap_or(Json::Null),
            ),
            (
                "error".into(),
                self.error.clone().map(Json::String).unwrap_or(Json::Null),
            ),
            (
                "elapsed_ms".into(),
                Json::Number(self.elapsed_ms as f64),
            ),
        ])
    }
}

/// Successful automatic detection result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoDetection {
    pub vin: String,
    pub phase: AutoPhase,
    pub method: &'static str,
    pub request_id: Option<u32>,
    pub attempts: Vec<AutoAttempt>,
    pub elapsed_ms: u128,
    pub vehicle_verified: bool,
}

impl AutoDetection {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("vin".into(), Json::String(self.vin.clone())),
            ("phase".into(), Json::String(self.phase.label().to_string())),
            ("protocol".into(), Json::String(self.phase.protocol_description().to_string())),
            ("method".into(), Json::String(self.method.to_string())),
            (
                "request_id".into(),
                self.request_id
                    .map(|id| Json::String(format!("0x{id:X}")))
                    .unwrap_or(Json::Null),
            ),
            (
                "elapsed_ms".into(),
                Json::Number(self.elapsed_ms as f64),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "attempts".into(),
                Json::Array(self.attempts.iter().map(AutoAttempt::to_json).collect()),
            ),
        ])
    }
}

/// Run the sequential 11-bit/29-bit/250k/K-Line VIN probe within `budget`.
pub fn auto_detect_vin<T: AutoTransport>(
    transport: &mut T,
    budget: Duration,
) -> Result<AutoDetection> {
    let overall = Instant::now();
    let mut attempts: Vec<AutoAttempt> = Vec::new();
    for phase in AutoPhase::ALL {
        if overall.elapsed() >= budget {
            attempts.push(AutoAttempt {
                phase: phase.label(),
                method: "skipped_budget",
                request_id: None,
                ok: false,
                vin: None,
                error: Some(format!(
                    "auto budget {} ms exhausted before phase",
                    budget.as_millis()
                )),
                elapsed_ms: overall.elapsed().as_millis(),
            });
            break;
        }
        if let Err(e) = transport.prepare_auto_phase(phase) {
            attempts.push(AutoAttempt {
                phase: phase.label(),
                method: "prepare",
                request_id: None,
                ok: false,
                vin: None,
                error: Some(e.to_string()),
                elapsed_ms: overall.elapsed().as_millis(),
            });
            continue;
        }
        if phase == AutoPhase::KLine {
            let started = Instant::now();
            let result = transport.probe_kline_vin();
            let elapsed_ms = started.elapsed().as_millis();
            match result.and_then(|vin| validate_and_decode(&vin).map(|i| i.vin)) {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "kline_obd_mode09",
                        request_id: None,
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "kline_obd_mode09",
                        request_id: None,
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "kline_obd_mode09",
                        request_id: None,
                        ok: false,
                        vin: None,
                        error: Some(e.to_string()),
                        elapsed_ms,
                    });
                    continue;
                }
            }
        }
        let (obd_id, uds_id) = match phase {
            AutoPhase::Can11Bit500k | AutoPhase::Can11Bit250k => {
                (OBD_FUNCTIONAL_11, UDS_PHYSICAL_11)
            }
            AutoPhase::Can29Bit500k => (OBD_FUNCTIONAL_29, UDS_PHYSICAL_29),
            AutoPhase::KLine => unreachable!(),
        };
        // 1) OBD-II Mode 09 PID 02 VIN.
        if overall.elapsed() < budget {
            let started = Instant::now();
            let result = probe_obd_mode09(transport, obd_id);
            let elapsed_ms = started.elapsed().as_millis();
            match result {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "obd_mode09_pid02",
                        request_id: Some(obd_id),
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "obd_mode09_pid02",
                        request_id: Some(obd_id),
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => attempts.push(AutoAttempt {
                    phase: phase.label(),
                    method: "obd_mode09_pid02",
                    request_id: Some(obd_id),
                    ok: false,
                    vin: None,
                    error: Some(e.to_string()),
                    elapsed_ms,
                }),
            }
        }
        // 2) UDS ReadDataByIdentifier DID 0xF190.
        if overall.elapsed() < budget {
            let started = Instant::now();
            let result = probe_uds_f190(transport, uds_id);
            let elapsed_ms = started.elapsed().as_millis();
            match result {
                Ok(vin) => {
                    attempts.push(AutoAttempt {
                        phase: phase.label(),
                        method: "uds_did_f190",
                        request_id: Some(uds_id),
                        ok: true,
                        vin: Some(vin.clone()),
                        error: None,
                        elapsed_ms,
                    });
                    return Ok(AutoDetection {
                        vin,
                        phase,
                        method: "uds_did_f190",
                        request_id: Some(uds_id),
                        attempts,
                        elapsed_ms: overall.elapsed().as_millis(),
                        vehicle_verified: false,
                    });
                }
                Err(e) => attempts.push(AutoAttempt {
                    phase: phase.label(),
                    method: "uds_did_f190",
                    request_id: Some(uds_id),
                    ok: false,
                    vin: None,
                    error: Some(e.to_string()),
                    elapsed_ms,
                }),
            }
        }
    }
    Err(Error::Protocol(format!(
        "auto: no readable VIN on 11-bit/29-bit 500k, 250k or K-Line within {} ms ({} attempts)",
        budget.as_millis(),
        attempts.len()
    )))
}

fn validate_and_decode(vin: &str) -> Result<crate::vin::VinInfo> {
    let cleaned = vin.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    decode_vin(cleaned)
}

fn probe_obd_mode09<T: AutoTransport>(transport: &mut T, request_id: u32) -> Result<String> {
    let data = {
        let mut client = UdsClient::new(transport, crate::transport::SafetyMode::RealReadOnly);
        client.request_with_id(request_id, &[0x09, 0x02])?.1
    };
    if data.first() != Some(&0x49) {
        return Err(Error::Protocol(
            "OBD Mode 09 PID 02 response did not start with 0x49".into(),
        ));
    }
    let raw = find_vin_in_bytes(&data)
        .ok_or_else(|| Error::Protocol("OBD Mode 09 PID 02 response has no 17-char VIN".into()))?;
    Ok(validate_and_decode(&raw)?.vin)
}

fn probe_uds_f190<T: AutoTransport>(transport: &mut T, request_id: u32) -> Result<String> {
    let vin = {
        let mut client = UdsClient::new(transport, crate::transport::SafetyMode::RealReadOnly);
        client.read_vin(request_id)?
    };
    Ok(validate_and_decode(&vin)?.vin)
}

/// Test/helper transport that serves a single canned VIN response over
/// ISO-TP when a particular phase is active. Used by unit tests.
#[cfg(test)]
struct ScriptedAutoTransport {
    vin: String,
    answer_phase: AutoPhase,
    answer_id: u32,
    obd_style: bool,
    active_phase: Option<AutoPhase>,
    phases_seen: Vec<AutoPhase>,
    inbox: std::collections::VecDeque<Frame>,
    kline_vin: Option<String>,
    saw_kline_prepare: bool,
}

#[cfg(test)]
impl ScriptedAutoTransport {
    fn new(vin: &str, phase: AutoPhase, id: u32, obd_style: bool) -> Self {
        ScriptedAutoTransport {
            vin: vin.to_string(),
            answer_phase: phase,
            answer_id: id,
            obd_style,
            active_phase: None,
            phases_seen: Vec::new(),
            inbox: std::collections::VecDeque::new(),
            kline_vin: None,
            saw_kline_prepare: false,
        }
    }
}

#[cfg(test)]
impl Transport for ScriptedAutoTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        if self.active_phase != Some(self.answer_phase) || frame.id != self.answer_id {
            return Ok(());
        }
        let payload = if self.obd_style {
            let mut p = vec![0x49, 0x02, 0x01];
            p.extend_from_slice(self.vin.as_bytes());
            p
        } else {
            let mut p = vec![0x62, 0xF1, 0x90];
            p.extend_from_slice(self.vin.as_bytes());
            p
        };
        let response_id = if frame.extended || frame.id > 0x7FF {
            0x18DAF110
        } else {
            0x7E8
        };
        for data in crate::isotp::encode_frames(&payload)? {
            let resp = if response_id > 0x7FF {
                Frame::extended(response_id, data)
            } else {
                Frame::standard(response_id, data)
            };
            self.inbox.push_back(resp);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inbox.pop_front())
    }
}

#[cfg(test)]
impl AutoTransport for ScriptedAutoTransport {
    fn prepare_auto_phase(&mut self, phase: AutoPhase) -> Result<()> {
        self.phases_seen.push(phase);
        self.active_phase = Some(phase);
        if phase == AutoPhase::KLine {
            self.saw_kline_prepare = true;
        }
        Ok(())
    }

    fn probe_kline_vin(&mut self) -> Result<String> {
        self.kline_vin
            .clone()
            .ok_or_else(|| Error::Protocol("no K-Line ECU answered".into()))
    }
}

// ---------------------------------------------------------------------------
// Diagnostic serial-port prioritization (pure, unit-testable)
// ---------------------------------------------------------------------------

/// Minimum priority shared by explicitly recognized diagnostic adapters
/// (vLinker FS USB, OBDLink EX, OBDLink / ScanTool). Ports at or above this
/// threshold are selectable even when USB metadata is incomplete.
pub const PRIORITY_NAMED_ADAPTER_MIN: u8 = 90;

/// One ranked serial port with its deterministic priority tier and reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedPort {
    pub port: SerialPortInfo,
    pub priority: u8,
    pub reason: &'static str,
}

impl RankedPort {
    /// Whether this port is a plausible diagnostic interface that may be
    /// auto-selected. Native/unknown ports and unrecognized USB devices are
    /// never auto-selected.
    pub fn is_selectable(&self) -> bool {
        self.port.is_likely_diagnostic() || self.priority >= PRIORITY_NAMED_ADAPTER_MIN
    }
}

fn port_metadata_lower(port: &SerialPortInfo) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    if let Some(product) = port.product.as_deref() {
        parts.push(product);
    }
    if let Some(manufacturer) = port.manufacturer.as_deref() {
        parts.push(manufacturer);
    }
    if let Some(serial) = port.serial_number.as_deref() {
        parts.push(serial);
    }
    parts.push(port.port_name.as_str());
    // Normalize separators (`_`, `-`, `/`, ...) to spaces so by-id names like
    // `usb-ScanTool_OBDLink_EX-if00` still match `obdlink ex`.
    parts
        .join(" ")
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect()
}

/// Deterministic priority score and rationale for one serial port.
///
/// Tiers (higher wins):
/// 1. `100` vLinker FS USB (`vlinker` in product/manufacturer/serial/name)
/// 2. `95` OBDLink EX (`obdlink ex`), `90` OBDLink / ScanTool
/// 3. `85` FTDI `0403:6001` / `0403:6015`, `80` other FTDI `0403`
/// 4. `60` CP210x, `55` CH340/CH341, `50` PL2303, `40` Bluetooth serial
/// 5. `20` unknown USB, `10` unknown serial, `5` native/PCI UART
pub fn port_priority(port: &SerialPortInfo) -> (u8, &'static str) {
    let meta = port_metadata_lower(port);
    if meta.contains("vlinker") {
        return (100, "vLinker FS USB (birincil önerilen STN/ELM adaptör)");
    }
    if meta.contains("obdlink ex") {
        return (95, "OBDLink EX (önerilen STN adaptör)");
    }
    if meta.contains("obdlink") || meta.contains("scantool") {
        return (90, "OBDLink / ScanTool STN adaptör");
    }
    if port.vid == Some(0x0403) {
        return match port.pid {
            Some(0x6001) | Some(0x6015) => {
                (85, "FTDI FT232 USB-UART (0403:6001/6015)")
            }
            _ => (80, "FTDI USB-UART (0403)"),
        };
    }
    match port.classify() {
        DiagnosticAdapterClass::Ftdi => (80, "FTDI USB-UART (0403)"),
        DiagnosticAdapterClass::Cp210x => (60, "Silicon Labs CP210x USB-UART (10c4)"),
        DiagnosticAdapterClass::Ch34x => (55, "WCH CH340/CH341 USB-UART (1a86)"),
        DiagnosticAdapterClass::Prolific => (50, "Prolific PL2303 USB-UART (067b)"),
        DiagnosticAdapterClass::Bluetooth => (40, "Bluetooth seri ELM327/SPP adaptörü"),
        DiagnosticAdapterClass::UnknownUsb => {
            (20, "Bilinmeyen USB seri cihaz (tanınmayan VID)")
        }
        DiagnosticAdapterClass::NativeUart => {
            (5, "Yerel/PCI UART (diagnostik adaptör değil)")
        }
        DiagnosticAdapterClass::Unknown => (10, "Bilinmeyen seri port"),
    }
}

/// Rank ports by [`port_priority`] (highest first), with a stable
/// deterministic tie-break by `port_name` (ASCII lowercase, then exact).
pub fn rank_diagnostic_ports(ports: &[SerialPortInfo]) -> Vec<RankedPort> {
    let mut ranked: Vec<RankedPort> = ports
        .iter()
        .map(|port| {
            let (priority, reason) = port_priority(port);
            RankedPort {
                port: port.clone(),
                priority,
                reason,
            }
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| {
                a.port
                    .port_name
                    .to_ascii_lowercase()
                    .cmp(&b.port.port_name.to_ascii_lowercase())
            })
            .then_with(|| a.port.port_name.cmp(&b.port.port_name))
    });
    ranked
}

/// Select the highest-ranked port that is a plausible diagnostic interface.
///
/// Expects the output of [`rank_diagnostic_ports`]. Returns `None` when no
/// port is likely diagnostic (native UARTs / unknown devices only).
pub fn select_preferred_port(ranked: &[RankedPort]) -> Option<&RankedPort> {
    ranked.iter().find(|entry| entry.is_selectable())
}

// ---------------------------------------------------------------------------
// SGW / SFD proactive warning (pure, brand-family based)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SgwFamily {
    Fca,
    Renault,
    Vag,
    Generic,
}

impl SgwFamily {
    fn as_str(self) -> &'static str {
        match self {
            SgwFamily::Fca => "fca",
            SgwFamily::Renault => "renault",
            SgwFamily::Vag => "vag",
            SgwFamily::Generic => "generic",
        }
    }
}

const SGW_FCA_WORDS: &[&str] = &[
    "fiat",
    "fca",
    "stellantis",
    "alfa",
    "jeep",
    "abarth",
    "lancia",
    "maserati",
    "dodge",
    "chrysler",
    "ram",
];
const SGW_RENAULT_WORDS: &[&str] = &["renault", "dacia", "alpine"];
const SGW_VAG_WORDS: &[&str] = &[
    "vw",
    "volkswagen",
    "vag",
    "audi",
    "skoda",
    "seat",
    "cupra",
    "porsche",
    "bentley",
    "lamborghini",
];

fn sgw_brand_tokens(brand: &str) -> Vec<String> {
    brand
        .trim()
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn classify_sgw_family(brand: &str) -> SgwFamily {
    let tokens = sgw_brand_tokens(brand);
    if tokens.is_empty() {
        return SgwFamily::Generic;
    }
    if tokens
        .iter()
        .any(|token| SGW_FCA_WORDS.contains(&token.as_str()))
    {
        SgwFamily::Fca
    } else if tokens
        .iter()
        .any(|token| SGW_RENAULT_WORDS.contains(&token.as_str()))
    {
        SgwFamily::Renault
    } else if tokens
        .iter()
        .any(|token| SGW_VAG_WORDS.contains(&token.as_str()))
    {
        SgwFamily::Vag
    } else {
        SgwFamily::Generic
    }
}

const SGW_WARNING_FCA_TR: &str = "FCA/Stellantis (Fiat/Alfa/Jeep/Abarth/Lancia) araçlarda 2018+ modellerde OBD soketi arkasında SGW (Security Gateway) bulunabilir: korumalı servisler için 12+8 SGW adaptör kablosu ve modüle göre A1 Yeşil (ABS/direksiyon), A2 Kırmızı (Airbag), A3 Sarı (B-CAN gövde/gösterge) renkli ara kablo gerekir. Bu komut salt-okunurdur (read_only: true, vehicle_verified: false); SGW kilidini yetkisiz bypass etmeyin, 0x27 güvenlik erişimi / 0x2E yazma / 0x14 silme / 0x31 rutin gibi yetkilendirme veya yazma servisleri göndermeyin. Diğer aileler için ihtiyat: Renault/Dacia araçlarda 16+32 SGW adaptörü, VAG araçlarda SFD (Schutz der Fahrzeugelektronik) yetkili ODIS/SFD onayı gerektirir; onay yoksa salt-okunur teşhisle sınırlı kalın.";
const SGW_WARNING_RENAULT_TR: &str = "Renault/Dacia araçlarda 2020+ modellerde OBD soketine 16+32 SGW adaptörü takılması gerekebilir; korumalı servisler (0x10 0x03 / 0x27 / 0x14 / 0x31) NRC 0x33/0x7F veya zaman aşımı ile engellenebilir. Bu komut salt-okunurdur (read_only: true, vehicle_verified: false); SGW kilidini yetkisiz bypass etmeyin, yazma/silme veya güvenlik erişimi servisleri göndermeyin. Diğer aileler için ihtiyat: FCA/Stellantis araçlarda 12+8 SGW adaptör kablosu, VAG araçlarda SFD (Schutz der Fahrzeugelektronik) yetkili ODIS/SFD onayı gerekir; onay yoksa salt-okunur teşhisle sınırlı kalın.";
const SGW_WARNING_VAG_TR: &str = "VAG (VW/Volkswagen/Audi/Skoda/Seat/Cupra/Porsche) araçlarda 2020+ MQB-Evo/MEB modellerde SFD (Schutz der Fahrzeugelektronik) kilidi bulunabilir; yetkisiz yazma/kodlama/korumalı rutinler engellenir ve SFD yetkili ODIS çevrimiçi/SFD onayı olmadan açılmamalıdır. Bu komut salt-okunurdur (read_only: true, vehicle_verified: false); SFD kilidini yetkisiz bypass etmeyin, 0x27/0x2E/0x14/0x31 gibi yazma veya yetkilendirme servisleri göndermeyin. Diğer aileler için ihtiyat: FCA/Stellantis araçlarda 12+8 SGW adaptör kablosu, Renault/Dacia araçlarda 16+32 SGW adaptörü gerekir; onay yoksa salt-okunur teşhisle sınırlı kalın.";
const SGW_WARNING_GENERIC_TR: &str = "Marka profili tanınamadı; yine de olası güvenlik kapıları için ihtiyatlı olun: FCA/Stellantis araçlarda 12+8 SGW adaptör kablosu, Renault/Dacia araçlarda 16+32 SGW adaptörü, VAG araçlarda SFD (Schutz der Fahrzeugelektronik) yetkili ODIS/SFD onayı gerekebilir. Bu komut salt-okunurdur (read_only: true, vehicle_verified: false); hiçbir SGW/SFD kilidini yetkisiz bypass etmeyin veya onay almadan yazma (0x2E), silme (0x14), rutin (0x31) ya da güvenlik erişimi (0x27) göndermeyin; salt-okunur teşhisle sınırlı kalın.";

const SGW_NEXT_FCA_TR: &str = "12+8 SGW adaptörünü ve modüle uygun A1/A2/A3 renkli kabloyu yalnızca salt-okunur teşhis için hazırlayın; yazma/silme işlemleri için yetkili prosedür ve yedekleme gerekir.";
const SGW_NEXT_RENAULT_TR: &str = "16+32 SGW adaptörünü OBD soketi ile adaptör arasına kontak kapalıyken takın; salt-okunur teşhisle başlayın; yazma işlemleri için yetkili prosedür ve yedekleme gerekir.";
const SGW_NEXT_VAG_TR: &str = "SFD onayı yoksa salt-okunur DID/DTC okumasıyla sınırlı kalın; yazma/kodlama için yetkili ODIS/SFD onay prosedürünü uygulayın.";
const SGW_NEXT_GENERIC_TR: &str = "Kontağı açık tutup salt-okunur teşhisle VIN/marka doğrulayın; yazma/silme işlemlerinden önce araç/ECU ve kablo gereksinimini doğrulayın.";

const SGW_WIRES_FCA: &[&str] = &[
    "FCA/Stellantis 12+8 SGW adaptör kablosu (2018+ Fiat/Alfa/Jeep/Abarth/Lancia)",
    "A1 Yeşil renkli ara kablo (ABS/direksiyon hattı)",
    "A2 Kırmızı renkli ara kablo (Airbag hattı)",
    "A3 Sarı renkli ara kablo (B-CAN gövde/gösterge hattı)",
];
const SGW_WIRES_RENAULT: &[&str] = &[
    "Renault/Dacia 16+32 SGW adaptörü (OBD2 araya adaptör, 2020+ modeller)",
    "OBDLink EX / vLinker FS USB (STN tabanlı) arayüz",
];
const SGW_WIRES_VAG: &[&str] = &[
    "VAG SFD uyarısı: yetkili ODIS çevrimiçi / SFD onayı olmadan yazma-kodlama yok (SFD kilidi yetkisiz bypass edilmez)",
    "OBDLink EX / vLinker FS USB (STN tabanlı) arayüz",
];
const SGW_WIRES_GENERIC: &[&str] = &[
    "FCA/Stellantis: 12+8 SGW adaptör kablosu",
    "Renault/Dacia: 16+32 SGW adaptörü",
    "VAG: SFD yetkili ODIS/SFD onayı (yetkisiz kilit açma yok)",
    "OBDLink EX / vLinker FS USB (STN tabanlı) arayüz",
];

/// Proactive SGW/SFD warning for a detected brand plus optional live
/// [`SecurityGateReport`] evidence. Always `vehicle_verified: false` and
/// `read_only: true`; unknown brands still receive a generic warning listing
/// FCA `12+8`, Renault/Dacia `16+32` and VAG `SFD`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SgwSfdWarning {
    pub vehicle_verified: bool,
    pub read_only: bool,
    pub brand: Option<String>,
    pub family: &'static str,
    pub adapter: String,
    pub wires: Vec<String>,
    pub warning_tr: String,
    pub next_step_tr: String,
    pub live_gate: Option<SecurityGate>,
    pub live_gate_label_tr: Option<&'static str>,
    pub gate_advice_tr: Option<String>,
    pub evidence: Vec<String>,
    pub cable_summary_tr: String,
}

impl SgwSfdWarning {
    pub fn to_json(&self) -> Json {
        let live_gate = self
            .live_gate
            .map(|gate| Json::String(gate.as_str().to_string()))
            .unwrap_or(Json::Null);
        let live_gate_label = self
            .live_gate_label_tr
            .map(|label| Json::String(label.to_string()))
            .unwrap_or(Json::Null);
        Json::Object(vec![
            (
                "vehicle_verified".into(),
                Json::Bool(self.vehicle_verified),
            ),
            ("read_only".into(), Json::Bool(self.read_only)),
            (
                "brand".into(),
                self.brand.clone().map(Json::String).unwrap_or(Json::Null),
            ),
            (
                "family".into(),
                Json::String(self.family.to_string()),
            ),
            ("adapter".into(), Json::String(self.adapter.clone())),
            (
                "wires".into(),
                Json::Array(self.wires.iter().cloned().map(Json::String).collect()),
            ),
            (
                "warning_tr".into(),
                Json::String(self.warning_tr.clone()),
            ),
            (
                "next_step_tr".into(),
                Json::String(self.next_step_tr.clone()),
            ),
            ("live_gate".into(), live_gate),
            ("live_gate_label_tr".into(), live_gate_label),
            (
                "gate_advice_tr".into(),
                self.gate_advice_tr
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "evidence".into(),
                Json::Array(self.evidence.iter().cloned().map(Json::String).collect()),
            ),
            (
                "cable_summary_tr".into(),
                Json::String(self.cable_summary_tr.clone()),
            ),
        ])
    }

    pub fn to_json_string(&self) -> String {
        crate::json::stringify(&self.to_json())
    }
}

/// Build the proactive SGW/SFD warning for a brand id/display string and an
/// optional detected [`SecurityGateReport`]. Pure and deterministic: any
/// unknown/empty brand gets the generic warning covering all families.
pub fn sgw_sfd_warning(
    brand: Option<&str>,
    gate: Option<&SecurityGateReport>,
) -> SgwSfdWarning {
    let brand_clean = brand.map(str::trim).filter(|value| !value.is_empty());
    let family = brand_clean
        .map(classify_sgw_family)
        .unwrap_or(SgwFamily::Generic);
    let family_gate = match family {
        SgwFamily::Fca => Some(SecurityGate::FcaSgw),
        SgwFamily::Renault => Some(SecurityGate::RenaultSgw),
        SgwFamily::Vag => Some(SecurityGate::VagSfd),
        SgwFamily::Generic => None,
    };
    let guide = cable_guide(brand_clean.unwrap_or(""), "genel", family_gate);
    let adapter = guide
        .interfaces
        .first()
        .copied()
        .unwrap_or("OBDLink EX / vLinker FS USB (STN tabanlı USB adaptör)")
        .to_string();
    let (wire_list, warning_tr, next_step_tr) = match family {
        SgwFamily::Fca => (SGW_WIRES_FCA, SGW_WARNING_FCA_TR, SGW_NEXT_FCA_TR),
        SgwFamily::Renault => (
            SGW_WIRES_RENAULT,
            SGW_WARNING_RENAULT_TR,
            SGW_NEXT_RENAULT_TR,
        ),
        SgwFamily::Vag => (SGW_WIRES_VAG, SGW_WARNING_VAG_TR, SGW_NEXT_VAG_TR),
        SgwFamily::Generic => (
            SGW_WIRES_GENERIC,
            SGW_WARNING_GENERIC_TR,
            SGW_NEXT_GENERIC_TR,
        ),
    };
    SgwSfdWarning {
        vehicle_verified: false,
        read_only: true,
        brand: brand_clean.map(str::to_string),
        family: family.as_str(),
        adapter,
        wires: wire_list.iter().map(|wire| (*wire).to_string()).collect(),
        warning_tr: warning_tr.to_string(),
        next_step_tr: next_step_tr.to_string(),
        live_gate: gate.map(|report| report.gate),
        live_gate_label_tr: gate.map(|report| report.gate.label_tr()),
        gate_advice_tr: gate.map(|report| report.advice_tr.clone()),
        evidence: gate
            .map(|report| report.evidence.clone())
            .unwrap_or_default(),
        cable_summary_tr: guide.summary_tr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter_doctor::{detect_security_gate, GateProbeResults, ProbeOutcome};
    use crate::brands::by_id;
    use crate::serial::PortType;
    use crate::sim::MockTransport;

    #[test]
    fn detects_vin_on_11bit_500k_with_simulator() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let det = auto_detect_vin(&mut mock, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.vin, brand.vin);
        assert_eq!(det.phase, AutoPhase::Can11Bit500k);
        assert_eq!(det.method, "obd_mode09_pid02");
        assert_eq!(det.request_id, Some(OBD_FUNCTIONAL_11));
        assert!(!det.vehicle_verified);
        assert_eq!(det.attempts.len(), 1);
        assert!(det.attempts[0].ok);
    }

    #[test]
    fn detects_29bit_fiat_uds_f190_when_11bit_silent() {
        let brand = by_id("fiat").unwrap();
        let mut transport =
            ScriptedAutoTransport::new(brand.vin, AutoPhase::Can29Bit500k, UDS_PHYSICAL_29, false);
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.vin, brand.vin);
        assert_eq!(det.phase, AutoPhase::Can29Bit500k);
        assert_eq!(det.method, "uds_did_f190");
        assert_eq!(det.request_id, Some(0x18DA10F1));
        // 11-bit attempts were tried and failed before 29-bit succeeded.
        assert!(det
            .attempts
            .iter()
            .any(|a| a.phase == "11bit_500k" && !a.ok));
        assert_eq!(
            transport.phases_seen,
            vec![AutoPhase::Can11Bit500k, AutoPhase::Can29Bit500k]
        );
    }

    #[test]
    fn tolerates_29bit_obd_and_250k_phases() {
        let brand = by_id("renault").unwrap();
        let mut transport =
            ScriptedAutoTransport::new(brand.vin, AutoPhase::Can11Bit250k, OBD_FUNCTIONAL_11, true);
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.phase, AutoPhase::Can11Bit250k);
        assert_eq!(det.method, "obd_mode09_pid02");
        assert_eq!(
            transport.phases_seen,
            vec![
                AutoPhase::Can11Bit500k,
                AutoPhase::Can29Bit500k,
                AutoPhase::Can11Bit250k
            ]
        );
    }

    #[test]
    fn kline_phase_runs_when_can_phases_fail() {
        let brand = by_id("fiat").unwrap();
        let mut transport =
            ScriptedAutoTransport::new("", AutoPhase::Can11Bit500k, 0, true);
        // Answer nothing on CAN, return a VIN on K-Line probe.
        transport.answer_phase = AutoPhase::Can29Bit500k; // never matched by ids
        transport.kline_vin = Some(brand.vin.to_string());
        let det = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap();
        assert_eq!(det.phase, AutoPhase::KLine);
        assert_eq!(det.method, "kline_obd_mode09");
        assert_eq!(det.vin, brand.vin);
        assert!(transport.saw_kline_prepare);
    }

    #[test]
    fn reports_failure_when_no_vin_and_respects_budget() {
        let brand = by_id("renault").unwrap();
        let mut transport =
            ScriptedAutoTransport::new("", AutoPhase::Can11Bit500k, 0, true);
        transport.answer_phase = AutoPhase::Can29Bit500k;
        let err = auto_detect_vin(&mut transport, AUTO_VIN_BUDGET).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("no readable VIN")), "{err:?}");

        let mut mock = MockTransport::new(brand);
        let err = auto_detect_vin(&mut mock, Duration::ZERO).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("no readable VIN")), "{err:?}");
    }

    fn serial_port(
        port_name: &str,
        port_type: PortType,
        vid: Option<u16>,
        pid: Option<u16>,
        product: Option<&str>,
        manufacturer: Option<&str>,
        serial_number: Option<&str>,
    ) -> SerialPortInfo {
        SerialPortInfo {
            port_name: port_name.to_string(),
            port_type,
            vid,
            pid,
            serial_number: serial_number.map(str::to_string),
            manufacturer: manufacturer.map(str::to_string),
            product: product.map(str::to_string),
        }
    }

    #[test]
    fn port_priority_orders_preferred_adapters() {
        let vlinker = serial_port(
            "/dev/ttyUSB0",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            Some("vLinker FS USB"),
            Some("FTDI"),
            None,
        );
        let obdlink_ex = serial_port(
            "/dev/ttyUSB1",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            Some("OBDLink EX"),
            Some("ScanTool"),
            None,
        );
        let ftdi_common = serial_port(
            "/dev/ttyUSB2",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            None,
            None,
            None,
        );
        let ftdi_other = serial_port(
            "/dev/ttyUSB3",
            PortType::Usb,
            Some(0x0403),
            Some(0x1234),
            None,
            None,
            None,
        );
        let cp210x = serial_port(
            "/dev/ttyUSB4",
            PortType::Usb,
            Some(0x10c4),
            Some(0xea60),
            None,
            None,
            None,
        );
        let ch340 = serial_port(
            "/dev/ttyUSB5",
            PortType::Usb,
            Some(0x1a86),
            Some(0x7523),
            None,
            None,
            None,
        );
        let pl2303 = serial_port(
            "/dev/ttyUSB6",
            PortType::Usb,
            Some(0x067b),
            Some(0x2303),
            None,
            None,
            None,
        );
        let bluetooth = serial_port(
            "/dev/rfcomm0",
            PortType::Bluetooth,
            None,
            None,
            None,
            None,
            None,
        );
        let unknown_usb = serial_port(
            "/dev/ttyUSB7",
            PortType::Usb,
            Some(0xdead),
            Some(0xbeef),
            None,
            None,
            None,
        );
        let unknown = serial_port(
            "/dev/ttyS9",
            PortType::Unknown,
            None,
            None,
            None,
            None,
            None,
        );
        let native = serial_port(
            "/dev/ttyS0",
            PortType::Pci,
            None,
            None,
            None,
            None,
            None,
        );

        let (p_vlinker, r_vlinker) = port_priority(&vlinker);
        let (p_obdlink, _) = port_priority(&obdlink_ex);
        let (p_ftdi_common, _) = port_priority(&ftdi_common);
        let (p_ftdi_other, _) = port_priority(&ftdi_other);
        let (p_cp210x, _) = port_priority(&cp210x);
        let (p_ch340, _) = port_priority(&ch340);
        let (p_pl2303, _) = port_priority(&pl2303);
        let (p_bluetooth, _) = port_priority(&bluetooth);
        let (p_unknown_usb, _) = port_priority(&unknown_usb);
        let (p_unknown, _) = port_priority(&unknown);
        let (p_native, _) = port_priority(&native);

        assert_eq!(p_vlinker, 100);
        assert_eq!(p_obdlink, 95);
        assert_eq!(p_ftdi_common, 85);
        assert_eq!(p_ftdi_other, 80);
        assert_eq!(p_cp210x, 60);
        assert_eq!(p_ch340, 55);
        assert_eq!(p_pl2303, 50);
        assert_eq!(p_bluetooth, 40);
        assert!(p_unknown_usb < p_bluetooth);
        assert!(p_unknown < p_bluetooth);
        assert!(p_native < p_bluetooth);
        assert!(p_vlinker > p_obdlink);
        assert!(p_obdlink > p_ftdi_common);
        assert!(p_ftdi_common > p_ftdi_other);
        assert!(p_ftdi_other > p_cp210x);
        assert!(p_cp210x > p_ch340);
        assert!(p_ch340 > p_pl2303);
        assert!(p_pl2303 > p_bluetooth);
        assert!(r_vlinker.contains("vLinker"));
        assert!(vlinker.is_likely_diagnostic());
        assert!(cp210x.is_likely_diagnostic());
        assert!(ch340.is_likely_diagnostic());
        assert!(!unknown_usb.is_likely_diagnostic());
        assert!(!unknown.is_likely_diagnostic());
        assert!(!native.is_likely_diagnostic());
    }

    #[test]
    fn vlinker_and_obdlink_match_across_metadata_fields() {
        let by_product = serial_port(
            "/dev/ttyUSB0",
            PortType::Usb,
            None,
            None,
            Some("vLinker FS USB"),
            None,
            None,
        );
        let by_manufacturer = serial_port(
            "/dev/ttyUSB1",
            PortType::Usb,
            None,
            None,
            None,
            Some("vLinker"),
            None,
        );
        let by_name = serial_port(
            "/dev/serial/by-id/usb-VLINKER_FS_USB-if00",
            PortType::Unknown,
            None,
            None,
            None,
            None,
            None,
        );
        let by_serial = serial_port(
            "/dev/ttyUSB2",
            PortType::Usb,
            None,
            None,
            None,
            None,
            Some("VLINKER-FS-0001"),
        );
        for port in [&by_product, &by_manufacturer, &by_name, &by_serial] {
            let (priority, reason) = port_priority(port);
            assert_eq!(priority, 100, "{} {reason}", port.port_name);
            assert!(reason.contains("vLinker"), "{reason}");
        }

        let obdlink_ex_lower = serial_port(
            "/dev/ttyUSB3",
            PortType::Usb,
            None,
            None,
            Some("obdlink ex"),
            None,
            None,
        );
        assert_eq!(port_priority(&obdlink_ex_lower).0, 95);
        let obdlink_mx = serial_port(
            "/dev/ttyUSB4",
            PortType::Usb,
            None,
            None,
            Some("OBDLink MX+"),
            None,
            None,
        );
        let (mx_priority, mx_reason) = port_priority(&obdlink_mx);
        assert_eq!(mx_priority, 90);
        assert!(mx_reason.contains("OBDLink"));
        let scantool = serial_port(
            "/dev/ttyUSB5",
            PortType::Usb,
            None,
            None,
            None,
            Some("ScanTool.net"),
            None,
        );
        assert_eq!(port_priority(&scantool).0, 90);
        let obdlink_by_name = serial_port(
            "/dev/serial/by-id/usb-ScanTool_OBDLink_EX-if00",
            PortType::Unknown,
            None,
            None,
            None,
            None,
            None,
        );
        assert_eq!(port_priority(&obdlink_by_name).0, 95);
    }

    #[test]
    fn vid_pid_0403_6001_is_recognized() {
        let port = serial_port(
            "/dev/ttyUSB0",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            None,
            None,
            None,
        );
        assert_eq!(port.vid_pid_string().as_deref(), Some("0403:6001"));
        let (priority, reason) = port_priority(&port);
        assert_eq!(priority, 85);
        assert!(reason.contains("0403:6001"), "{reason}");

        let pid6015 = serial_port(
            "/dev/ttyUSB1",
            PortType::Usb,
            Some(0x0403),
            Some(0x6015),
            None,
            None,
            None,
        );
        assert_eq!(pid6015.vid_pid_string().as_deref(), Some("0403:6015"));
        assert_eq!(port_priority(&pid6015).0, 85);
    }

    #[test]
    fn rank_and_select_are_deterministic_with_port_name_tie_break() {
        let unknown_z = serial_port(
            "/dev/ttyZ",
            PortType::Unknown,
            None,
            None,
            None,
            None,
            None,
        );
        let ftdi_usb2 = serial_port(
            "/dev/ttyUSB2",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            None,
            None,
            None,
        );
        let ftdi_usb1 = serial_port(
            "/dev/ttyUSB1",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            None,
            None,
            None,
        );
        let obdlink = serial_port(
            "/dev/ttyUSB3",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            Some("OBDLink EX"),
            None,
            None,
        );
        let vlinker = serial_port(
            "/dev/ttyUSB4",
            PortType::Usb,
            Some(0x0403),
            Some(0x6001),
            Some("vLinker FS USB"),
            None,
            None,
        );
        let native = serial_port(
            "/dev/ttyS0",
            PortType::Pci,
            None,
            None,
            None,
            None,
            None,
        );
        let ports = vec![
            unknown_z.clone(),
            ftdi_usb2.clone(),
            native.clone(),
            obdlink.clone(),
            ftdi_usb1.clone(),
            vlinker.clone(),
        ];
        let ranked = rank_diagnostic_ports(&ports);
        let reversed: Vec<SerialPortInfo> = ports.iter().rev().cloned().collect();
        let ranked_reversed = rank_diagnostic_ports(&reversed);
        assert_eq!(ranked, ranked_reversed);
        let names: Vec<&str> = ranked
            .iter()
            .map(|entry| entry.port.port_name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "/dev/ttyUSB4",
                "/dev/ttyUSB3",
                "/dev/ttyUSB1",
                "/dev/ttyUSB2",
                "/dev/ttyZ",
                "/dev/ttyS0"
            ]
        );
        let selected = select_preferred_port(&ranked).expect("vlinker selected");
        assert_eq!(selected.port.port_name, "/dev/ttyUSB4");
        assert_eq!(selected.priority, 100);

        let only_non_diagnostic = vec![unknown_z, native];
        let ranked_none = rank_diagnostic_ports(&only_non_diagnostic);
        assert!(select_preferred_port(&ranked_none).is_none());

        let named_without_vid = vec![
            serial_port(
                "/dev/ttyUSB9",
                PortType::Unknown,
                None,
                None,
                Some("vLinker FS USB"),
                None,
                None,
            ),
            serial_port(
                "/dev/ttyUSB8",
                PortType::Usb,
                Some(0x10c4),
                Some(0xea60),
                None,
                None,
                None,
            ),
        ];
        let ranked_named = rank_diagnostic_ports(&named_without_vid);
        let selected_named = select_preferred_port(&ranked_named).expect("named adapter selectable");
        assert_eq!(selected_named.port.port_name, "/dev/ttyUSB9");
    }

    fn warning_all_literals(warning: &SgwSfdWarning) {
        assert!(!warning.vehicle_verified);
        assert!(warning.read_only);
        for needle in ["12+8", "16+32", "SFD"] {
            assert!(
                warning.warning_tr.contains(needle),
                "missing {needle} in {}",
                warning.warning_tr
            );
        }
        assert!(warning.warning_tr.contains("salt-okunur"));
        assert!(
            warning.warning_tr.contains("bypass etmeyin")
                || warning.warning_tr.contains("yetkisiz"),
            "{}",
            warning.warning_tr
        );
        assert!(!warning.adapter.is_empty());
        assert!(!warning.wires.is_empty());
        assert!(!warning.next_step_tr.is_empty());
    }

    #[test]
    fn sgw_warning_fca_brands_mention_12_8() {
        for brand in [
            "fiat",
            "alfa",
            "alfa-romeo",
            "jeep",
            "abarth",
            "lancia",
            "stellantis",
            "Fiat / Stellantis",
        ] {
            let warning = sgw_sfd_warning(Some(brand), None);
            assert_eq!(warning.family, "fca", "{brand}");
            assert!(warning.warning_tr.contains("12+8"), "{brand}");
            assert!(warning
                .wires
                .iter()
                .any(|wire| wire.contains("12+8")), "{brand}");
            warning_all_literals(&warning);
        }
    }

    #[test]
    fn sgw_warning_renault_dacia_mentions_16_32() {
        for brand in ["renault", "dacia", "Renault / Dacia"] {
            let warning = sgw_sfd_warning(Some(brand), None);
            assert_eq!(warning.family, "renault", "{brand}");
            assert!(warning.warning_tr.contains("16+32"), "{brand}");
            assert!(warning
                .wires
                .iter()
                .any(|wire| wire.contains("16+32")), "{brand}");
            warning_all_literals(&warning);
        }
    }

    #[test]
    fn sgw_warning_vag_brands_mention_sfd() {
        for brand in [
            "vw",
            "volkswagen",
            "vag",
            "audi",
            "skoda",
            "seat",
            "cupra",
            "porsche",
            "Volkswagen Group (VAG)",
        ] {
            let warning = sgw_sfd_warning(Some(brand), None);
            assert_eq!(warning.family, "vag", "{brand}");
            assert!(warning.warning_tr.contains("SFD"), "{brand}");
            assert!(warning
                .wires
                .iter()
                .any(|wire| wire.contains("SFD")), "{brand}");
            warning_all_literals(&warning);
        }
    }

    #[test]
    fn sgw_warning_generic_brand_lists_all_families() {
        for brand in [None, Some(""), Some("   "), Some("unknown-make")] {
            let warning = sgw_sfd_warning(brand, None);
            assert_eq!(warning.family, "generic", "{brand:?}");
            for needle in ["12+8", "16+32", "SFD"] {
                assert!(warning.warning_tr.contains(needle), "{brand:?}");
                assert!(
                    warning.wires.iter().any(|wire| wire.contains(needle)),
                    "wires missing {needle} for {brand:?}"
                );
            }
            warning_all_literals(&warning);
        }
    }

    #[test]
    fn sgw_warning_includes_live_gate_evidence_and_keeps_flags_false() {
        let results = GateProbeResults {
            read_did: ProbeOutcome::Positive(vec![0x62, 0xF1, 0x90, 0x41]),
            extended_session: ProbeOutcome::Negative {
                service: 0x10,
                nrc: 0x33,
            },
            security_access: ProbeOutcome::NotRun,
            clear_dtcs: ProbeOutcome::NotRun,
            routine: ProbeOutcome::NotRun,
            write_did: ProbeOutcome::NotRun,
        };
        let report = detect_security_gate("fiat", &results);
        assert_eq!(report.gate, SecurityGate::FcaSgw);
        let warning = sgw_sfd_warning(Some("fiat"), Some(&report));
        assert_eq!(warning.live_gate, Some(SecurityGate::FcaSgw));
        assert!(warning
            .live_gate_label_tr
            .is_some_and(|label| label.contains("FCA SGW")));
        assert!(warning.gate_advice_tr.is_some());
        assert_eq!(warning.evidence, report.evidence);
        assert!(!warning.evidence.is_empty());
        warning_all_literals(&warning);
        let parsed = crate::json::parse(&warning.to_json_string())
            .expect("warning JSON parses");
        assert_eq!(parsed.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(parsed.get("read_only"), Some(&Json::Bool(true)));
        assert_eq!(
            parsed.get("live_gate").and_then(Json::as_str),
            Some("fca_sgw")
        );
        assert!(!warning.vehicle_verified);
    }
}
