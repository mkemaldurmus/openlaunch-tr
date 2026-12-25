//! Subaru DIT diagnostic definition corpus loader (local, read-only).
//!
//! Parses the selective local corpus fetched by `tools/fetch_subaru_dit.py`
//! from <https://github.com/Jengacat/subaru-dit-defs> (GPL-3.0, branch
//! `main`) under gitignored `data/global/subaru-dit-defs/`:
//!
//! * `logger/*.xml` — RomRaider logger definitions for the Subaru DIT
//!   families (SH725XX / RH850 / MPC574XR SUBUDS, SSM and OBD protocols):
//!   protocol/transport/module (ECU) blocks, per-parameter definitions
//!   (`ecuparam` with per-ECU RAM addresses and `parameter` entries), value
//!   conversions, trouble-code tables and learning-table ECU addresses.
//! * `extras/can/*.dbc` — passive CAN dictionaries parsed with
//!   [`crate::dbc::DbcDatabase`] for message/signal lookup.
//! * `extras/can/*.json` and `extras/can/*.csv` — compact ROM/frame/signal
//!   summary counts.
//! * `manifest.json` / `LICENSE` — provenance and GPL-3.0 verification.
//!
//! The corpus contains no explicit UDS Data Identifier (DID) elements: the
//! SUBUDS logger definitions read ECU RAM per ROM ID via UDS define-by-address
//! (0x2C) + read-by-address (0x22), so those are modeled as per-ECU
//! [`ParameterAddress`] entries. OBD mode-01 PIDs are the `O`-prefixed
//! parameters whose `<address>` is the PID byte; use
//! [`LoggerParameter::obd_pid`] / [`SubaruDitCatalog::lookup_pid`]. SSM
//! parameters carry their SSM table index in `<address>`.
//!
//! Every record is imported reference data (`license: GPL-3.0`,
//! `vehicle_verified: false`); nothing is embedded in the crate, nothing is
//! written and no frame is ever sent. DBC parse failures and secondary
//! JSON/CSV errors are recorded explicitly in the catalog instead of hiding
//! them or aborting the whole import.

use crate::dbc::{DbcDatabase, DbcMessage, DbcSignal};
use crate::json::{self, Json};
use crate::transport::{Error, Result};
use crate::xml::{self, Element};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Schema id emitted by the summary JSON.
pub const SUBARU_DIT_SCHEMA: &str = "openlaunch.subaru_dit_import.v1";
/// Upstream repository of the imported corpus.
pub const SUBARU_DIT_SOURCE_REPO: &str = "https://github.com/Jengacat/subaru-dit-defs";
/// Upstream license of the imported corpus.
pub const SUBARU_DIT_LICENSE: &str = "GPL-3.0";
/// Imported definitions are never verified on a real vehicle.
pub const VEHICLE_VERIFIED: bool = false;
const CORPUS_DIR_NAME: &str = "subaru-dit-defs";

/// Protocol family of a logger definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtocolKind {
    Ssm,
    Obd,
    Subuds,
    Other,
}

impl ProtocolKind {
    /// JSON/display label.
    pub fn as_str(self) -> &'static str {
        match self {
            ProtocolKind::Ssm => "ssm",
            ProtocolKind::Obd => "obd",
            ProtocolKind::Subuds => "subuds",
            ProtocolKind::Other => "other",
        }
    }

    /// Classify a RomRaider logger protocol id.
    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_uppercase().as_str() {
            "SSM" => ProtocolKind::Ssm,
            "OBD" => ProtocolKind::Obd,
            "SH725XX" | "RH850" | "MPC574XR" => ProtocolKind::Subuds,
            _ => ProtocolKind::Other,
        }
    }
}

/// One `<module>` entry (ECU request/response addressing) under a transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggerModule {
    pub id: String,
    pub address: String,
    pub tester: Option<String>,
    pub description: String,
    pub fast_poll: bool,
}

/// One `<transport>` block (ISO 15765 CAN here) with its modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggerTransport {
    pub id: String,
    pub name: String,
    pub description: String,
    pub modules: Vec<LoggerModule>,
}

/// One value conversion formula from `<conversion>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub units: String,
    pub expr: String,
    pub format: String,
    pub storage_type: String,
    pub endian: Option<String>,
}

/// One parameter address, optionally scoped to a list of ECU/ROM IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterAddress {
    pub address: String,
    pub length: Option<u32>,
    /// ECU/ROM IDs from the enclosing `<ecu id="...">`; empty for SSM/OBD
    /// single-address parameters.
    pub ecu_ids: Vec<String>,
}

/// One `<ecuparam>` (SUBUDS) or `<parameter>` (SSM/OBD) definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoggerParameter {
    pub id: String,
    pub name: String,
    pub description: String,
    pub target: Option<String>,
    pub kind: ProtocolKind,
    pub ecu_byte_index: Option<u32>,
    pub ecu_bit: Option<u32>,
    pub addresses: Vec<ParameterAddress>,
    pub conversions: Vec<Conversion>,
}

impl LoggerParameter {
    /// OBD mode-01 PID for an OBD parameter (`<address>0x0C</address>` -> 12).
    pub fn obd_pid(&self) -> Option<u16> {
        if self.kind != ProtocolKind::Obd {
            return None;
        }
        let raw = self.addresses.first()?.address.trim();
        let hex = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        u16::from_str_radix(hex, 16).ok()
    }

    /// Unique ECU/ROM IDs referenced by this parameter's addresses.
    pub fn ecu_ids(&self) -> BTreeSet<&str> {
        let mut ids = BTreeSet::new();
        for address in &self.addresses {
            for id in &address.ecu_ids {
                ids.insert(id.as_str());
            }
        }
        ids
    }

    /// Unique units across this parameter's conversions.
    pub fn unit_names(&self) -> Vec<&str> {
        self.conversions
            .iter()
            .map(|c| c.units.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

/// One `<dtcode>` trouble-code definition. `code` is the upstream `desc`
/// attribute (e.g. `P000A` or `B1570`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcDefinition {
    pub id: String,
    pub name: String,
    pub code: String,
    pub mem_addr: Option<String>,
    pub tmp_addr: Option<String>,
    pub bit: Option<u32>,
}

/// One `<learningecu>` block: ECU IDs plus named RAM addresses (`flkc`,
/// `aflearning`, `dam`, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningEcu {
    pub ecu_ids: Vec<String>,
    pub addresses: Vec<(String, String)>,
}

/// One `<protocol>` block with transports, parameters, DTCs and learning data.
#[derive(Clone, Debug, PartialEq)]
pub struct LoggerProtocol {
    pub id: String,
    pub kind: ProtocolKind,
    pub baud: Option<u32>,
    pub data_bits: Option<u32>,
    pub stop_bits: Option<u32>,
    pub parity: Option<u32>,
    pub connect_timeout_ms: Option<u32>,
    pub send_timeout_ms: Option<u32>,
    pub transports: Vec<LoggerTransport>,
    pub parameters: Vec<LoggerParameter>,
    pub dtcodes: Vec<DtcDefinition>,
    pub learning_ecus: Vec<LearningEcu>,
}

impl LoggerProtocol {
    /// Number of modules across all transports.
    pub fn module_count(&self) -> usize {
        self.transports.iter().map(|t| t.modules.len()).sum()
    }

    /// All module definitions in document order.
    pub fn modules(&self) -> impl Iterator<Item = &LoggerModule> {
        self.transports.iter().flat_map(|t| t.modules.iter())
    }

    /// Number of parameter definitions (`ecuparam` + `parameter`).
    pub fn parameter_count(&self) -> usize {
        self.parameters.len()
    }

    /// Number of parameter address entries (per-ECU addresses expand).
    pub fn parameter_address_count(&self) -> usize {
        self.parameters.iter().map(|p| p.addresses.len()).sum()
    }

    /// Number of conversion formulas across parameters.
    pub fn conversion_count(&self) -> usize {
        self.parameters.iter().map(|p| p.conversions.len()).sum()
    }

    /// Number of trouble-code definitions.
    pub fn dtcode_count(&self) -> usize {
        self.dtcodes.len()
    }

    /// Number of learning ECU blocks.
    pub fn learning_ecu_count(&self) -> usize {
        self.learning_ecus.len()
    }

    /// Unique ECU/ROM IDs in parameter addresses and learning blocks.
    pub fn ecu_ids(&self) -> BTreeSet<&str> {
        let mut ids = BTreeSet::new();
        for parameter in &self.parameters {
            ids.extend(parameter.ecu_ids());
        }
        for learning in &self.learning_ecus {
            for id in &learning.ecu_ids {
                ids.insert(id.as_str());
            }
        }
        ids
    }

    /// Deterministic summary JSON for this protocol.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("kind".into(), Json::String(self.kind.as_str().into())),
            ("baud".into(), opt_u32_json(self.baud)),
            ("modules".into(), Json::Number(self.module_count() as f64)),
            (
                "parameters".into(),
                Json::Number(self.parameter_count() as f64),
            ),
            (
                "addresses".into(),
                Json::Number(self.parameter_address_count() as f64),
            ),
            (
                "conversions".into(),
                Json::Number(self.conversion_count() as f64),
            ),
            ("dtcodes".into(), Json::Number(self.dtcode_count() as f64)),
            (
                "learning_ecus".into(),
                Json::Number(self.learning_ecu_count() as f64),
            ),
            ("ecu_ids".into(), Json::Number(self.ecu_ids().len() as f64)),
        ])
    }
}

/// One RomRaider logger XML file (logger profile).
#[derive(Clone, Debug, PartialEq)]
pub struct LoggerProfile {
    /// File stem (e.g. `DIT_Logger_SUBUDS`).
    pub name: String,
    /// File name including extension (e.g. `DIT_Logger_SUBUDS.xml`).
    pub file_name: String,
    /// Corpus-relative source path (e.g. `logger/DIT_Logger_SUBUDS.xml`).
    pub source_path: String,
    pub version: String,
    pub license: String,
    pub vehicle_verified: bool,
    pub protocols: Vec<LoggerProtocol>,
}

impl LoggerProfile {
    /// Protocol by id (case-insensitive).
    pub fn protocol(&self, id: &str) -> Option<&LoggerProtocol> {
        let wanted = id.trim();
        if wanted.is_empty() {
            return None;
        }
        self.protocols
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(wanted))
    }

    /// All protocols' ids in document order.
    pub fn protocol_names(&self) -> Vec<&str> {
        self.protocols.iter().map(|p| p.id.as_str()).collect()
    }

    /// Total parameter definitions in this profile.
    pub fn parameter_count(&self) -> usize {
        self.protocols
            .iter()
            .map(LoggerProtocol::parameter_count)
            .sum()
    }

    /// Total trouble-code definitions in this profile.
    pub fn dtcode_count(&self) -> usize {
        self.protocols
            .iter()
            .map(LoggerProtocol::dtcode_count)
            .sum()
    }

    /// Iterate `(protocol, parameter)` pairs in document order.
    pub fn parameters(&self) -> impl Iterator<Item = (&LoggerProtocol, &LoggerParameter)> + '_ {
        self.protocols
            .iter()
            .flat_map(|p| p.parameters.iter().map(move |param| (p, param)))
    }

    /// Deterministic summary JSON for this profile.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("file_name".into(), Json::String(self.file_name.clone())),
            ("source_path".into(), Json::String(self.source_path.clone())),
            ("version".into(), Json::String(self.version.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
            (
                "protocols_total".into(),
                Json::Number(self.protocols.len() as f64),
            ),
            (
                "parameters_total".into(),
                Json::Number(self.parameter_count() as f64),
            ),
            (
                "dtcodes_total".into(),
                Json::Number(self.dtcode_count() as f64),
            ),
            (
                "protocols".into(),
                Json::Array(
                    self.protocols
                        .iter()
                        .map(LoggerProtocol::summary_json)
                        .collect(),
                ),
            ),
        ])
    }
}

/// One DBC file under `extras/can` with explicit parse status.
#[derive(Clone, Debug, PartialEq)]
pub struct DbcCorpusFile {
    pub source_path: String,
    pub license: String,
    pub vehicle_verified: bool,
    pub database: DbcDatabase,
    pub error: Option<String>,
    pub messages: usize,
    pub signals: usize,
}

impl DbcCorpusFile {
    /// True when the DBC parsed successfully.
    pub fn parsed(&self) -> bool {
        self.error.is_none()
    }

    /// Deterministic summary JSON for this DBC file.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("source_path".into(), Json::String(self.source_path.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
            ("parsed".into(), Json::Bool(self.parsed())),
            ("messages".into(), Json::Number(self.messages as f64)),
            ("signals".into(), Json::Number(self.signals as f64)),
            (
                "error".into(),
                self.error
                    .as_ref()
                    .map_or(Json::Null, |e| Json::String(e.clone())),
            ),
        ])
    }
}

/// Summary of one `extras/can/*.json` dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanJsonSummary {
    pub source_path: String,
    pub license: String,
    pub vehicle_verified: bool,
    pub roms: usize,
    pub ids: usize,
    pub signals: usize,
    pub groups: usize,
    pub error: Option<String>,
}

impl CanJsonSummary {
    /// Deterministic summary JSON.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("source_path".into(), Json::String(self.source_path.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
            ("parsed".into(), Json::Bool(self.error.is_none())),
            ("roms".into(), Json::Number(self.roms as f64)),
            ("ids".into(), Json::Number(self.ids as f64)),
            ("signals".into(), Json::Number(self.signals as f64)),
            ("groups".into(), Json::Number(self.groups as f64)),
            (
                "error".into(),
                self.error
                    .as_ref()
                    .map_or(Json::Null, |e| Json::String(e.clone())),
            ),
        ])
    }
}

/// Summary of one `extras/can/*.csv` RAM address table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanCsvSummary {
    pub source_path: String,
    pub license: String,
    pub vehicle_verified: bool,
    pub rows: usize,
    pub columns: usize,
    pub rom_columns: usize,
    pub malformed_rows: usize,
    pub error: Option<String>,
}

impl CanCsvSummary {
    /// Deterministic summary JSON.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("source_path".into(), Json::String(self.source_path.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
            ("parsed".into(), Json::Bool(self.error.is_none())),
            ("rows".into(), Json::Number(self.rows as f64)),
            ("columns".into(), Json::Number(self.columns as f64)),
            ("rom_columns".into(), Json::Number(self.rom_columns as f64)),
            (
                "malformed_rows".into(),
                Json::Number(self.malformed_rows as f64),
            ),
            (
                "error".into(),
                self.error
                    .as_ref()
                    .map_or(Json::Null, |e| Json::String(e.clone())),
            ),
        ])
    }
}

/// Provenance metadata read from the corpus `manifest.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusManifestInfo {
    pub repository: String,
    pub branch: String,
    pub commit: String,
    pub tree_sha: String,
    pub license: String,
    pub license_verified: bool,
    pub declared_files: usize,
    pub declared_bytes: u64,
}

impl CorpusManifestInfo {
    /// Deterministic summary JSON.
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("repository".into(), Json::String(self.repository.clone())),
            ("branch".into(), Json::String(self.branch.clone())),
            ("commit".into(), Json::String(self.commit.clone())),
            ("tree_sha".into(), Json::String(self.tree_sha.clone())),
            ("license".into(), Json::String(self.license.clone())),
            ("license_verified".into(), Json::Bool(self.license_verified)),
            (
                "declared_files".into(),
                Json::Number(self.declared_files as f64),
            ),
            (
                "declared_bytes".into(),
                Json::Number(self.declared_bytes as f64),
            ),
        ])
    }
}

/// Parameter lookup hit with source context.
#[derive(Clone, Copy, Debug)]
pub struct LoggerParameterMatch<'a> {
    pub profile_name: &'a str,
    pub file_name: &'a str,
    pub protocol_id: &'a str,
    pub parameter: &'a LoggerParameter,
}

/// DBC message lookup hit with source context.
#[derive(Clone, Copy, Debug)]
pub struct DbcMessageMatch<'a> {
    pub source_path: &'a str,
    pub message: &'a DbcMessage,
}

/// DBC signal lookup hit with source context.
#[derive(Clone, Copy, Debug)]
pub struct DbcSignalMatch<'a> {
    pub source_path: &'a str,
    pub message: &'a DbcMessage,
    pub signal: &'a DbcSignal,
}

/// Trouble-code lookup hit with source context.
#[derive(Clone, Copy, Debug)]
pub struct DtcMatch<'a> {
    pub profile_name: &'a str,
    pub file_name: &'a str,
    pub protocol_id: &'a str,
    pub dtc: &'a DtcDefinition,
}

/// All parsed Subaru DIT corpus records plus provenance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubaruDitCatalog {
    /// Resolved corpus directory path.
    pub root: String,
    pub manifest: Option<CorpusManifestInfo>,
    /// True when the local `LICENSE` text matches GPL-3.0 and a present
    /// manifest also agrees.
    pub license_verified: bool,
    pub profiles: Vec<LoggerProfile>,
    pub dbc_files: Vec<DbcCorpusFile>,
    pub can_json: Vec<CanJsonSummary>,
    pub can_csv: Vec<CanCsvSummary>,
}

impl SubaruDitCatalog {
    /// True when no logger/DBC/JSON/CSV records were loaded.
    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
            && self.dbc_files.is_empty()
            && self.can_json.is_empty()
            && self.can_csv.is_empty()
    }

    /// Logger profile names (in deterministic file order).
    pub fn profile_names(&self) -> Vec<&str> {
        self.profiles.iter().map(|p| p.name.as_str()).collect()
    }

    /// Protocol definitions across all profiles.
    pub fn protocol_count(&self) -> usize {
        self.profiles.iter().map(|p| p.protocols.len()).sum()
    }

    /// Transport module (ECU addressing) definitions across all protocols.
    pub fn module_count(&self) -> usize {
        self.profiles
            .iter()
            .flat_map(|p| p.protocols.iter())
            .map(LoggerProtocol::module_count)
            .sum()
    }

    /// Parameter definitions across all logger profiles.
    pub fn parameter_count(&self) -> usize {
        self.profiles
            .iter()
            .map(LoggerProfile::parameter_count)
            .sum()
    }

    /// Parameter address entries across all logger profiles.
    pub fn parameter_address_count(&self) -> usize {
        self.profiles
            .iter()
            .flat_map(|p| p.protocols.iter())
            .map(LoggerProtocol::parameter_address_count)
            .sum()
    }

    /// Conversion formulas across all logger profiles.
    pub fn conversion_count(&self) -> usize {
        self.profiles
            .iter()
            .flat_map(|p| p.protocols.iter())
            .map(LoggerProtocol::conversion_count)
            .sum()
    }

    /// Trouble-code definitions across all logger profiles.
    pub fn dtcode_count(&self) -> usize {
        self.profiles.iter().map(LoggerProfile::dtcode_count).sum()
    }

    /// Learning ECU blocks across all logger profiles.
    pub fn learning_ecu_count(&self) -> usize {
        self.profiles
            .iter()
            .flat_map(|p| p.protocols.iter())
            .map(LoggerProtocol::learning_ecu_count)
            .sum()
    }

    /// Unique ECU/ROM IDs across parameter addresses and learning blocks.
    pub fn ecu_ids(&self) -> BTreeSet<&str> {
        let mut ids = BTreeSet::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                ids.extend(protocol.ecu_ids());
            }
        }
        ids
    }

    /// All OBD mode-01 PID parameter hits.
    pub fn obd_pid_parameters(&self) -> Vec<LoggerParameterMatch<'_>> {
        let mut hits = Vec::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                for parameter in &protocol.parameters {
                    if parameter.kind == ProtocolKind::Obd && parameter.obd_pid().is_some() {
                        hits.push(LoggerParameterMatch {
                            profile_name: &profile.name,
                            file_name: &profile.file_name,
                            protocol_id: &protocol.id,
                            parameter,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Unique OBD mode-01 PID numbers in the corpus.
    pub fn unique_obd_pids(&self) -> BTreeSet<u16> {
        self.obd_pid_parameters()
            .into_iter()
            .filter_map(|hit| hit.parameter.obd_pid())
            .collect()
    }

    /// Parsed DBC files / DBC files total.
    pub fn dbc_parsed_count(&self) -> usize {
        self.dbc_files.iter().filter(|f| f.parsed()).count()
    }

    /// DBC files whose parse failed (recorded explicitly).
    pub fn dbc_failed_count(&self) -> usize {
        self.dbc_files.iter().filter(|f| !f.parsed()).count()
    }

    /// Total DBC messages across successfully parsed DBC files.
    pub fn dbc_message_count(&self) -> usize {
        self.dbc_files.iter().map(|f| f.messages).sum()
    }

    /// Total DBC signals across successfully parsed DBC files.
    pub fn dbc_signal_count(&self) -> usize {
        self.dbc_files.iter().map(|f| f.signals).sum()
    }

    /// Find a logger profile by name, file name or source path
    /// (case-insensitive).
    pub fn lookup_profile(&self, query: &str) -> Option<&LoggerProfile> {
        let wanted = query.trim();
        if wanted.is_empty() {
            return None;
        }
        self.profiles.iter().find(|profile| {
            profile.name.eq_ignore_ascii_case(wanted)
                || profile.file_name.eq_ignore_ascii_case(wanted)
                || profile.source_path.eq_ignore_ascii_case(wanted)
        })
    }

    /// Exact (case-insensitive) parameter lookup by id or name.
    pub fn lookup_parameter(&self, query: &str) -> Vec<LoggerParameterMatch<'_>> {
        let wanted = query.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                for parameter in &protocol.parameters {
                    if parameter.id.eq_ignore_ascii_case(wanted)
                        || parameter.name.eq_ignore_ascii_case(wanted)
                    {
                        hits.push(LoggerParameterMatch {
                            profile_name: &profile.name,
                            file_name: &profile.file_name,
                            protocol_id: &protocol.id,
                            parameter,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Substring search over parameter ids, names and descriptions
    /// (case-insensitive; empty query yields no hits).
    pub fn search_parameters(&self, query: &str) -> Vec<LoggerParameterMatch<'_>> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                for parameter in &protocol.parameters {
                    if parameter.id.to_ascii_lowercase().contains(&needle)
                        || parameter.name.to_ascii_lowercase().contains(&needle)
                        || parameter.description.to_ascii_lowercase().contains(&needle)
                    {
                        hits.push(LoggerParameterMatch {
                            profile_name: &profile.name,
                            file_name: &profile.file_name,
                            protocol_id: &protocol.id,
                            parameter,
                        });
                    }
                }
            }
        }
        hits
    }

    /// OBD mode-01 PID lookup (e.g. `0x0C` -> engine speed parameters).
    pub fn lookup_pid(&self, pid: u16) -> Vec<LoggerParameterMatch<'_>> {
        self.obd_pid_parameters()
            .into_iter()
            .filter(|hit| hit.parameter.obd_pid() == Some(pid))
            .collect()
    }

    /// Parameters carrying an address for the given ECU/ROM ID
    /// (case-insensitive).
    pub fn parameters_for_ecu_id(&self, ecu_id: &str) -> Vec<LoggerParameterMatch<'_>> {
        let wanted = ecu_id.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                for parameter in &protocol.parameters {
                    if parameter.addresses.iter().any(|address| {
                        address
                            .ecu_ids
                            .iter()
                            .any(|id| id.eq_ignore_ascii_case(wanted))
                    }) {
                        hits.push(LoggerParameterMatch {
                            profile_name: &profile.name,
                            file_name: &profile.file_name,
                            protocol_id: &protocol.id,
                            parameter,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Trouble-code lookup by code string (exact, case-insensitive).
    pub fn lookup_dtc(&self, code: &str) -> Vec<DtcMatch<'_>> {
        let wanted = code.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for profile in &self.profiles {
            for protocol in &profile.protocols {
                for dtc in &protocol.dtcodes {
                    if dtc.code.eq_ignore_ascii_case(wanted) {
                        hits.push(DtcMatch {
                            profile_name: &profile.name,
                            file_name: &profile.file_name,
                            protocol_id: &protocol.id,
                            dtc,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Exact DBC message lookup by message name (case-insensitive) or frame
    /// id (`256`, `0x100`, `0D0`).
    pub fn lookup_dbc_message(&self, query: &str) -> Vec<DbcMessageMatch<'_>> {
        let wanted = query.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for file in &self.dbc_files {
            for message in &file.database.messages {
                if message.name.eq_ignore_ascii_case(wanted) || dbc_id_matches(wanted, message.id) {
                    hits.push(DbcMessageMatch {
                        source_path: &file.source_path,
                        message,
                    });
                }
            }
        }
        hits
    }

    /// Substring search over DBC message names (case-insensitive).
    pub fn search_dbc_messages(&self, query: &str) -> Vec<DbcMessageMatch<'_>> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for file in &self.dbc_files {
            for message in &file.database.messages {
                if message.name.to_ascii_lowercase().contains(&needle) {
                    hits.push(DbcMessageMatch {
                        source_path: &file.source_path,
                        message,
                    });
                }
            }
        }
        hits
    }

    /// Exact DBC signal lookup by signal name (case-insensitive).
    pub fn lookup_dbc_signal(&self, query: &str) -> Vec<DbcSignalMatch<'_>> {
        let wanted = query.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for file in &self.dbc_files {
            for message in &file.database.messages {
                for signal in &message.signals {
                    if signal.name.eq_ignore_ascii_case(wanted) {
                        hits.push(DbcSignalMatch {
                            source_path: &file.source_path,
                            message,
                            signal,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Substring search over DBC signal names (case-insensitive).
    pub fn search_dbc_signals(&self, query: &str) -> Vec<DbcSignalMatch<'_>> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for file in &self.dbc_files {
            for message in &file.database.messages {
                for signal in &message.signals {
                    if signal.name.to_ascii_lowercase().contains(&needle) {
                        hits.push(DbcSignalMatch {
                            source_path: &file.source_path,
                            message,
                            signal,
                        });
                    }
                }
            }
        }
        hits
    }

    /// Deterministic summary JSON (counts, per-file summaries, provenance).
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("schema".into(), Json::String(SUBARU_DIT_SCHEMA.into())),
            ("source".into(), Json::String(SUBARU_DIT_SOURCE_REPO.into())),
            ("root".into(), Json::String(self.root.clone())),
            ("license".into(), Json::String(SUBARU_DIT_LICENSE.into())),
            ("license_verified".into(), Json::Bool(self.license_verified)),
            ("vehicle_verified".into(), Json::Bool(VEHICLE_VERIFIED)),
            ("read_only".into(), Json::Bool(true)),
            (
                "profiles_total".into(),
                Json::Number(self.profiles.len() as f64),
            ),
            (
                "protocols_total".into(),
                Json::Number(self.protocol_count() as f64),
            ),
            (
                "modules_total".into(),
                Json::Number(self.module_count() as f64),
            ),
            (
                "parameters_total".into(),
                Json::Number(self.parameter_count() as f64),
            ),
            (
                "parameter_addresses_total".into(),
                Json::Number(self.parameter_address_count() as f64),
            ),
            (
                "conversions_total".into(),
                Json::Number(self.conversion_count() as f64),
            ),
            (
                "dtcodes_total".into(),
                Json::Number(self.dtcode_count() as f64),
            ),
            (
                "learning_ecus_total".into(),
                Json::Number(self.learning_ecu_count() as f64),
            ),
            (
                "ecu_ids_total".into(),
                Json::Number(self.ecu_ids().len() as f64),
            ),
            (
                "obd_pid_parameters_total".into(),
                Json::Number(self.obd_pid_parameters().len() as f64),
            ),
            (
                "obd_pids_unique_total".into(),
                Json::Number(self.unique_obd_pids().len() as f64),
            ),
            ("did_definitions_total".into(), Json::Number(0.0)),
            (
                "dbc_files_total".into(),
                Json::Number(self.dbc_files.len() as f64),
            ),
            (
                "dbc_parsed_total".into(),
                Json::Number(self.dbc_parsed_count() as f64),
            ),
            (
                "dbc_failed_total".into(),
                Json::Number(self.dbc_failed_count() as f64),
            ),
            (
                "dbc_messages_total".into(),
                Json::Number(self.dbc_message_count() as f64),
            ),
            (
                "dbc_signals_total".into(),
                Json::Number(self.dbc_signal_count() as f64),
            ),
            (
                "can_json_files_total".into(),
                Json::Number(self.can_json.len() as f64),
            ),
            (
                "can_csv_files_total".into(),
                Json::Number(self.can_csv.len() as f64),
            ),
            (
                "profile_names".into(),
                Json::Array(
                    self.profiles
                        .iter()
                        .map(|p| Json::String(p.name.clone()))
                        .collect(),
                ),
            ),
            (
                "profiles".into(),
                Json::Array(
                    self.profiles
                        .iter()
                        .map(LoggerProfile::summary_json)
                        .collect(),
                ),
            ),
            (
                "dbc_files".into(),
                Json::Array(
                    self.dbc_files
                        .iter()
                        .map(DbcCorpusFile::summary_json)
                        .collect(),
                ),
            ),
            (
                "can_json".into(),
                Json::Array(
                    self.can_json
                        .iter()
                        .map(CanJsonSummary::summary_json)
                        .collect(),
                ),
            ),
            (
                "can_csv".into(),
                Json::Array(
                    self.can_csv
                        .iter()
                        .map(CanCsvSummary::summary_json)
                        .collect(),
                ),
            ),
            (
                "manifest".into(),
                self.manifest
                    .as_ref()
                    .map_or(Json::Null, CorpusManifestInfo::summary_json),
            ),
        ])
    }
}

/// Helper matching the other corpus loaders: compact deterministic summary.
pub fn summary_json_string(catalog: &SubaruDitCatalog) -> String {
    json::stringify(&catalog.summary_json())
}

/// Resolve a corpus directory from a data root (`data`) or the corpus
/// directory itself (`data/global/subaru-dit-defs`).
fn resolve_subaru_dit_dir(root: &str) -> Option<PathBuf> {
    let path = Path::new(root);
    if !path.is_dir() {
        return None;
    }
    let is_named_corpus = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == CORPUS_DIR_NAME);
    if is_corpus_dir(path) || is_named_corpus {
        return Some(path.to_path_buf());
    }
    [
        path.join("global").join(CORPUS_DIR_NAME),
        path.join("data").join("global").join(CORPUS_DIR_NAME),
    ]
    .into_iter()
    .find(|candidate| candidate.is_dir())
}

fn is_corpus_dir(dir: &Path) -> bool {
    dir.join("logger").is_dir()
        || dir.join("extras").join("can").is_dir()
        || dir.join("manifest.json").is_file()
}

/// Load the Subaru DIT corpus from `data_root` (`data` or the corpus
/// directory). Errors if the corpus is absent.
pub fn load_subaru_dit(data_root: &str) -> Result<SubaruDitCatalog> {
    let dir = resolve_subaru_dit_dir(data_root).ok_or_else(|| {
        Error::Io(format!(
            "Subaru DIT corpus not found under {data_root} (run tools/fetch_subaru_dit.py first)"
        ))
    })?;
    load_subaru_dit_dir(&dir)
}

/// Like [`load_subaru_dit`], but returns `Ok(None)` when the corpus is absent
/// (clean checkout without gitignored `data/`).
pub fn load_subaru_dit_if_present(data_root: &str) -> Result<Option<SubaruDitCatalog>> {
    match resolve_subaru_dit_dir(data_root) {
        None => Ok(None),
        Some(dir) => load_subaru_dit_dir(&dir).map(Some),
    }
}

fn load_subaru_dit_dir(dir: &Path) -> Result<SubaruDitCatalog> {
    let root = dir.to_string_lossy().replace('\\', "/");
    let manifest = if dir.join("manifest.json").is_file() {
        let text = read_text(&dir.join("manifest.json"))?;
        Some(parse_manifest(&text, "manifest.json")?)
    } else {
        None
    };
    let local_license_ok = license_file_verified(&dir.join("LICENSE"));
    let manifest_license_ok = manifest
        .as_ref()
        .is_none_or(|m| m.license == SUBARU_DIT_LICENSE && m.license_verified);
    let catalog = SubaruDitCatalog {
        root,
        manifest,
        license_verified: local_license_ok && manifest_license_ok,
        ..Default::default()
    };
    let mut catalog = catalog;

    // Logger XML definitions.
    let logger_dir = dir.join("logger");
    for path in collect_files_with_ext(&logger_dir, "xml")? {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let rel = format!("logger/{file_name}");
        let text = read_text(&path)?;
        let profile = parse_logger_profile(&text, &rel)?;
        catalog.profiles.push(profile);
    }

    // DBC dictionaries (explicitly tolerate parse errors per file).
    let can_dir = dir.join("extras").join("can");
    for path in collect_files_with_ext(&can_dir, "dbc")? {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let source_path = format!("extras/can/{file_name}");
        let parsed = read_text(&path).and_then(|text| {
            DbcDatabase::parse(&text).map_err(|e| Error::Protocol(format!("{source_path}: {e}")))
        });
        catalog.dbc_files.push(match parsed {
            Ok(database) => {
                let messages = database.messages.len();
                let signals = database
                    .messages
                    .iter()
                    .map(|m| m.signals.len())
                    .sum::<usize>();
                DbcCorpusFile {
                    source_path,
                    license: SUBARU_DIT_LICENSE.to_string(),
                    vehicle_verified: VEHICLE_VERIFIED,
                    database,
                    error: None,
                    messages,
                    signals,
                }
            }
            Err(error) => DbcCorpusFile {
                source_path,
                license: SUBARU_DIT_LICENSE.to_string(),
                vehicle_verified: VEHICLE_VERIFIED,
                database: DbcDatabase::default(),
                error: Some(error.to_string()),
                messages: 0,
                signals: 0,
            },
        });
    }

    // Optional JSON dictionaries (summary counts; errors recorded explicitly).
    for path in collect_files_with_ext(&can_dir, "json")? {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let source_path = format!("extras/can/{file_name}");
        let summary = read_text(&path)
            .and_then(|text| parse_can_json_summary(&text, &source_path))
            .unwrap_or_else(|error| CanJsonSummary {
                source_path: source_path.clone(),
                license: SUBARU_DIT_LICENSE.to_string(),
                vehicle_verified: VEHICLE_VERIFIED,
                roms: 0,
                ids: 0,
                signals: 0,
                groups: 0,
                error: Some(error.to_string()),
            });
        catalog.can_json.push(summary);
    }

    // Optional CSV RAM tables (summary counts; errors recorded explicitly).
    for path in collect_files_with_ext(&can_dir, "csv")? {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let source_path = format!("extras/can/{file_name}");
        let summary = read_text(&path)
            .and_then(|text| parse_can_csv_summary(&text, &source_path))
            .unwrap_or_else(|error| CanCsvSummary {
                source_path: source_path.clone(),
                license: SUBARU_DIT_LICENSE.to_string(),
                vehicle_verified: VEHICLE_VERIFIED,
                rows: 0,
                columns: 0,
                rom_columns: 0,
                malformed_rows: 0,
                error: Some(error.to_string()),
            });
        catalog.can_csv.push(summary);
    }

    catalog
        .profiles
        .sort_by(|a, b| a.source_path.cmp(&b.source_path));
    catalog
        .dbc_files
        .sort_by(|a, b| a.source_path.cmp(&b.source_path));
    catalog
        .can_json
        .sort_by(|a, b| a.source_path.cmp(&b.source_path));
    catalog
        .can_csv
        .sort_by(|a, b| a.source_path.cmp(&b.source_path));

    if catalog.is_empty() {
        return Err(Error::Protocol(format!(
            "Subaru DIT corpus has no logger XML or extras/can files: {}",
            catalog.root
        )));
    }
    Ok(catalog)
}

fn collect_files_with_ext(dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let entries =
        fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let matches_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext));
        if matches_ext {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn license_file_verified(path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => {
            text.contains("GNU GENERAL PUBLIC LICENSE")
                && text.contains("Version 3")
                && text.contains("29 June 2007")
        }
        Err(_) => false,
    }
}

fn opt_u32_json(value: Option<u32>) -> Json {
    value.map_or(Json::Null, |v| Json::Number(v as f64))
}

fn required_attr(element: &Element, name: &str, context: &str) -> Result<String> {
    let value = element.attr(name).map(str::trim).unwrap_or("");
    if value.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: <{}> missing '{name}' attribute",
            element.name
        )));
    }
    Ok(value.to_string())
}

fn optional_attr(element: &Element, name: &str) -> Option<String> {
    element
        .attr(name)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
}

fn optional_u32_attr(element: &Element, name: &str, context: &str) -> Result<Option<u32>> {
    match optional_attr(element, name) {
        None => Ok(None),
        Some(raw) => raw.parse::<u32>().map(Some).map_err(|_| {
            Error::Protocol(format!(
                "{context}: <{}> invalid {name} '{raw}'",
                element.name
            ))
        }),
    }
}

fn parse_bool_attr(element: &Element, name: &str, context: &str) -> Result<bool> {
    match optional_attr(element, name) {
        None => Ok(false),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(true),
            "false" | "0" | "no" => Ok(false),
            _ => Err(Error::Protocol(format!(
                "{context}: <{}> invalid boolean {name} '{raw}'",
                element.name
            ))),
        },
    }
}

fn parse_logger_profile(input: &str, source_path: &str) -> Result<LoggerProfile> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = xml::parse(text).map_err(|e| Error::Protocol(format!("{source_path}: {e}")))?;
    if root.name != "logger" {
        return Err(Error::Protocol(format!(
            "{source_path}: expected <logger> root, found <{}>",
            root.name
        )));
    }
    let version = root.attr("version").unwrap_or("").trim().to_string();
    let mut protocols = Vec::new();
    for protocols_element in root.children_named("protocols") {
        for protocol_element in protocols_element.children_named("protocol") {
            protocols.push(parse_protocol(protocol_element, source_path)?);
        }
    }
    if protocols.is_empty() {
        return Err(Error::Protocol(format!(
            "{source_path}: logger definition has no <protocol> elements"
        )));
    }
    let file_name = Path::new(source_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(source_path)
        .to_string();
    let name = Path::new(&file_name)
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or(&file_name)
        .to_string();
    Ok(LoggerProfile {
        name,
        file_name,
        source_path: source_path.to_string(),
        version,
        license: SUBARU_DIT_LICENSE.to_string(),
        vehicle_verified: VEHICLE_VERIFIED,
        protocols,
    })
}

fn parse_protocol(element: &Element, source_path: &str) -> Result<LoggerProtocol> {
    let id = required_attr(element, "id", source_path)?;
    let context = format!("{source_path}: protocol {id}");
    let kind = ProtocolKind::from_id(&id);
    let baud = optional_u32_attr(element, "baud", &context)?;
    let data_bits = optional_u32_attr(element, "databits", &context)?;
    let stop_bits = optional_u32_attr(element, "stopbits", &context)?;
    let parity = optional_u32_attr(element, "parity", &context)?;
    let connect_timeout_ms = optional_u32_attr(element, "connect_timeout", &context)?;
    let send_timeout_ms = optional_u32_attr(element, "send_timeout", &context)?;

    let mut transports = Vec::new();
    for transports_element in element.children_named("transports") {
        for transport_element in transports_element.children_named("transport") {
            transports.push(parse_transport(transport_element, &context)?);
        }
    }

    let mut parameters = Vec::new();
    for container in element.children_named("ecuparams") {
        for parameter_element in container.children_named("ecuparam") {
            parameters.push(parse_parameter(parameter_element, kind, &context)?);
        }
    }
    for container in element.children_named("parameters") {
        for parameter_element in container.children_named("parameter") {
            parameters.push(parse_parameter(parameter_element, kind, &context)?);
        }
    }

    let mut dtcodes = Vec::new();
    for container in element.children_named("dtcodes") {
        for dtc_element in container.children_named("dtcode") {
            dtcodes.push(parse_dtc(dtc_element, &context)?);
        }
    }

    let mut learning_ecus = Vec::new();
    for container in element.children_named("learning") {
        for learning_element in container.children_named("learningecu") {
            learning_ecus.push(parse_learning_ecu(learning_element, &context)?);
        }
    }

    Ok(LoggerProtocol {
        id,
        kind,
        baud,
        data_bits,
        stop_bits,
        parity,
        connect_timeout_ms,
        send_timeout_ms,
        transports,
        parameters,
        dtcodes,
        learning_ecus,
    })
}

fn parse_transport(element: &Element, context: &str) -> Result<LoggerTransport> {
    let id = optional_attr(element, "id").unwrap_or_default();
    let name = optional_attr(element, "name").unwrap_or_default();
    let description = optional_attr(element, "desc").unwrap_or_default();
    let transport_context = format!(
        "{context}: transport {}",
        if id.is_empty() { "?" } else { id.as_str() }
    );
    let mut modules = Vec::new();
    for module_element in element.children_named("module") {
        let module_id = required_attr(module_element, "id", &transport_context)?;
        let address = required_attr(module_element, "address", &transport_context)?;
        let tester = optional_attr(module_element, "tester");
        let description = optional_attr(module_element, "desc").unwrap_or_default();
        let fast_poll = parse_bool_attr(module_element, "fastpoll", &transport_context)?;
        modules.push(LoggerModule {
            id: module_id,
            address,
            tester,
            description,
            fast_poll,
        });
    }
    Ok(LoggerTransport {
        id,
        name,
        description,
        modules,
    })
}

fn parse_parameter(
    element: &Element,
    kind: ProtocolKind,
    context: &str,
) -> Result<LoggerParameter> {
    let id = required_attr(element, "id", context)?;
    let parameter_context = format!("{context}: parameter {id}");
    let name = required_attr(element, "name", &parameter_context)?;
    let description = optional_attr(element, "desc").unwrap_or_default();
    let target = optional_attr(element, "target");
    let ecu_byte_index = optional_u32_attr(element, "ecubyteindex", &parameter_context)?;
    let ecu_bit = optional_u32_attr(element, "ecubit", &parameter_context)?;

    let mut addresses = Vec::new();
    for address_element in element.children_named("address") {
        addresses.push(parse_address(address_element, &[], &parameter_context)?);
    }
    for ecu_element in element.children_named("ecu") {
        let ids_raw = required_attr(ecu_element, "id", &parameter_context)?;
        let ecu_ids: Vec<String> = ids_raw
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(String::from)
            .collect();
        if ecu_ids.is_empty() {
            return Err(Error::Protocol(format!(
                "{parameter_context}: <ecu> has no ECU ids"
            )));
        }
        for address_element in ecu_element.children_named("address") {
            addresses.push(parse_address(
                address_element,
                &ecu_ids,
                &parameter_context,
            )?);
        }
    }

    let mut conversions = Vec::new();
    for conversions_element in element.children_named("conversions") {
        for conversion_element in conversions_element.children_named("conversion") {
            conversions.push(parse_conversion(conversion_element));
        }
    }

    Ok(LoggerParameter {
        id,
        name,
        description,
        target,
        kind,
        ecu_byte_index,
        ecu_bit,
        addresses,
        conversions,
    })
}

fn parse_address(element: &Element, ecu_ids: &[String], context: &str) -> Result<ParameterAddress> {
    let address = element.text_trimmed().to_string();
    if address.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: <address> has no value"
        )));
    }
    let length = optional_u32_attr(element, "length", context)?;
    Ok(ParameterAddress {
        address,
        length,
        ecu_ids: ecu_ids.to_vec(),
    })
}

fn parse_conversion(element: &Element) -> Conversion {
    Conversion {
        units: optional_attr(element, "units").unwrap_or_default(),
        expr: optional_attr(element, "expr").unwrap_or_default(),
        format: optional_attr(element, "format").unwrap_or_default(),
        storage_type: optional_attr(element, "storagetype").unwrap_or_default(),
        endian: optional_attr(element, "endian"),
    }
}

fn parse_dtc(element: &Element, context: &str) -> Result<DtcDefinition> {
    let id = required_attr(element, "id", context)?;
    let dtc_context = format!("{context}: dtcode {id}");
    let name = required_attr(element, "name", &dtc_context)?;
    let code = optional_attr(element, "desc").unwrap_or_default();
    let mem_addr = optional_attr(element, "memaddr");
    let tmp_addr = optional_attr(element, "tmpaddr");
    let bit = optional_u32_attr(element, "bit", &dtc_context)?;
    Ok(DtcDefinition {
        id,
        name,
        code,
        mem_addr,
        tmp_addr,
        bit,
    })
}

fn parse_learning_ecu(element: &Element, context: &str) -> Result<LearningEcu> {
    let ids_raw = required_attr(element, "ids", context)?;
    let ecu_ids: Vec<String> = ids_raw
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(String::from)
        .collect();
    if ecu_ids.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: <learningecu> has no ECU ids"
        )));
    }
    let mut addresses: Vec<(String, String)> = element
        .attrs
        .iter()
        .filter(|(key, _)| key != "ids")
        .map(|(key, value)| (key.clone(), value.trim().to_string()))
        .collect();
    addresses.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(LearningEcu { ecu_ids, addresses })
}

fn parse_manifest(input: &str, source_name: &str) -> Result<CorpusManifestInfo> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| Error::Protocol(format!("{source_name}: {e}")))?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "{source_name}: expected JSON object"
        )));
    }
    let license_obj = root.get("license");
    let license = license_obj
        .and_then(|value| value.get("spdx"))
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    if license != SUBARU_DIT_LICENSE {
        return Err(Error::Protocol(format!(
            "{source_name}: unsupported license '{license}' (expected {SUBARU_DIT_LICENSE})"
        )));
    }
    let license_verified = matches!(
        license_obj.and_then(|value| value.get("verified")),
        Some(Json::Bool(true))
    );
    let selection = root.get("selection");
    let declared_files = selection
        .and_then(|value| value.get("files"))
        .and_then(Json::as_f64)
        .filter(|n| *n >= 0.0)
        .map(|n| n as usize)
        .unwrap_or(0);
    let declared_bytes = selection
        .and_then(|value| value.get("bytes"))
        .and_then(Json::as_f64)
        .filter(|n| *n >= 0.0)
        .map(|n| n as u64)
        .unwrap_or(0);
    Ok(CorpusManifestInfo {
        repository: root
            .get("repository")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        branch: root
            .get("branch")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        commit: root
            .get("commit")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        tree_sha: root
            .get("tree_sha")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string(),
        license,
        license_verified,
        declared_files,
        declared_bytes,
    })
}

fn parse_can_json_summary(input: &str, source_path: &str) -> Result<CanJsonSummary> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| Error::Protocol(format!("{source_path}: {e}")))?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(format!(
            "{source_path}: expected JSON object"
        )));
    }
    let roms = root
        .get("roms")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol(format!("{source_path}: missing 'roms' object")))?
        .len();
    let ids = root
        .get("ids")
        .and_then(Json::as_object)
        .ok_or_else(|| Error::Protocol(format!("{source_path}: missing 'ids' object")))?
        .len();
    let signals = root
        .get("signals")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol(format!("{source_path}: missing 'signals' array")))?
        .len();
    let groups = match root.get("groups") {
        None | Some(Json::Null) => 0,
        Some(value) => value
            .as_object()
            .map(|o| o.len())
            .or_else(|| value.as_array().map(|a| a.len()))
            .ok_or_else(|| {
                Error::Protocol(format!("{source_path}: 'groups' must be object or array"))
            })?,
    };
    Ok(CanJsonSummary {
        source_path: source_path.to_string(),
        license: SUBARU_DIT_LICENSE.to_string(),
        vehicle_verified: VEHICLE_VERIFIED,
        roms,
        ids,
        signals,
        groups,
        error: None,
    })
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => fields.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    fields.push(current);
    fields
}

fn parse_can_csv_summary(input: &str, source_path: &str) -> Result<CanCsvSummary> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let header_line = lines
        .next()
        .ok_or_else(|| Error::Protocol(format!("{source_path}: empty CSV (no header row)")))?;
    let header = split_csv_line(header_line);
    let columns = header.len();
    let has_known_columns = columns >= 3
        && header[0].trim().eq_ignore_ascii_case("id")
        && header[1].trim().eq_ignore_ascii_case("dir")
        && header[2].trim().eq_ignore_ascii_case("signal");
    let rom_columns = if has_known_columns {
        columns - 3
    } else {
        columns.saturating_sub(3)
    };
    let mut rows = 0usize;
    let mut malformed_rows = 0usize;
    for line in lines {
        if split_csv_line(line).len() == columns {
            rows += 1;
        } else {
            malformed_rows += 1;
        }
    }
    Ok(CanCsvSummary {
        source_path: source_path.to_string(),
        license: SUBARU_DIT_LICENSE.to_string(),
        vehicle_verified: VEHICLE_VERIFIED,
        rows,
        columns,
        rom_columns,
        malformed_rows,
        error: None,
    })
}

fn dbc_id_matches(query: &str, id: u32) -> bool {
    if query.is_empty() {
        return false;
    }
    if query.chars().all(|c| c.is_ascii_digit()) {
        return query.parse::<u32>().ok() == Some(id);
    }
    let hex = query
        .strip_prefix("0x")
        .or_else(|| query.strip_prefix("0X"))
        .unwrap_or(query);
    if query.starts_with("0x") || query.starts_with("0X") {
        return u32::from_str_radix(hex, 16).ok() == Some(id);
    }
    if query.chars().all(|c| c.is_ascii_hexdigit()) {
        return u32::from_str_radix(query, 16).ok() == Some(id);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "openlaunch-subaru-dit-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    const LICENSE_FIXTURE: &str = "GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n\nCopyright (C) 2007 Free Software Foundation, Inc.\n";

    const MANIFEST_FIXTURE: &str = r#"{
      "schema": 1,
      "repository": "https://github.com/Jengacat/subaru-dit-defs",
      "branch": "main",
      "commit": "0123456789abcdef0123456789abcdef01234567",
      "tree_sha": "1111111111111111111111111111111111111111",
      "license": {"spdx": "GPL-3.0", "verified": true},
      "provenance": {"local_reference_only": true, "vehicle_verified": false},
      "selection": {"files": 7, "bytes": 1234}
    }"#;

    const LOGGER_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<logger version="TEST-SUBUDS">
 <protocols>
  <protocol id="SH725XX" baud="500000" databits="8" stopbits="1" parity="0" connect_timeout="2000" send_timeout="55">
   <transports>
    <transport id="iso15765" name="CAN bus" desc="Fixture CAN">
     <module id="ecu" address="0x000007E8" desc="Engine" tester="0x000007E0" fastpoll="false"/>
    </transport>
   </transports>
   <ecuparams>
    <ecuparam id="E1" name="Boost Error" desc="Boost error" target="1">
     <ecu id="ECU1,ECU2">
      <address length="2">0xF8AB2A</address>
     </ecu>
     <ecu id="ECU3">
      <address length="2">0xF8AB2B</address>
     </ecu>
     <conversions>
      <conversion units="psi" expr="x/256" format="0.00" storagetype="uint16"/>
     </conversions>
    </ecuparam>
   </ecuparams>
   <dtcodes>
    <dtcode id="D001" name="P000A Intake Cam" desc="P000A" tmpaddr="0x00000A" memaddr="0x00000A" bit="0"/>
   </dtcodes>
   <learning>
    <learningecu ids="ECU1,ECU4" flkc="0xF814FE" dam="0xF812A8"/>
   </learning>
  </protocol>
  <protocol id="OBD" baud="500000" databits="8" stopbits="1" parity="0" connect_timeout="2000" send_timeout="55">
   <transports>
    <transport id="iso15765" name="CAN bus" desc="Fixture OBD">
     <module id="ecu" address="0x000007E8" desc="Engine" tester="0x000007E0" fastpoll="false"/>
    </transport>
   </transports>
   <parameters>
    <parameter id="O0C" name="Engine Speed (OBD)" desc="Engine Speed" ecubyteindex="9" ecubit="4" target="1">
     <address>0x0C</address>
     <conversions>
      <conversion units="rpm" expr="x/4" format="0" storagetype="uint16"/>
     </conversions>
    </parameter>
   </parameters>
  </protocol>
  <protocol id="SSM" baud="4800" databits="8" stopbits="1" parity="0" connect_timeout="2000" send_timeout="55">
   <transports>
    <transport id="iso15765" name="CAN bus" desc="Fixture SSM">
     <module id="ecu" address="0x000007E8" desc="Engine" tester="0x000007E0" fastpoll="false"/>
    </transport>
   </transports>
   <parameters>
    <parameter id="P8" name="Engine Speed" desc="Engine Speed" target="1">
     <address length="2">0x00000E</address>
     <conversions>
      <conversion units="rpm" expr="x/4" format="0" storagetype="uint16"/>
     </conversions>
    </parameter>
   </parameters>
  </protocol>
 </protocols>
</logger>
"#;

    const DBC_FIXTURE: &str = r#"VERSION "fixture"

NS_ :

BS_:

BU_: ECU

BO_ 256 Msg_A: 8 ECU
 SG_ Sig_A : 0|8@1+ (1,0) [0|255] "raw" ECU
"#;

    const JSON_FIXTURE: &str = r#"{
      "roms": {"ROM1": {"year": "2020"}},
      "ids": {"100": {"kind": 1, "dlc": 8}},
      "signals": [{"id": "0x100", "name": "sig"}],
      "groups": {"A": ["ROM1"]}
    }"#;

    const CSV_FIXTURE: &str = "id,dir,signal,ROM1,ROM2\n0x100,rx,sig,1,2\n0x101,rx,short,1\n";

    fn write_fixture_corpus(base: &Path) -> PathBuf {
        let corpus = base.join("global").join("subaru-dit-defs");
        fs::create_dir_all(corpus.join("logger")).unwrap();
        fs::create_dir_all(corpus.join("extras").join("can")).unwrap();
        fs::write(corpus.join("LICENSE"), LICENSE_FIXTURE).unwrap();
        fs::write(corpus.join("manifest.json"), MANIFEST_FIXTURE).unwrap();
        fs::write(
            corpus.join("logger").join("Test_Logger.xml"),
            LOGGER_FIXTURE,
        )
        .unwrap();
        fs::write(
            corpus.join("extras").join("can").join("Test_CAN.dbc"),
            DBC_FIXTURE,
        )
        .unwrap();
        fs::write(
            corpus.join("extras").join("can").join("Bad_CAN.dbc"),
            "BO_ notanid Broken: 8 ECU\n",
        )
        .unwrap();
        fs::write(
            corpus.join("extras").join("can").join("Test_CAN.json"),
            JSON_FIXTURE,
        )
        .unwrap();
        fs::write(
            corpus.join("extras").join("can").join("Test_RAM.csv"),
            CSV_FIXTURE,
        )
        .unwrap();
        corpus
    }

    #[test]
    fn parses_synthetic_fixture_and_exposes_lookups() {
        let base = temp_root("fixture");
        let corpus = write_fixture_corpus(&base);

        let catalog = load_subaru_dit_if_present(&base.to_string_lossy())
            .unwrap()
            .expect("fixture corpus present under data root");
        assert_eq!(catalog.root, corpus.to_string_lossy().replace('\\', "/"));
        assert!(catalog.license_verified);
        let manifest = catalog.manifest.as_ref().unwrap();
        assert_eq!(manifest.repository, SUBARU_DIT_SOURCE_REPO);
        assert_eq!(manifest.license, "GPL-3.0");
        assert!(manifest.license_verified);
        assert_eq!(manifest.declared_files, 7);
        assert_eq!(manifest.declared_bytes, 1234);
        // Direct corpus path resolves to the same records.
        let direct = load_subaru_dit(&corpus.to_string_lossy()).unwrap();
        assert_eq!(direct.profiles, catalog.profiles);
        assert_eq!(direct.dbc_files, catalog.dbc_files);
        assert_eq!(direct.can_json, catalog.can_json);
        assert_eq!(direct.can_csv, catalog.can_csv);

        assert_eq!(catalog.profile_names(), vec!["Test_Logger"]);
        let profile = catalog.lookup_profile("test_logger").unwrap();
        assert_eq!(profile.name, "Test_Logger");
        assert_eq!(profile.file_name, "Test_Logger.xml");
        assert_eq!(profile.source_path, "logger/Test_Logger.xml");
        assert_eq!(profile.version, "TEST-SUBUDS");
        assert_eq!(profile.license, "GPL-3.0");
        assert!(!profile.vehicle_verified);
        assert_eq!(profile.protocol_names(), vec!["SH725XX", "OBD", "SSM"]);
        assert_eq!(profile.parameter_count(), 3);
        assert_eq!(profile.dtcode_count(), 1);
        assert!(catalog.lookup_profile("").is_none());
        assert!(catalog.lookup_profile("missing").is_none());

        assert_eq!(catalog.protocol_count(), 3);
        assert_eq!(catalog.module_count(), 3);
        assert_eq!(catalog.parameter_count(), 3);
        assert_eq!(catalog.parameter_address_count(), 4);
        assert_eq!(catalog.conversion_count(), 3);
        assert_eq!(catalog.dtcode_count(), 1);
        assert_eq!(catalog.learning_ecu_count(), 1);
        assert_eq!(
            catalog.ecu_ids().into_iter().collect::<Vec<_>>(),
            vec!["ECU1", "ECU2", "ECU3", "ECU4"]
        );

        let subuds = profile.protocol("sh725xx").unwrap();
        assert_eq!(subuds.kind, ProtocolKind::Subuds);
        assert_eq!(subuds.baud, Some(500000));
        assert_eq!(subuds.data_bits, Some(8));
        assert_eq!(subuds.stop_bits, Some(1));
        assert_eq!(subuds.parity, Some(0));
        assert_eq!(subuds.connect_timeout_ms, Some(2000));
        assert_eq!(subuds.send_timeout_ms, Some(55));
        assert_eq!(subuds.module_count(), 1);
        let module = subuds.modules().next().unwrap();
        assert_eq!(module.id, "ecu");
        assert_eq!(module.address, "0x000007E8");
        assert_eq!(module.tester.as_deref(), Some("0x000007E0"));
        assert!(!module.fast_poll);
        let boost = &subuds.parameters[0];
        assert_eq!(boost.id, "E1");
        assert_eq!(boost.name, "Boost Error");
        assert_eq!(boost.addresses.len(), 2);
        assert_eq!(boost.addresses[0].address, "0xF8AB2A");
        assert_eq!(boost.addresses[0].length, Some(2));
        assert_eq!(
            boost.addresses[0].ecu_ids,
            vec!["ECU1".to_string(), "ECU2".to_string()]
        );
        assert_eq!(boost.conversions[0].units, "psi");
        assert_eq!(boost.unit_names(), vec!["psi"]);
        assert_eq!(subuds.dtcodes[0].code, "P000A");
        assert_eq!(subuds.dtcodes[0].bit, Some(0));
        assert_eq!(subuds.learning_ecus[0].ecu_ids.len(), 2);
        assert_eq!(
            subuds.learning_ecus[0].addresses,
            vec![
                ("dam".to_string(), "0xF812A8".to_string()),
                ("flkc".to_string(), "0xF814FE".to_string())
            ]
        );

        let obd = profile.protocol("OBD").unwrap();
        assert_eq!(obd.kind, ProtocolKind::Obd);
        assert_eq!(obd.parameters[0].obd_pid(), Some(0x0C));
        assert_eq!(obd.parameters[0].ecu_byte_index, Some(9));
        assert_eq!(obd.parameters[0].ecu_bit, Some(4));
        let ssm = profile.protocol("SSM").unwrap();
        assert_eq!(ssm.kind, ProtocolKind::Ssm);
        assert_eq!(ssm.parameters[0].obd_pid(), None);

        // Parameter search / PID / ECU lookups.
        assert_eq!(catalog.lookup_parameter("p8").len(), 1);
        assert_eq!(catalog.lookup_parameter("Engine Speed").len(), 1);
        assert_eq!(catalog.search_parameters("engine speed").len(), 2);
        assert_eq!(catalog.search_parameters("boost").len(), 1);
        assert!(catalog.search_parameters("  ").is_empty());
        let pid_hits = catalog.lookup_pid(0x0C);
        assert_eq!(pid_hits.len(), 1);
        assert_eq!(pid_hits[0].parameter.id, "O0C");
        assert_eq!(pid_hits[0].protocol_id, "OBD");
        assert_eq!(pid_hits[0].file_name, "Test_Logger.xml");
        assert_eq!(catalog.obd_pid_parameters().len(), 1);
        assert_eq!(
            catalog.unique_obd_pids().into_iter().collect::<Vec<_>>(),
            vec![0x0C]
        );
        let ecu_hits = catalog.parameters_for_ecu_id("ecu2");
        assert_eq!(ecu_hits.len(), 1);
        assert_eq!(ecu_hits[0].parameter.id, "E1");
        assert!(catalog.parameters_for_ecu_id("").is_empty());
        let dtc_hits = catalog.lookup_dtc("p000a");
        assert_eq!(dtc_hits.len(), 1);
        assert_eq!(dtc_hits[0].dtc.id, "D001");

        // DBC: good file parsed, bad file explicitly tolerated/recorded.
        assert_eq!(catalog.dbc_files.len(), 2);
        assert_eq!(catalog.dbc_parsed_count(), 1);
        assert_eq!(catalog.dbc_failed_count(), 1);
        assert_eq!(catalog.dbc_message_count(), 1);
        assert_eq!(catalog.dbc_signal_count(), 1);
        let good = catalog
            .dbc_files
            .iter()
            .find(|f| f.source_path == "extras/can/Test_CAN.dbc")
            .unwrap();
        assert!(good.parsed());
        assert!(good.error.is_none());
        assert_eq!(good.license, "GPL-3.0");
        assert!(!good.vehicle_verified);
        let bad = catalog
            .dbc_files
            .iter()
            .find(|f| f.source_path == "extras/can/Bad_CAN.dbc")
            .unwrap();
        assert!(!bad.parsed());
        assert!(bad
            .error
            .as_ref()
            .is_some_and(|e| e.contains("Bad_CAN.dbc")));
        let msg_hits = catalog.lookup_dbc_message("msg_a");
        assert_eq!(msg_hits.len(), 1);
        assert_eq!(msg_hits[0].source_path, "extras/can/Test_CAN.dbc");
        assert_eq!(msg_hits[0].message.id, 256);
        assert_eq!(catalog.lookup_dbc_message("256").len(), 1);
        assert_eq!(catalog.lookup_dbc_message("0x100").len(), 1);
        assert_eq!(catalog.lookup_dbc_message("100").len(), 0);
        assert_eq!(catalog.search_dbc_messages("msg").len(), 1);
        let sig_hits = catalog.lookup_dbc_signal("sig_a");
        assert_eq!(sig_hits.len(), 1);
        assert_eq!(sig_hits[0].message.name, "Msg_A");
        assert_eq!(catalog.search_dbc_signals("sig").len(), 1);

        // Optional extras summaries.
        assert_eq!(catalog.can_json.len(), 1);
        let json_summary = &catalog.can_json[0];
        assert_eq!(json_summary.source_path, "extras/can/Test_CAN.json");
        assert_eq!(
            (
                json_summary.roms,
                json_summary.ids,
                json_summary.signals,
                json_summary.groups
            ),
            (1, 1, 1, 1)
        );
        assert!(json_summary.error.is_none());
        assert_eq!(catalog.can_csv.len(), 1);
        let csv_summary = &catalog.can_csv[0];
        assert_eq!(csv_summary.source_path, "extras/can/Test_RAM.csv");
        assert_eq!(
            (
                csv_summary.rows,
                csv_summary.columns,
                csv_summary.rom_columns,
                csv_summary.malformed_rows
            ),
            (1, 5, 2, 1)
        );
        assert!(csv_summary.error.is_none());

        // Summary JSON is deterministic and carries provenance flags.
        let summary = catalog.summary_json();
        let text = summary_json_string(&catalog);
        assert_eq!(text, summary_json_string(&catalog));
        assert_eq!(
            summary.get("schema").and_then(Json::as_str),
            Some(SUBARU_DIT_SCHEMA)
        );
        assert_eq!(
            summary.get("source").and_then(Json::as_str),
            Some(SUBARU_DIT_SOURCE_REPO)
        );
        assert_eq!(
            summary.get("license").and_then(Json::as_str),
            Some("GPL-3.0")
        );
        assert_eq!(summary.get("license_verified"), Some(&Json::Bool(true)));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(summary.get("read_only"), Some(&Json::Bool(true)));
        assert_eq!(
            summary.get("profiles_total").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            summary.get("protocols_total").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            summary.get("parameters_total").and_then(Json::as_u32),
            Some(3)
        );
        assert_eq!(
            summary
                .get("parameter_addresses_total")
                .and_then(Json::as_u32),
            Some(4)
        );
        assert_eq!(summary.get("dtcodes_total").and_then(Json::as_u32), Some(1));
        assert_eq!(
            summary.get("did_definitions_total").and_then(Json::as_u32),
            Some(0)
        );
        assert_eq!(
            summary.get("dbc_files_total").and_then(Json::as_u32),
            Some(2)
        );
        assert_eq!(
            summary.get("dbc_parsed_total").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            summary.get("dbc_failed_total").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            summary.get("dbc_messages_total").and_then(Json::as_u32),
            Some(1)
        );
        assert!(text.contains("\"vehicle_verified\":false"));
        assert!(text.contains("\"profile_names\":[\"Test_Logger\"]"));

        // Absent corpus: strict loader errors, optional loader returns None.
        let missing = base.join("missing");
        let missing_str = missing.to_string_lossy().to_string();
        assert!(matches!(load_subaru_dit(&missing_str), Err(Error::Io(_))));
        assert_eq!(load_subaru_dit_if_present(&missing_str).unwrap(), None);
        let empty_base = temp_root("empty");
        assert_eq!(
            load_subaru_dit_if_present(&empty_base.to_string_lossy()).unwrap(),
            None
        );
        let empty_corpus = empty_base.join("global").join("subaru-dit-defs");
        fs::create_dir_all(&empty_corpus).unwrap();
        assert!(matches!(
            load_subaru_dit_if_present(&empty_base.to_string_lossy()),
            Err(Error::Protocol(_))
        ));
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&empty_base);
    }

    #[test]
    fn rejects_malformed_xml_and_bad_manifest_license() {
        assert!(parse_logger_profile(
            "<logger><protocols></protocols></logger>",
            "logger/empty.xml"
        )
        .is_err());
        assert!(parse_logger_profile("<not-logger/>", "logger/wrong.xml").is_err());
        assert!(parse_logger_profile(
            "<logger><protocols><protocol id='SSM'></protocols></logger>",
            "logger/bad.xml"
        )
        .is_err());
        assert!(parse_logger_profile(
            "<logger><protocols><protocol id='SSM' baud='fast'/></protocols></logger>",
            "logger/bad-baud.xml"
        )
        .is_err());
        let minimal = "<logger version='v'><protocols><protocol id='SSM'><parameters>\
            <parameter id='P1' name='One'><address>0x01</address></parameter>\
            </parameters></protocol></protocols></logger>";
        let parsed = parse_logger_profile(minimal, "logger/minimal.xml").unwrap();
        assert_eq!(parsed.name, "minimal");
        assert_eq!(parsed.parameter_count(), 1);

        let bad_manifest = MANIFEST_FIXTURE.replace("\"GPL-3.0\"", "\"MIT\"");
        assert!(parse_manifest(&bad_manifest, "manifest.json").is_err());
        assert!(parse_manifest("{not json", "manifest.json").is_err());
    }

    #[test]
    fn real_data_smoke_counts_and_lookups() {
        let mut found = None;
        for base in ["../../data", "data", "../data", "../../../data"] {
            match load_subaru_dit_if_present(base) {
                Ok(Some(catalog)) => {
                    found = Some((base, catalog));
                    break;
                }
                Ok(None) => {}
                Err(e) => panic!("load Subaru DIT corpus under {base}: {e}"),
            }
        }
        let Some((base, catalog)) = found else {
            eprintln!(
                "subaru_dit real-data smoke skipped: data/global/subaru-dit-defs missing (run tools/fetch_subaru_dit.py)"
            );
            return;
        };

        assert_eq!(catalog.profiles.len(), 5, "logger profiles under {base}");
        assert_eq!(
            catalog.profile_names(),
            vec![
                "CB18_Logger_SUBUDS_Experimental",
                "DIT_Logger_SUBUDS",
                "FA20DIT_Logger",
                "FA20_Early_Logger",
                "FA24_Early_Logger",
            ]
        );
        assert_eq!(catalog.protocol_count(), 9);
        assert_eq!(catalog.module_count(), 10);
        assert_eq!(catalog.parameter_count(), 564);
        assert_eq!(catalog.parameter_address_count(), 7693);
        assert_eq!(catalog.conversion_count(), 719);
        assert_eq!(catalog.dtcode_count(), 1216);
        assert_eq!(catalog.learning_ecu_count(), 82);
        assert_eq!(catalog.ecu_ids().len(), 352);
        assert_eq!(catalog.obd_pid_parameters().len(), 94);
        assert_eq!(catalog.unique_obd_pids().len(), 32);
        assert!(catalog.license_verified);
        let manifest = catalog.manifest.as_ref().expect("manifest.json present");
        assert_eq!(manifest.repository, SUBARU_DIT_SOURCE_REPO);
        assert_eq!(manifest.branch, "main");
        assert_eq!(manifest.license, "GPL-3.0");
        assert!(manifest.license_verified);
        assert!(!manifest.commit.is_empty());
        assert!(!manifest.tree_sha.is_empty());
        assert_eq!(manifest.declared_files, 59);

        for profile in &catalog.profiles {
            assert_eq!(profile.license, "GPL-3.0");
            assert!(!profile.vehicle_verified);
            assert!(profile.source_path.starts_with("logger/"));
        }

        // Per-profile counts.
        let dit = catalog.lookup_profile("DIT_Logger_SUBUDS").unwrap();
        assert_eq!(dit.protocol_names(), vec!["SH725XX", "RH850"]);
        assert_eq!(dit.parameter_count(), 203);
        assert_eq!(dit.dtcode_count(), 328);
        let cb18 = catalog
            .lookup_profile("CB18_Logger_SUBUDS_Experimental.xml")
            .unwrap();
        assert_eq!(cb18.protocol_names(), vec!["MPC574XR"]);
        assert_eq!(cb18.protocols[0].kind, ProtocolKind::Subuds);
        assert_eq!(cb18.parameter_count(), 130);
        let fa20 = catalog.lookup_profile("FA20DIT_Logger").unwrap();
        assert_eq!(fa20.protocol_names(), vec!["SSM", "OBD"]);
        assert_eq!(fa20.parameter_count(), 78);
        let fa20_early = catalog.lookup_profile("FA20_Early_Logger").unwrap();
        assert_eq!(fa20_early.parameter_count(), 76);
        let fa24_early = catalog.lookup_profile("FA24_Early_Logger").unwrap();
        assert_eq!(fa24_early.parameter_count(), 77);

        // Logger parameter / PID / ECU / DTC lookups.
        let boost = catalog.lookup_parameter("Boost Error");
        assert_eq!(boost.len(), 3);
        let boost_sh725xx = boost
            .iter()
            .find(|hit| hit.profile_name == "DIT_Logger_SUBUDS" && hit.protocol_id == "SH725XX")
            .expect("Boost Error under DIT SH725XX");
        assert_eq!(boost_sh725xx.parameter.id, "E5");
        assert!(boost_sh725xx
            .parameter
            .addresses
            .iter()
            .any(|address| address.ecu_ids.iter().any(|id| id == "BB2CA07107")));
        assert!(catalog.lookup_parameter("").is_empty());
        assert!(catalog.search_parameters("knock").len() >= 5);
        let pid_hits = catalog.lookup_pid(0x0C);
        assert_eq!(pid_hits.len(), 3);
        assert!(pid_hits.iter().all(|hit| hit.parameter.id == "O0C"));
        let pid_names: BTreeSet<&str> = pid_hits.iter().map(|hit| hit.profile_name).collect();
        assert_eq!(
            pid_names,
            BTreeSet::from(["FA20DIT_Logger", "FA20_Early_Logger", "FA24_Early_Logger"])
        );
        let ecu_hits = catalog.parameters_for_ecu_id("BB2CA07107");
        assert!(ecu_hits
            .iter()
            .any(|hit| hit.parameter.name == "Boost Error"));
        let dtc_hits = catalog.lookup_dtc("P000A");
        assert!(!dtc_hits.is_empty());
        assert!(dtc_hits
            .iter()
            .any(|hit| hit.profile_name == "DIT_Logger_SUBUDS"));

        // DBC parse counts and lookups.
        assert_eq!(catalog.dbc_files.len(), 3);
        assert_eq!(catalog.dbc_parsed_count(), 3);
        assert_eq!(catalog.dbc_failed_count(), 0);
        assert_eq!(catalog.dbc_message_count(), 77);
        assert_eq!(catalog.dbc_signal_count(), 460);
        for file in &catalog.dbc_files {
            assert!(file.parsed());
            assert!(file.error.is_none());
            assert_eq!(file.license, "GPL-3.0");
            assert!(!file.vehicle_verified);
            assert!(file.source_path.starts_with("extras/can/"));
        }
        let engine = catalog.lookup_dbc_message("ECM_Engine_1");
        assert_eq!(engine.len(), 1);
        assert_eq!(engine[0].message.id, 64);
        assert!(engine[0].source_path.ends_with("FA24DIT_CAN.dbc"));
        let id_64 = catalog.lookup_dbc_message("64");
        assert_eq!(id_64.len(), 2);
        assert!(id_64.iter().any(|hit| hit.message.name == "ECM_Engine_1"));
        assert_eq!(catalog.lookup_dbc_message("0x40").len(), 2);
        let speed_sig = catalog.lookup_dbc_signal("Engine_Speed");
        assert!(!speed_sig.is_empty());
        assert!(speed_sig
            .iter()
            .any(|hit| hit.source_path.ends_with("FA24DIT_CAN.dbc")));
        let vehicle_speed = catalog.lookup_dbc_signal("vehicle_speed");
        assert_eq!(vehicle_speed.len(), 2);
        assert!(!catalog.search_dbc_signals("boost").is_empty());
        assert!(!catalog.search_dbc_messages("ECM_").is_empty());

        // Optional CAN JSON/CSV summaries.
        assert_eq!(catalog.can_json.len(), 2);
        let fa20_json = catalog
            .can_json
            .iter()
            .find(|s| s.source_path.ends_with("FA20DIT_CAN.json"))
            .unwrap();
        assert_eq!(
            (
                fa20_json.roms,
                fa20_json.ids,
                fa20_json.signals,
                fa20_json.groups
            ),
            (100, 34, 235, 14)
        );
        let fa24_json = catalog
            .can_json
            .iter()
            .find(|s| s.source_path.ends_with("FA24_Early_CAN.json"))
            .unwrap();
        assert_eq!(
            (
                fa24_json.roms,
                fa24_json.ids,
                fa24_json.signals,
                fa24_json.groups
            ),
            (3, 33, 174, 0)
        );
        assert!(catalog.can_json.iter().all(|s| s.error.is_none()));
        assert_eq!(catalog.can_csv.len(), 2);
        let fa20_csv = catalog
            .can_csv
            .iter()
            .find(|s| s.source_path.ends_with("FA20DIT_CAN_RAM.csv"))
            .unwrap();
        assert_eq!(
            (
                fa20_csv.rows,
                fa20_csv.columns,
                fa20_csv.rom_columns,
                fa20_csv.malformed_rows
            ),
            (235, 103, 100, 0)
        );
        let fa24_csv = catalog
            .can_csv
            .iter()
            .find(|s| s.source_path.ends_with("FA24_Early_CAN_RAM.csv"))
            .unwrap();
        assert_eq!(
            (
                fa24_csv.rows,
                fa24_csv.columns,
                fa24_csv.rom_columns,
                fa24_csv.malformed_rows
            ),
            (174, 6, 3, 0)
        );
        assert!(catalog.can_csv.iter().all(|s| s.error.is_none()));

        // Deterministic summary JSON with provenance.
        let text = summary_json_string(&catalog);
        assert_eq!(text, summary_json_string(&catalog));
        assert!(text.contains("\"schema\":\"openlaunch.subaru_dit_import.v1\""));
        assert!(text.contains("\"license\":\"GPL-3.0\""));
        assert!(text.contains("\"vehicle_verified\":false"));
        assert!(text.contains("\"read_only\":true"));
        assert!(text.contains("\"profiles_total\":5"));
        assert!(text.contains("\"protocols_total\":9"));
        assert!(text.contains("\"parameters_total\":564"));
        assert!(text.contains("\"parameter_addresses_total\":7693"));
        assert!(text.contains("\"dtcodes_total\":1216"));
        assert!(text.contains("\"dbc_messages_total\":77"));
        assert!(text.contains("\"dbc_signals_total\":460"));
        assert!(text.contains("\"did_definitions_total\":0"));
    }
}
