//! ddt4all OEM catalog engine: 179-vehicle catalog, cached ECU index,
//! search and guided OEM function extraction.
//!
//! The ddt4all data root (`data/ddt4all/`, local and gitignored) holds
//! `projects.json` (185 keys = `All` + 184 projects = 179 real vehicles +
//! 5 training/test projects) and `ecu-json/*.json` (5,674 ECU definition
//! files). [`OemCatalog::load`] scans the ECU files once into a compact
//! on-disk cache (`.oem-index.cache.json` by default, validated against a
//! file-count/bytes/newest-mtime fingerprint) and links each vehicle
//! project to its ECU definition files by part-number code token
//! (`X79PH2` -> `X79`) or declared `<Projects>` entries.
//!
//! Search works at two levels: metadata (vehicles, ECU files, auto-idents,
//! CAN ids) comes from the cached index; request/data content search
//! streams the linked or all ECU files and stops at the result limit.

use crate::ddt4all::{Ddt4allDb, Ddt4allProject, ImportedEcu};
use crate::ddt4all_ecu::{
    normalize_key, service_category, AutoIdent, EcuDatabase, EcuRequestDef,
};
use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Default cache file written inside the ddt4all data root.
pub const CACHE_FILE: &str = ".oem-index.cache.json";
/// Cache format version; mismatches rebuild the cache.
pub const CACHE_VERSION: u32 = 2;

/// Vehicle group derived from the ddt4all project name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemGroup {
    Renault,
    Dacia,
    Nissan,
    Mercedes,
    Lada,
    Training,
}

impl OemGroup {
    pub fn id(self) -> &'static str {
        match self {
            OemGroup::Renault => "renault",
            OemGroup::Dacia => "dacia",
            OemGroup::Nissan => "nissan",
            OemGroup::Mercedes => "mercedes",
            OemGroup::Lada => "lada",
            OemGroup::Training => "training",
        }
    }

    pub fn display(self) -> &'static str {
        match self {
            OemGroup::Renault => "Renault Grubu",
            OemGroup::Dacia => "Dacia",
            OemGroup::Nissan => "Nissan",
            OemGroup::Mercedes => "Mercedes-Benz (Daimler)",
            OemGroup::Lada => "Lada",
            OemGroup::Training => "Eğitim/test",
        }
    }

    /// Static brand pack the group belongs to (`brands.rs` ids).
    pub fn brand_pack(self) -> Option<&'static str> {
        match self {
            OemGroup::Renault | OemGroup::Dacia => Some("renault"),
            OemGroup::Mercedes => Some("mercedes"),
            OemGroup::Nissan | OemGroup::Lada | OemGroup::Training => None,
        }
    }
}

/// Project name without the leading `[CODE] - ` prefix.
pub fn display_name_of_key(key: &str) -> String {
    if let Some(pos) = key.find("] - ") {
        let name = key[pos + 4..].trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    key.trim().to_string()
}

/// Classify a ddt4all project into its OEM group from the display name
/// (first word) and code. Training projects never belong to a brand.
pub fn classify_project(name: &str, code: &str) -> OemGroup {
    let first = name
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if first == "dacia" {
        return OemGroup::Dacia;
    }
    if first == "nissan" {
        return OemGroup::Nissan;
    }
    if matches!(first.as_str(), "daimler" | "mercedes" | "mercedes-benz" | "smart") {
        return OemGroup::Mercedes;
    }
    if first == "lada" {
        return OemGroup::Lada;
    }
    let lower = name.to_lowercase();
    let code_up = code.trim().to_ascii_uppercase();
    if lower.contains("training")
        || lower.contains("contrôle")
        || lower.contains("controle")
        || code_up.starts_with("XCOP")
        || code_up.starts_with("XPIV")
    {
        return OemGroup::Training;
    }
    OemGroup::Renault
}

/// Part-number token used to link a project code to ECU file names:
/// uppercase and with a trailing `PH<n>` phase suffix removed
/// (`X79PH2` -> `X79`, `HFE` -> `HFE`).
pub fn match_token(raw: &str) -> String {
    let up = raw.trim().to_ascii_uppercase();
    let bytes = up.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i < bytes.len()
        && i >= 2
        && i > 2
        && bytes[i - 1] == b'H'
        && bytes[i - 2] == b'P'
    {
        return up[..i - 2].to_string();
    }
    up
}

/// True when `token` appears as an alphanumeric-separated token in a file
/// name (`BVR_ON_CAN_X52_...json` contains token `X52`, but `X520` does not).
pub fn filename_matches_token(filename: &str, token: &str) -> bool {
    let token = token.trim().to_ascii_uppercase();
    if token.is_empty() {
        return false;
    }
    filename
        .to_ascii_uppercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

/// One vehicle project in the OEM catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct OemProject {
    /// Full `projects.json` key, e.g. `[X52] - Dacia Logan`.
    pub key: String,
    pub code: String,
    /// Display name without the `[CODE] - ` prefix, e.g. `Dacia Logan`.
    pub name: String,
    pub group: OemGroup,
    pub training: bool,
    /// Number of CAN source-id slots in `projects.json` (`snat`).
    pub can: usize,
    /// Number of DoIP addresses in `projects.json` (`DoIP`).
    pub doip: usize,
    /// Linked ECU definition file names (sorted).
    pub ecu_files: Vec<String>,
}

impl OemProject {
    pub fn brand_pack(&self) -> Option<&'static str> {
        self.group.brand_pack()
    }

    pub fn matched(&self) -> bool {
        !self.ecu_files.is_empty()
    }

    /// Compact catalog entry (no per-file list).
    pub fn to_compact_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("key".into(), Json::String(self.key.clone())),
            ("group".into(), Json::String(self.group.id().to_string())),
            (
                "group_display".into(),
                Json::String(self.group.display().to_string()),
            ),
            (
                "brand_pack".into(),
                match self.brand_pack() {
                    Some(p) => Json::String(p.to_string()),
                    None => Json::Null,
                },
            ),
            ("training".into(), Json::Bool(self.training)),
            ("can".into(), Json::Number(self.can as f64)),
            ("doip".into(), Json::Number(self.doip as f64)),
            (
                "ecu_file_count".into(),
                Json::Number(self.ecu_files.len() as f64),
            ),
        ])
    }

    /// Full entry including the linked ECU file names.
    pub fn to_json(&self) -> Json {
        let mut entries = match self.to_compact_json() {
            Json::Object(entries) => entries,
            _ => Vec::new(),
        };
        entries.push((
            "ecu_files".into(),
            Json::Array(
                self.ecu_files
                    .iter()
                    .map(|f| Json::String(f.clone()))
                    .collect(),
            ),
        ));
        Json::Object(entries)
    }
}

/// Summary of one ddt4all ECU definition file (cached).
#[derive(Clone, Debug, PartialEq)]
pub struct OemEcuFile {
    pub file: String,
    pub name: String,
    pub protocol: String,
    pub send_id: Option<u32>,
    pub recv_id: Option<u32>,
    pub baudrate: Option<u32>,
    pub byte_size: u64,
    pub request_count: usize,
    pub data_count: usize,
    /// Requests whose send template starts with RoutineControl `0x31`.
    pub service_count: usize,
    /// Requests whose send template is a plain `0x22` DID read.
    pub did_read_count: usize,
    pub auto_idents: Vec<AutoIdent>,
    pub declared_projects: Vec<String>,
}

fn opt_hex_id_json(v: Option<u32>) -> Json {
    match v {
        Some(id) => Json::String(format!("0x{id:X}")),
        None => Json::Null,
    }
}

fn opt_u32_json(v: Option<u32>) -> Json {
    match v {
        Some(n) => Json::Number(n as f64),
        None => Json::Null,
    }
}

fn auto_ident_json(a: &AutoIdent) -> Json {
    Json::Object(vec![
        (
            "diag_version".into(),
            Json::String(a.diag_version.clone()),
        ),
        ("supplier".into(), Json::String(a.supplier.clone())),
        ("soft".into(), Json::String(a.soft.clone())),
        ("version".into(), Json::String(a.version.clone())),
    ])
}

fn auto_ident_from_json(v: &Json) -> Option<AutoIdent> {
    v.as_object()?;
    let field = |key: &str| {
        v.get(key)
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string()
    };
    Some(AutoIdent {
        diag_version: field("diag_version"),
        supplier: field("supplier"),
        soft: field("soft"),
        version: field("version"),
    })
}

impl OemEcuFile {
    /// Display/summary JSON (hex CAN ids, auto-idents expanded).
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("protocol".into(), Json::String(self.protocol.clone())),
            ("send_id".into(), opt_hex_id_json(self.send_id)),
            ("recv_id".into(), opt_hex_id_json(self.recv_id)),
            ("baudrate".into(), opt_u32_json(self.baudrate)),
            ("byte_size".into(), Json::Number(self.byte_size as f64)),
            (
                "request_count".into(),
                Json::Number(self.request_count as f64),
            ),
            ("data_count".into(), Json::Number(self.data_count as f64)),
            (
                "service_count".into(),
                Json::Number(self.service_count as f64),
            ),
            (
                "did_read_count".into(),
                Json::Number(self.did_read_count as f64),
            ),
            (
                "declared_projects".into(),
                Json::Array(
                    self.declared_projects
                        .iter()
                        .map(|p| Json::String(p.clone()))
                        .collect(),
                ),
            ),
            (
                "auto_idents".into(),
                Json::Array(self.auto_idents.iter().map(auto_ident_json).collect()),
            ),
        ])
    }

    fn to_cache_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("protocol".into(), Json::String(self.protocol.clone())),
            ("send_id".into(), opt_u32_json(self.send_id)),
            ("recv_id".into(), opt_u32_json(self.recv_id)),
            ("baudrate".into(), opt_u32_json(self.baudrate)),
            ("byte_size".into(), Json::Number(self.byte_size as f64)),
            (
                "request_count".into(),
                Json::Number(self.request_count as f64),
            ),
            ("data_count".into(), Json::Number(self.data_count as f64)),
            (
                "service_count".into(),
                Json::Number(self.service_count as f64),
            ),
            (
                "did_read_count".into(),
                Json::Number(self.did_read_count as f64),
            ),
            (
                "declared_projects".into(),
                Json::Array(
                    self.declared_projects
                        .iter()
                        .map(|p| Json::String(p.clone()))
                        .collect(),
                ),
            ),
            (
                "auto_idents".into(),
                Json::Array(self.auto_idents.iter().map(auto_ident_json).collect()),
            ),
        ])
    }

    fn from_cache_json(v: &Json) -> Option<Self> {
        v.as_object()?;
        let text = |key: &str| {
            v.get(key)
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string()
        };
        let num = |key: &str| -> usize {
            v.get(key)
                .and_then(Json::as_f64)
                .filter(|n| *n >= 0.0)
                .map(|n| n as usize)
                .unwrap_or(0)
        };
        let file = text("file");
        if file.is_empty() {
            return None;
        }
        let auto_idents = match v.get("auto_idents").and_then(Json::as_array) {
            Some(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.push(auto_ident_from_json(item)?);
                }
                out
            }
            None => Vec::new(),
        };
        let declared_projects = v
            .get("declared_projects")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        Some(OemEcuFile {
            file,
            name: text("name"),
            protocol: text("protocol"),
            send_id: v.get("send_id").and_then(Json::as_u32),
            recv_id: v.get("recv_id").and_then(Json::as_u32),
            baudrate: v.get("baudrate").and_then(Json::as_u32),
            byte_size: v
                .get("byte_size")
                .and_then(Json::as_f64)
                .filter(|n| *n >= 0.0)
                .map(|n| n as u64)
                .unwrap_or(0),
            request_count: num("request_count"),
            data_count: num("data_count"),
            service_count: num("service_count"),
            did_read_count: num("did_read_count"),
            auto_idents,
            declared_projects,
        })
    }
}

fn summarize_ecu(file: &str, db: &EcuDatabase, byte_size: u64) -> OemEcuFile {
    let service_count = db
        .requests
        .iter()
        .filter(|r| r.sent_bytes.first() == Some(&0x31))
        .count();
    let did_read_count = db
        .requests
        .iter()
        .filter(|r| r.read_did().is_some())
        .count();
    OemEcuFile {
        file: file.to_string(),
        name: db.meta.name.clone(),
        protocol: db.meta.protocol.clone(),
        send_id: db.meta.send_id,
        recv_id: db.meta.recv_id,
        baudrate: db.meta.baudrate,
        byte_size,
        request_count: db.requests.len(),
        data_count: db.data.len(),
        service_count,
        did_read_count,
        auto_idents: db.meta.autoidents.clone(),
        declared_projects: db.meta.projects.clone(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fingerprint {
    file_count: usize,
    total_bytes: u64,
    max_mtime_ms: u64,
    manifest_bytes: u64,
    manifest_mtime_ms: u64,
}

impl Fingerprint {
    fn of(paths: &[PathBuf], manifest: Option<&Path>) -> Self {
        let mut fp = Fingerprint {
            file_count: paths.len(),
            total_bytes: 0,
            max_mtime_ms: 0,
            manifest_bytes: 0,
            manifest_mtime_ms: 0,
        };
        for path in paths {
            let Ok(meta) = std::fs::metadata(path) else {
                continue;
            };
            fp.total_bytes += meta.len();
            if let Ok(modified) = meta.modified() {
                if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                    let ms = dur.as_millis() as u64;
                    if ms > fp.max_mtime_ms {
                        fp.max_mtime_ms = ms;
                    }
                }
            }
        }
        if let Some(path) = manifest {
            if let Ok(meta) = std::fs::metadata(path) {
                fp.manifest_bytes = meta.len();
                if let Ok(modified) = meta.modified() {
                    if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                        fp.manifest_mtime_ms = dur.as_millis() as u64;
                    }
                }
            }
        }
        fp
    }

    fn to_json(self) -> Json {
        Json::Object(vec![
            ("file_count".into(), Json::Number(self.file_count as f64)),
            ("total_bytes".into(), Json::Number(self.total_bytes as f64)),
            (
                "max_mtime_ms".into(),
                Json::Number(self.max_mtime_ms as f64),
            ),
            (
                "manifest_bytes".into(),
                Json::Number(self.manifest_bytes as f64),
            ),
            (
                "manifest_mtime_ms".into(),
                Json::Number(self.manifest_mtime_ms as f64),
            ),
        ])
    }

    fn from_json(v: &Json) -> Option<Self> {
        v.as_object()?;
        let file_count = v.get("file_count").and_then(Json::as_f64)?;
        let total_bytes = v.get("total_bytes").and_then(Json::as_f64)?;
        let max_mtime_ms = v.get("max_mtime_ms").and_then(Json::as_f64)?;
        let manifest_bytes = v.get("manifest_bytes").and_then(Json::as_f64)?;
        let manifest_mtime_ms = v.get("manifest_mtime_ms").and_then(Json::as_f64)?;
        if file_count < 0.0
            || total_bytes < 0.0
            || max_mtime_ms < 0.0
            || manifest_bytes < 0.0
            || manifest_mtime_ms < 0.0
        {
            return None;
        }
        Some(Fingerprint {
            file_count: file_count as usize,
            total_bytes: total_bytes as u64,
            max_mtime_ms: max_mtime_ms as u64,
            manifest_bytes: manifest_bytes as u64,
            manifest_mtime_ms: manifest_mtime_ms as u64,
        })
    }
}

/// Parse the ddt4all `ecu-json/db.json` project manifest: a map of ECU
/// file name to metadata including `projects` (project codes the file
/// belongs to, e.g. `["x52"]`).
fn load_manifest(path: &Path) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return out;
    };
    let Ok(root) = json::parse(&text) else {
        return out;
    };
    let Some(entries) = root.as_object() else {
        return out;
    };
    for (file, entry) in entries {
        let projects: Vec<String> = entry
            .get("projects")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|p| p.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        out.insert(file.clone(), projects);
    }
    out
}

type ParsedCache = (Vec<OemEcuFile>, Vec<String>, usize, bool);

fn parse_cache(text: &str, expected: &Fingerprint) -> Option<ParsedCache> {
    let doc = json::parse(text).ok()?;
    let version = doc.get("version").and_then(Json::as_f64)?;
    if version != CACHE_VERSION as f64 {
        return None;
    }
    let fp = Fingerprint::from_json(doc.get("fingerprint")?)?;
    if fp != *expected {
        return None;
    }
    let items = doc.get("ecus")?.as_array()?;
    let mut ecus = Vec::with_capacity(items.len());
    for item in items {
        ecus.push(OemEcuFile::from_cache_json(item)?);
    }
    let skipped = doc
        .get("skipped")
        .and_then(Json::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let manifest_entries = doc
        .get("manifest_entries")
        .and_then(Json::as_f64)
        .filter(|n| *n >= 0.0)
        .map(|n| n as usize)
        .unwrap_or(0);
    let manifest_present = matches!(doc.get("manifest_present"), Some(Json::Bool(true)));
    Some((ecus, skipped, manifest_entries, manifest_present))
}

fn is_reserved_json(name: &str) -> bool {
    name.eq_ignore_ascii_case("projects.json") || name.eq_ignore_ascii_case("db.json")
}

fn list_json_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read ecus dir {}: {e}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read ecus dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !path.is_file() {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("json"))
            .unwrap_or(false);
        if is_json {
            paths.push(path);
        }
    }
    paths.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(paths)
}

/// Search scope for [`OemCatalog::search`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemSearchKind {
    All,
    Vehicle,
    Ecu,
    Request,
    Data,
}

impl OemSearchKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" => Some(OemSearchKind::All),
            "vehicle" | "model" => Some(OemSearchKind::Vehicle),
            "ecu" => Some(OemSearchKind::Ecu),
            "request" | "requests" => Some(OemSearchKind::Request),
            "data" | "signal" | "signals" => Some(OemSearchKind::Data),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            OemSearchKind::All => "all",
            OemSearchKind::Vehicle => "vehicle",
            OemSearchKind::Ecu => "ecu",
            OemSearchKind::Request => "request",
            OemSearchKind::Data => "data",
        }
    }
}

/// One guided OEM routine extracted from a linked ECU definition file.
#[derive(Clone, Debug, PartialEq)]
pub struct OemGuidedFunction {
    pub file: String,
    pub ecu_name: String,
    pub name: String,
    pub category: &'static str,
    pub routine_id: Option<u16>,
    pub sent_bytes: String,
    pub received: usize,
}

impl OemGuidedFunction {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("ecu".into(), Json::String(self.ecu_name.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("category".into(), Json::String(self.category.to_string())),
            (
                "routine_id".into(),
                match self.routine_id {
                    Some(v) => Json::String(format!("0x{v:04X}")),
                    None => Json::Null,
                },
            ),
            ("sent_bytes".into(), Json::String(self.sent_bytes.clone())),
            ("received".into(), Json::Number(self.received as f64)),
        ])
    }
}

/// One hit returned by [`OemCatalog::search`].
#[derive(Clone, Debug, PartialEq)]
pub enum OemSearchHit {
    Vehicle { project: OemProject },
    Ecu { ecu: OemEcuFile },
    Request {
        file: String,
        ecu_name: String,
        projects: Vec<String>,
        name: String,
        category: &'static str,
        did: Option<u16>,
        routine_id: Option<u16>,
        sent_bytes: String,
        received: usize,
    },
    Data {
        file: String,
        ecu_name: String,
        projects: Vec<String>,
        name: String,
        unit: String,
        description: String,
        bytes: usize,
        bits: usize,
    },
}

impl OemSearchHit {
    pub fn kind(&self) -> &'static str {
        match self {
            OemSearchHit::Vehicle { .. } => "vehicle",
            OemSearchHit::Ecu { .. } => "ecu",
            OemSearchHit::Request { .. } => "request",
            OemSearchHit::Data { .. } => "data",
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            OemSearchHit::Vehicle { project } => {
                let mut entries = vec![("kind".into(), Json::String("vehicle".into()))];
                if let Json::Object(fields) = project.to_json() {
                    entries.extend(fields);
                }
                Json::Object(entries)
            }
            OemSearchHit::Ecu { ecu } => {
                let mut entries = vec![("kind".into(), Json::String("ecu".into()))];
                if let Json::Object(fields) = ecu.to_json() {
                    entries.extend(fields);
                }
                Json::Object(entries)
            }
            OemSearchHit::Request {
                file,
                ecu_name,
                projects,
                name,
                category,
                did,
                routine_id,
                sent_bytes,
                received,
            } => Json::Object(vec![
                ("kind".into(), Json::String("request".into())),
                ("file".into(), Json::String(file.clone())),
                ("ecu".into(), Json::String(ecu_name.clone())),
                (
                    "projects".into(),
                    Json::Array(projects.iter().map(|p| Json::String(p.clone())).collect()),
                ),
                ("name".into(), Json::String(name.clone())),
                ("category".into(), Json::String(category.to_string())),
                (
                    "did".into(),
                    match did {
                        Some(v) => Json::String(format!("0x{v:04X}")),
                        None => Json::Null,
                    },
                ),
                (
                    "routine_id".into(),
                    match routine_id {
                        Some(v) => Json::String(format!("0x{v:04X}")),
                        None => Json::Null,
                    },
                ),
                ("sent_bytes".into(), Json::String(sent_bytes.clone())),
                ("received".into(), Json::Number(*received as f64)),
            ]),
            OemSearchHit::Data {
                file,
                ecu_name,
                projects,
                name,
                unit,
                description,
                bytes,
                bits,
            } => Json::Object(vec![
                ("kind".into(), Json::String("data".into())),
                ("file".into(), Json::String(file.clone())),
                ("ecu".into(), Json::String(ecu_name.clone())),
                (
                    "projects".into(),
                    Json::Array(projects.iter().map(|p| Json::String(p.clone())).collect()),
                ),
                ("name".into(), Json::String(name.clone())),
                ("unit".into(), Json::String(unit.clone())),
                ("description".into(), Json::String(description.clone())),
                ("bytes".into(), Json::Number(*bytes as f64)),
                ("bits".into(), Json::Number(*bits as f64)),
            ]),
        }
    }
}

/// Complete result of [`OemCatalog::search`].
#[derive(Clone, Debug, PartialEq)]
pub struct OemSearchResult {
    pub query: String,
    pub kind: OemSearchKind,
    pub project: Option<String>,
    pub matches: Vec<OemSearchHit>,
    pub truncated: bool,
    pub files_scanned: usize,
    pub skipped_files: usize,
}

impl OemSearchResult {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("query".into(), Json::String(self.query.clone())),
            ("kind".into(), Json::String(self.kind.as_str().to_string())),
            (
                "project".into(),
                match &self.project {
                    Some(code) => Json::String(code.clone()),
                    None => Json::Null,
                },
            ),
            ("count".into(), Json::Number(self.matches.len() as f64)),
            ("truncated".into(), Json::Bool(self.truncated)),
            (
                "files_scanned".into(),
                Json::Number(self.files_scanned as f64),
            ),
            (
                "skipped_files".into(),
                Json::Number(self.skipped_files as f64),
            ),
            (
                "matches".into(),
                Json::Array(self.matches.iter().map(|m| m.to_json()).collect()),
            ),
        ])
    }
}

/// One vehicle entry in the health report's OEM section.
#[derive(Clone, Debug, PartialEq)]
pub struct OemHealthVehicle {
    pub code: String,
    pub name: String,
    pub group: String,
    pub can: usize,
    pub doip: usize,
    pub matched_ecu_files: usize,
}

impl OemHealthVehicle {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("group".into(), Json::String(self.group.clone())),
            ("can".into(), Json::Number(self.can as f64)),
            ("doip".into(), Json::Number(self.doip as f64)),
            (
                "matched_ecu_files".into(),
                Json::Number(self.matched_ecu_files as f64),
            ),
        ])
    }
}

/// OEM catalog summary attached to a brand health report.
#[derive(Clone, Debug, PartialEq)]
pub struct OemHealth {
    pub source: String,
    pub brand_pack: String,
    pub vehicles_total: usize,
    pub matched_vehicles: usize,
    pub matched_ecu_files: usize,
    pub cache_hit: bool,
    pub vehicles: Vec<OemHealthVehicle>,
}

impl OemHealth {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("brand_pack".into(), Json::String(self.brand_pack.clone())),
            (
                "vehicles_total".into(),
                Json::Number(self.vehicles_total as f64),
            ),
            (
                "matched_vehicles".into(),
                Json::Number(self.matched_vehicles as f64),
            ),
            (
                "matched_ecu_files".into(),
                Json::Number(self.matched_ecu_files as f64),
            ),
            ("cache_hit".into(), Json::Bool(self.cache_hit)),
            (
                "vehicles".into(),
                Json::Array(self.vehicles.iter().map(|v| v.to_json()).collect()),
            ),
        ])
    }
}

/// Cached ddt4all OEM catalog.
pub struct OemCatalog {
    pub root: String,
    pub projects_total: usize,
    pub has_all_project: bool,
    /// Non-`All` projects (179 real vehicles + 5 training projects).
    pub projects: Vec<OemProject>,
    pub ecus: Vec<OemEcuFile>,
    pub skipped_files: Vec<String>,
    pub cache_path: Option<String>,
    pub cache_hit: bool,
    pub cache_written: bool,
    /// True when `ecu-json/db.json` (ddt4all project manifest) was present.
    pub manifest_present: bool,
    /// Number of entries in the manifest (0 when absent/unparseable).
    pub manifest_entries: usize,
    ecu_dir: PathBuf,
    db: Ddt4allDb,
}

impl OemCatalog {
    /// Load a ddt4all data root (`projects.json` + `ecu-json/`), using the
    /// given cache file or `<root>/.oem-index.cache.json` (read + write).
    pub fn load(root: &str, cache: Option<&str>) -> Result<Self> {
        Self::load_with_options(root, cache, true)
    }

    /// Like [`OemCatalog::load`] but never writes the cache file (for
    /// read-only contexts such as the MCP endpoint).
    pub fn load_readonly(root: &str, cache: Option<&str>) -> Result<Self> {
        Self::load_with_options(root, cache, false)
    }

    pub fn load_with_options(root: &str, cache: Option<&str>, write_cache: bool) -> Result<Self> {
        let input_path = Path::new(root);
        let root_dir = if input_path.is_file() {
            input_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        } else {
            input_path.to_path_buf()
        };
        if !root_dir.is_dir() {
            return Err(Error::Io(format!(
                "oem root is not a directory: {root}"
            )));
        }
        let projects_path = if input_path.is_file() {
            input_path.to_path_buf()
        } else {
            root_dir.join("projects.json")
        };
        let projects_input = std::fs::read_to_string(&projects_path)
            .map_err(|e| Error::Io(format!("read {}: {e}", projects_path.display())))?;
        let db = Ddt4allDb::parse(&projects_input)?;

        let ecu_subdir = root_dir.join("ecu-json");
        let (ecu_dir, ecu_paths) = if ecu_subdir.is_dir() {
            let mut paths = list_json_files(&ecu_subdir)?;
            paths.retain(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| !is_reserved_json(n))
                    .unwrap_or(true)
            });
            (ecu_subdir, paths)
        } else {
            let mut paths = list_json_files(&root_dir)?;
            paths.retain(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| !is_reserved_json(n))
                    .unwrap_or(true)
            });
            (root_dir.clone(), paths)
        };

        let cache_path_buf = match cache {
            Some(path) if !path.trim().is_empty() => PathBuf::from(path),
            _ => root_dir.join(CACHE_FILE),
        };
        let cache_path = Some(cache_path_buf.to_string_lossy().into_owned());
        let manifest_path = ecu_dir.join("db.json");
        let manifest_present = manifest_path.is_file();
        let fingerprint = Fingerprint::of(
            &ecu_paths,
            if manifest_present {
                Some(&manifest_path)
            } else {
                None
            },
        );

        let mut cache_hit = false;
        let mut ecus: Vec<OemEcuFile> = Vec::new();
        let mut skipped_files: Vec<String> = Vec::new();
        let mut manifest_entries = 0usize;
        if !ecu_paths.is_empty() {
            if let Ok(text) = std::fs::read_to_string(&cache_path_buf) {
                if let Some((cached, skipped, entries, _present)) =
                    parse_cache(&text, &fingerprint)
                {
                    ecus = cached;
                    skipped_files = skipped;
                    manifest_entries = entries;
                    cache_hit = true;
                }
            }
        }

        if !cache_hit {
            let manifest = if manifest_present {
                load_manifest(&manifest_path)
            } else {
                BTreeMap::new()
            };
            manifest_entries = manifest.len();
            for path in &ecu_paths {
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let Ok(text) = std::fs::read_to_string(path) else {
                    skipped_files.push(file_name);
                    continue;
                };
                let byte_size = text.len() as u64;
                match EcuDatabase::parse_json(&text) {
                    Ok(parsed) => {
                        let mut summary = summarize_ecu(&file_name, &parsed, byte_size);
                        if let Some(projects) = manifest.get(&file_name) {
                            for project in projects {
                                if !summary
                                    .declared_projects
                                    .iter()
                                    .any(|d| d.eq_ignore_ascii_case(project))
                                {
                                    summary.declared_projects.push(project.clone());
                                }
                            }
                        }
                        ecus.push(summary);
                    }
                    Err(_) => skipped_files.push(file_name),
                }
            }
        }

        let mut cache_written = false;
        if !cache_hit && write_cache && !ecu_paths.is_empty() {
            let doc = Json::Object(vec![
                ("version".into(), Json::Number(CACHE_VERSION as f64)),
                ("fingerprint".into(), fingerprint.to_json()),
                ("manifest_present".into(), Json::Bool(manifest_present)),
                (
                    "manifest_entries".into(),
                    Json::Number(manifest_entries as f64),
                ),
                (
                    "ecus".into(),
                    Json::Array(ecus.iter().map(|e| e.to_cache_json()).collect()),
                ),
                (
                    "skipped".into(),
                    Json::Array(
                        skipped_files
                            .iter()
                            .map(|s| Json::String(s.clone()))
                            .collect(),
                    ),
                ),
            ]);
            if std::fs::write(&cache_path_buf, json::stringify(&doc)).is_ok() {
                cache_written = true;
            }
        }

        // File-name token map and declared-project map for project links.
        let mut token_map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, ecu) in ecus.iter().enumerate() {
            let stem = Path::new(&ecu.file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&ecu.file);
            for token in stem.split(|c: char| !c.is_ascii_alphanumeric()) {
                if !token.is_empty() {
                    token_map
                        .entry(token.to_ascii_uppercase())
                        .or_default()
                        .push(idx);
                }
            }
        }
        let mut declared_map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, ecu) in ecus.iter().enumerate() {
            for declared in &ecu.declared_projects {
                let key = declared.trim().to_ascii_uppercase();
                if !key.is_empty() {
                    declared_map.entry(key).or_default().push(idx);
                }
            }
        }

        let mut projects = Vec::new();
        let mut projects_total = 0usize;
        let mut has_all_project = false;
        for (key, project) in &db.projects {
            projects_total += 1;
            let code = project.code.trim().to_string();
            if key.eq_ignore_ascii_case("all") || code.eq_ignore_ascii_case("all") {
                has_all_project = true;
                continue;
            }
            let name = display_name_of_key(key);
            let group = classify_project(&name, &code);
            let mut indices: BTreeSet<usize> = BTreeSet::new();
            let token = match_token(&code);
            if !token.is_empty() {
                if let Some(list) = token_map.get(&token) {
                    indices.extend(list.iter().copied());
                }
            }
            if !code.is_empty() {
                let code_up = code.to_ascii_uppercase();
                if let Some(list) = declared_map.get(&code_up) {
                    indices.extend(list.iter().copied());
                } else {
                    // Phase codes missing from the manifest (e.g. X82PH3)
                    // fall back to the base code's declared project files.
                    let base = match_token(&code);
                    if base != code_up {
                        if let Some(list) = declared_map.get(&base) {
                            indices.extend(list.iter().copied());
                        }
                    }
                }
            }
            let ecu_files = indices
                .into_iter()
                .filter_map(|i| ecus.get(i).map(|e| e.file.clone()))
                .collect();
            projects.push(OemProject {
                key: key.clone(),
                code,
                name,
                group,
                training: group == OemGroup::Training,
                can: project.snat.len(),
                doip: project.doip.len(),
                ecu_files,
            });
        }

        Ok(OemCatalog {
            root: root_dir.to_string_lossy().into_owned(),
            projects_total,
            has_all_project,
            projects,
            ecus,
            skipped_files,
            cache_path,
            cache_hit,
            cache_written,
            manifest_present,
            manifest_entries,
            ecu_dir,
            db,
        })
    }

    /// Real vehicles (training/test projects excluded): 179 in the local
    /// ddt4all catalog.
    pub fn real_projects(&self) -> Vec<&OemProject> {
        self.projects.iter().filter(|p| !p.training).collect()
    }

    pub fn training_projects(&self) -> Vec<&OemProject> {
        self.projects.iter().filter(|p| p.training).collect()
    }

    /// Exact project code lookup (case-insensitive), e.g. `X52`.
    pub fn project_by_code(&self, code: &str) -> Option<&OemProject> {
        self.projects
            .iter()
            .find(|p| p.code.eq_ignore_ascii_case(code.trim()))
    }

    /// Resolve a project by exact code, else unique case-insensitive name
    /// or key substring. Ambiguous queries list the matching count and an
    /// example code.
    pub fn resolve_project(&self, query: &str) -> Result<&OemProject> {
        let q = query.trim();
        if q.is_empty() {
            return Err(Error::Protocol("empty OEM project query".into()));
        }
        if let Some(project) = self.project_by_code(q) {
            return Ok(project);
        }
        let needle = q.to_lowercase();
        let matches: Vec<&OemProject> = self
            .projects
            .iter()
            .filter(|p| {
                p.name.to_lowercase().contains(&needle)
                    || p.key.to_lowercase().contains(&needle)
            })
            .collect();
        match matches.len() {
            0 => Err(Error::Protocol(format!(
                "no OEM project matching '{query}'"
            ))),
            1 => Ok(matches[0]),
            n => Err(Error::Protocol(format!(
                "ambiguous OEM project query '{query}': {n} matches (use a code, e.g. {})",
                matches[0].code
            ))),
        }
    }

    pub fn ecu_file_by_name(&self, file: &str) -> Option<&OemEcuFile> {
        self.ecus.iter().find(|e| e.file == file)
    }

    /// Directory holding the scanned ECU definition files.
    pub fn ecu_dir(&self) -> &std::path::Path {
        &self.ecu_dir
    }

    /// Read the raw text of one ECU definition file under the OEM root.
    pub fn read_ecu_file(&self, file: &str) -> Result<String> {
        let path = self.ecu_dir.join(file);
        std::fs::read_to_string(&path)
            .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))
    }

    /// Address table (CAN / extended CAN / DoIP) of one project, joined
    /// from `projects.json`.
    pub fn ecus_for_project(&self, project: &OemProject) -> Vec<ImportedEcu> {
        self.db
            .projects
            .get(&project.key)
            .map(Ddt4allProject::ecus)
            .unwrap_or_default()
    }

    /// Raw `projects.json` entry for a project, when present.
    pub fn raw_project(&self, project: &OemProject) -> Option<&Ddt4allProject> {
        self.db.projects.get(&project.key)
    }

    /// Project codes whose linked ECU files include `file`.
    pub fn projects_for_file(&self, file: &str) -> Vec<String> {
        self.projects
            .iter()
            .filter(|p| p.ecu_files.iter().any(|f| f == file))
            .map(|p| p.code.clone())
            .collect()
    }

    /// Vehicles belonging to a static brand pack (`renault` covers the
    /// Renault Group + Dacia = 149 vehicles; `mercedes` covers 6).
    pub fn brand_pack_vehicles(&self, brand_pack: &str) -> Vec<&OemProject> {
        self.projects
            .iter()
            .filter(|p| !p.training && p.brand_pack() == Some(brand_pack))
            .collect()
    }

    /// Match candidate part-number strings against cached ECU auto-ident
    /// keys and ECU names (`normalize_key`, same rule as `EcuIndex::find`).
    pub fn match_ecu_files(&self, candidates: &[String]) -> Vec<String> {
        let wanted: BTreeSet<String> = candidates
            .iter()
            .map(|c| normalize_key(c))
            .filter(|c| !c.is_empty())
            .collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ecu in &self.ecus {
            let mut keys: Vec<String> = Vec::new();
            let push = |raw: &str, keys: &mut Vec<String>| {
                let key = normalize_key(raw);
                if !key.is_empty() && !keys.contains(&key) {
                    keys.push(key);
                }
            };
            push(&ecu.name, &mut keys);
            for ident in &ecu.auto_idents {
                push(&ident.diag_version, &mut keys);
                push(&ident.supplier, &mut keys);
                push(&ident.soft, &mut keys);
                push(&ident.version, &mut keys);
            }
            if keys.iter().any(|k| wanted.contains(k)) {
                out.push(ecu.file.clone());
            }
        }
        out
    }

    /// OEM section for a brand health report.
    pub fn health_for_brand(&self, brand_pack: &str) -> OemHealth {
        let vehicles: Vec<OemHealthVehicle> = self
            .brand_pack_vehicles(brand_pack)
            .into_iter()
            .map(|p| OemHealthVehicle {
                code: p.code.clone(),
                name: p.name.clone(),
                group: p.group.id().to_string(),
                can: p.can,
                doip: p.doip,
                matched_ecu_files: p.ecu_files.len(),
            })
            .collect();
        let matched_vehicles = vehicles
            .iter()
            .filter(|v| v.matched_ecu_files > 0)
            .count();
        let mut files: BTreeSet<&str> = BTreeSet::new();
        for vehicle in &vehicles {
            if let Some(project) = self.project_by_code(&vehicle.code) {
                for file in &project.ecu_files {
                    files.insert(file.as_str());
                }
            }
        }
        OemHealth {
            source: self.root.clone(),
            brand_pack: brand_pack.to_string(),
            vehicles_total: vehicles.len(),
            matched_vehicles,
            matched_ecu_files: files.len(),
            cache_hit: self.cache_hit,
            vehicles,
        }
    }

    /// Extract guided OEM routines (`0x31` requests) from a project's
    /// linked ECU files up to `limit` entries, plus the total routine count.
    pub fn guided_functions(
        &self,
        project: &OemProject,
        limit: usize,
    ) -> Result<(Vec<OemGuidedFunction>, usize)> {
        if limit == 0 {
            return Err(Error::Protocol(
                "guided function limit must be >= 1".into(),
            ));
        }
        let mut out = Vec::new();
        let mut total = 0usize;
        for file in &project.ecu_files {
            let path = self.ecu_dir.join(file);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(db) = EcuDatabase::parse_json(&text) else {
                continue;
            };
            for service in db.service_requests() {
                total += 1;
                if out.len() < limit {
                    out.push(OemGuidedFunction {
                        file: file.clone(),
                        ecu_name: db.meta.name.clone(),
                        name: service.request.name.clone(),
                        category: service.category,
                        routine_id: service.routine_id,
                        sent_bytes: spaced_hex(&service.request.sent_bytes),
                        received: service.request.received_items.len(),
                    });
                }
            }
        }
        Ok((out, total))
    }

    /// Search vehicles/ECUs from the cached index and requests/data by
    /// streaming ECU files. Stops once `limit` matches are collected (plus
    /// one look-ahead to set `truncated`); an optional project code/name
    /// restricts hits to that vehicle's linked ECU files.
    pub fn search(
        &self,
        query: &str,
        kind: OemSearchKind,
        project_filter: Option<&str>,
        limit: usize,
    ) -> Result<OemSearchResult> {
        let raw_query = query.trim();
        if raw_query.is_empty() {
            return Err(Error::Protocol("missing OEM search query".into()));
        }
        if limit == 0 {
            return Err(Error::Protocol("search limit must be >= 1".into()));
        }
        let project_filter = match project_filter {
            Some(raw) => Some(self.resolve_project(raw)?),
            None => None,
        };
        let filter_files: Option<BTreeSet<&str>> = project_filter
            .map(|p| p.ecu_files.iter().map(|f| f.as_str()).collect());

        let q_lower = raw_query.to_lowercase();
        let compact: String = raw_query.chars().filter(|c| !c.is_whitespace()).collect();
        let hex_part = compact
            .strip_prefix("0x")
            .or_else(|| compact.strip_prefix("0X"))
            .unwrap_or(&compact)
            .to_ascii_uppercase();
        let hex_query = !hex_part.is_empty()
            && hex_part.len() <= 24
            && hex_part.chars().all(|c| c.is_ascii_hexdigit());
        let query_u16: Option<u16> = if hex_query && hex_part.len() == 4 {
            u16::from_str_radix(&hex_part, 16).ok()
        } else {
            None
        };
        let query_did: Option<u16> = if hex_query {
            if hex_part.len() == 4 {
                query_u16
            } else if hex_part.len() == 6 && hex_part.starts_with("22") {
                u16::from_str_radix(&hex_part[2..], 16).ok()
            } else {
                None
            }
        } else {
            None
        };
        let query_routine = query_u16;
        // Longest sent-bytes substring worth matching without hitting every
        // 0x22 request.
        let hex_sent_needle: Option<&str> = if hex_query && hex_part.len() >= 4 && hex_part.len() <= 12 {
            Some(hex_part.as_str())
        } else {
            None
        };

        let mut matches: Vec<OemSearchHit> = Vec::new();
        let mut truncated = false;
        let mut files_scanned = 0usize;
        let mut skipped = 0usize;
        let selected_code = project_filter.map(|p| p.code.clone());

        // 1. Vehicle catalog matches.
        if matches!(kind, OemSearchKind::All | OemSearchKind::Vehicle) {
            for project in &self.projects {
                if let Some(code) = &selected_code {
                    if &project.code != code {
                        continue;
                    }
                }
                if project_matches(project, &q_lower) {
                    if matches.len() >= limit {
                        truncated = true;
                        break;
                    }
                    matches.push(OemSearchHit::Vehicle {
                        project: project.clone(),
                    });
                }
            }
        }

        // 2. ECU file metadata matches (file/name/protocol/auto-idents/ids).
        if !truncated && matches!(kind, OemSearchKind::All | OemSearchKind::Ecu) {
            for ecu in &self.ecus {
                if let Some(files) = &filter_files {
                    if !files.contains(ecu.file.as_str()) {
                        continue;
                    }
                }
                if ecu_matches(ecu, raw_query, &q_lower) {
                    if matches.len() >= limit {
                        truncated = true;
                        break;
                    }
                    matches.push(OemSearchHit::Ecu { ecu: ecu.clone() });
                }
            }
        }

        // 3. Request / data content matches streamed from ECU files.
        if !truncated && matches!(kind, OemSearchKind::All | OemSearchKind::Request | OemSearchKind::Data) {
            'files: for ecu in &self.ecus {
                if let Some(files) = &filter_files {
                    if !files.contains(ecu.file.as_str()) {
                        continue;
                    }
                }
                let path = self.ecu_dir.join(&ecu.file);
                let Ok(text) = std::fs::read_to_string(&path) else {
                    skipped += 1;
                    continue;
                };
                let Ok(db) = EcuDatabase::parse_json(&text) else {
                    skipped += 1;
                    continue;
                };
                files_scanned += 1;
                let projects = self.projects_for_file(&ecu.file);

                if matches!(kind, OemSearchKind::All | OemSearchKind::Request) {
                    for req in &db.requests {
                        let did = req.read_did();
                        let routine_id = request_routine_id(req);
                        let category = request_kind(req);
                        let sent_compact: String = req
                            .sent_bytes_raw
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>()
                            .to_ascii_uppercase();
                        let name_lower = req.name.to_lowercase();
                        let matched = name_lower.contains(&q_lower)
                            || category.contains(&q_lower)
                            || (hex_sent_needle
                                .is_some_and(|needle| sent_compact.contains(needle)))
                            || (query_did.is_some() && did.is_some() && did == query_did)
                            || (query_routine.is_some()
                                && routine_id.is_some()
                                && routine_id == query_routine);
                        if matched {
                            if matches.len() >= limit {
                                truncated = true;
                                break 'files;
                            }
                            matches.push(OemSearchHit::Request {
                                file: ecu.file.clone(),
                                ecu_name: db.meta.name.clone(),
                                projects: projects.clone(),
                                name: req.name.clone(),
                                category,
                                did,
                                routine_id,
                                sent_bytes: spaced_hex(&req.sent_bytes),
                                received: req.received_items.len(),
                            });
                        }
                    }
                }

                if matches!(kind, OemSearchKind::All | OemSearchKind::Data) {
                    for data in &db.data {
                        let matched = data.name.to_lowercase().contains(&q_lower)
                            || data.description.to_lowercase().contains(&q_lower)
                            || data.unit.to_lowercase().contains(&q_lower);
                        if matched {
                            if matches.len() >= limit {
                                truncated = true;
                                break 'files;
                            }
                            matches.push(OemSearchHit::Data {
                                file: ecu.file.clone(),
                                ecu_name: db.meta.name.clone(),
                                projects: projects.clone(),
                                name: data.name.clone(),
                                unit: data.unit.clone(),
                                description: data.description.clone(),
                                bytes: data.bytescount,
                                bits: data.bitscount,
                            });
                        }
                    }
                }
            }
        }

        Ok(OemSearchResult {
            query: raw_query.to_string(),
            kind,
            project: selected_code,
            matches,
            truncated,
            files_scanned,
            skipped_files: skipped,
        })
    }
}

fn project_matches(project: &OemProject, q_lower: &str) -> bool {
    project.code.to_lowercase().contains(q_lower)
        || project.name.to_lowercase().contains(q_lower)
        || project.key.to_lowercase().contains(q_lower)
        || project.group.id().contains(q_lower)
        || project.group.display().to_lowercase().contains(q_lower)
}

fn ecu_matches(ecu: &OemEcuFile, raw_query: &str, q_lower: &str) -> bool {
    if ecu.file.to_lowercase().contains(q_lower)
        || ecu.name.to_lowercase().contains(q_lower)
        || ecu.protocol.to_lowercase().contains(q_lower)
    {
        return true;
    }
    if ecu
        .declared_projects
        .iter()
        .any(|p| p.to_lowercase().contains(q_lower))
    {
        return true;
    }
    for ident in &ecu.auto_idents {
        if ident.diag_version.to_lowercase().contains(q_lower)
            || ident.supplier.to_lowercase().contains(q_lower)
            || ident.soft.to_lowercase().contains(q_lower)
            || ident.version.to_lowercase().contains(q_lower)
        {
            return true;
        }
    }
    let compact: String = raw_query.chars().filter(|c| !c.is_whitespace()).collect();
    let hex = compact
        .strip_prefix("0x")
        .or_else(|| compact.strip_prefix("0X"))
        .or_else(|| compact.strip_prefix("0X"))
        .unwrap_or(&compact);
    if !hex.is_empty()
        && hex.len() <= 8
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        if let Ok(value) = u32::from_str_radix(hex, 16) {
            if ecu.send_id == Some(value) || ecu.recv_id == Some(value) {
                return true;
            }
        }
        // lowercase `0x` prefix handled above; also accept bare uppercase.
        let lower_hex = compact.to_ascii_lowercase();
        if let Some(rest) = lower_hex.strip_prefix("0x") {
            if let Ok(value) = u32::from_str_radix(rest, 16) {
                if ecu.send_id == Some(value) || ecu.recv_id == Some(value) {
                    return true;
                }
            }
        }
    }
    false
}

fn request_routine_id(req: &EcuRequestDef) -> Option<u16> {
    if req.sent_bytes.len() >= 4 && req.sent_bytes[0] == 0x31 {
        Some(u16::from_be_bytes([req.sent_bytes[2], req.sent_bytes[3]]))
    } else {
        None
    }
}

fn request_kind(req: &EcuRequestDef) -> &'static str {
    match req.sent_bytes.first() {
        Some(0x31) => service_category(&req.name),
        Some(0x22) if req.read_did().is_some() => "read-did",
        Some(0x2E) | Some(0x2F) | Some(0x3D) => "write-or-control",
        _ => "other",
    }
}

fn spaced_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const PROJECTS: &str = r#"{
      "projects": {
        "All": {
          "code": "ALL",
          "addressing": {"00": ["CAN", "Primary CAN network"]},
          "snat": {}, "dnat": {}, "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[X52] - Dacia Logan": {
          "code": "X52",
          "addressing": {
            "00": ["CAN", "Primary CAN network"],
            "01": ["ABS-VDC", "ABS-VDC"],
            "02": ["Injection", "Engine management"],
            "83": ["UCH", "Body control"],
            "FF": ["CAN2", "Secondary CAN network"]
          },
          "snat": {"01": "760", "02": "7E0", "83": "720"},
          "dnat": {"01": "740", "02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[X79PH2] - Dacia Duster Ph2": {
          "code": "X79PH2",
          "addressing": {"02": ["Injection", "Engine"], "09": ["Airbag", "SRS"]},
          "snat": {"02": "7E0"}, "dnat": {"02": "7E8"},
          "snat_ext": {"02": "18DAF12D"}, "dnat_ext": {"02": "18DA2DF1"},
          "DoIP": {"Injection": 119}
        },
        "[W205] - Daimler w205": {
          "code": "W205",
          "addressing": {"02": ["ME", "Engine"]},
          "snat": {"02": "7E0"}, "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[XPIV_C1A] - Ddt_Training DDT-Training C1A": {
          "code": "XPIV_C1A",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"}, "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        }
      }
    }"#;

    const X52_EMS: &str = r#"{
      "endian": "Big",
      "ecuname": "EMS_X52",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8", "baudrate": 500000},
      "autoidents": [{"diagversion": "68", "supplier": "S300", "soft": "SW01", "version": "1000"}],
      "devices": [],
      "requests": [
        {"name": "ReadEngineSpeed", "sentbytes": "22 20 01",
         "receivebyte_dataitems": {"EngineSpeed": {"firstbyte": 4}}},
        {"name": "ReadDpfSoot", "sentbytes": "22200F",
         "receivebyte_dataitems": {"SootMass": {"firstbyte": 4}}},
        {"name": "DpfRegeneration", "sentbytes": "31 01 02 01",
         "receivebyte_dataitems": {"RegenStatus": {"firstbyte": 5}}},
        {"name": "InjectorLearn", "sentbytes": "31010202",
         "receivebyte_dataitems": {}}
      ],
      "data": {
        "EngineSpeed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                        "step": 1, "offset": 0, "divideby": 4, "unit": "rpm",
                        "description": "Engine speed"},
        "SootMass": {"bitscount": 16, "bytescount": 2, "scaled": true,
                     "step": 1, "offset": 0, "divideby": 10, "unit": "g",
                     "description": "DPF soot mass"},
        "RegenStatus": {"bitscount": 8, "bytescount": 1,
                        "lists": {"0": "idle", "1": "active"}}
      }
    }"#;

    const X52_UCH: &str = r#"{
      "endian": "Big",
      "ecuname": "UCH_X52",
      "obd": {"protocol": "CAN", "send_id": "720", "recv_id": "728", "baudrate": 500000},
      "autoidents": [],
      "devices": [],
      "requests": [
        {"name": "ReadVin", "sentbytes": "22F190",
         "receivebyte_dataitems": {"Vin": {"firstbyte": 4}}}
      ],
      "data": {"Vin": {"bytescount": 17, "bitscount": 136, "bytesascii": true}}
    }"#;

    const X79_ABS: &str = r#"{
      "endian": "Big",
      "ecuname": "ABS_X79",
      "obd": {"protocol": "CAN", "send_id": "760", "recv_id": "740", "baudrate": 500000},
      "autoidents": [{"diagversion": "0A", "supplier": "BOSCH", "soft": "ABS01", "version": "12"}],
      "devices": [],
      "requests": [
        {"name": "ReadWheelSpeed", "sentbytes": "222001",
         "receivebyte_dataitems": {"WheelSpeed": {"firstbyte": 4}}}
      ],
      "data": {"WheelSpeed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                              "step": 1, "offset": 0, "divideby": 10, "unit": "km/h"}}
    }"#;

    fn fixture(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-oem-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ecu_dir = root.join("ecu-json");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::write(root.join("projects.json"), PROJECTS).unwrap();
        std::fs::write(ecu_dir.join("X52_EMS.json"), X52_EMS).unwrap();
        std::fs::write(ecu_dir.join("X52_UCH.json"), X52_UCH).unwrap();
        std::fs::write(ecu_dir.join("X79_ABS.json"), X79_ABS).unwrap();
        root
    }

    #[test]
    fn catalog_builds_vehicle_catalog_groups_and_file_links() {
        let root = fixture("catalog");
        let r = root.to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&root.join("cache.json").to_string_lossy())).unwrap();
        assert_eq!(cat.projects_total, 5);
        assert!(cat.has_all_project);
        assert_eq!(cat.projects.len(), 4);
        assert_eq!(cat.real_projects().len(), 3);
        assert_eq!(cat.training_projects().len(), 1);
        assert_eq!(cat.ecus.len(), 3);
        assert_eq!(cat.skipped_files.len(), 0);
        assert!(!cat.cache_hit);

        let x52 = cat.project_by_code("x52").unwrap();
        assert_eq!(x52.name, "Dacia Logan");
        assert_eq!(x52.group, OemGroup::Dacia);
        assert!(!x52.training);
        assert_eq!(x52.can, 3);
        assert_eq!(x52.doip, 0);
        assert_eq!(x52.ecu_files, vec!["X52_EMS.json", "X52_UCH.json"]);
        assert_eq!(x52.group.brand_pack(), Some("renault"));
        assert_eq!(x52.group.display(), "Dacia");

        let duster = cat.project_by_code("X79PH2").unwrap();
        assert_eq!(duster.ecu_files, vec!["X79_ABS.json"]);
        assert_eq!(duster.can, 1);
        assert_eq!(duster.doip, 1);
        assert_eq!(duster.group, OemGroup::Dacia);

        let mercedes = cat.project_by_code("W205").unwrap();
        assert_eq!(mercedes.group, OemGroup::Mercedes);
        assert_eq!(mercedes.group.brand_pack(), Some("mercedes"));
        assert!(mercedes.ecu_files.is_empty());

        let training = cat.project_by_code("XPIV_C1A").unwrap();
        assert!(training.training);
        assert_eq!(training.group, OemGroup::Training);
        assert_eq!(training.group.brand_pack(), None);

        let ems = cat.ecu_file_by_name("X52_EMS.json").unwrap();
        assert_eq!(ems.name, "EMS_X52");
        assert_eq!(ems.protocol, "CAN");
        assert_eq!(ems.send_id, Some(0x7E0));
        assert_eq!(ems.recv_id, Some(0x7E8));
        assert_eq!(ems.baudrate, Some(500_000));
        assert_eq!(ems.request_count, 4);
        assert_eq!(ems.data_count, 3);
        assert_eq!(ems.service_count, 2);
        assert_eq!(ems.did_read_count, 2);
        assert_eq!(ems.auto_idents.len(), 1);
        assert_eq!(ems.auto_idents[0].supplier, "S300");

        // Project ECU topology joins CAN + extended + DoIP ids.
        let ecus = cat.ecus_for_project(duster);
        assert_eq!(ecus.len(), 1);
        assert_eq!(ecus[0].name, "Injection");
        assert_eq!(ecus[0].request_id, Some(0x7E0));
        assert_eq!(ecus[0].request_id_ext, Some(0x18DAF12D));
        assert_eq!(ecus[0].doip, Some(119));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cache_round_trips_and_invalidates_on_new_file() {
        let root = fixture("cache");
        let r = root.to_string_lossy().to_string();
        let cache = root.join("cache.json");
        let c = cache.to_string_lossy().to_string();

        let first = OemCatalog::load(&r, Some(&c)).unwrap();
        assert!(!first.cache_hit);
        assert!(first.cache_written);
        let cache_text = std::fs::read_to_string(&cache).unwrap();
        assert!(cache_text.contains("\"version\":2"));
        assert!(cache_text.contains("\"manifest_present\":false"));
        assert!(cache_text.contains("X52_EMS.json"));

        let second = OemCatalog::load(&r, Some(&c)).unwrap();
        assert!(second.cache_hit);
        assert!(!second.cache_written);
        assert_eq!(second.ecus.len(), 3);
        assert_eq!(second.project_by_code("X52").unwrap().ecu_files.len(), 2);

        // A new ECU file changes the fingerprint -> cache rebuilds.
        std::fs::write(
            root.join("ecu-json").join("X52_BCM.json"),
            r#"{"endian":"Big","ecuname":"BCM_X52","obd":{"protocol":"CAN"},"requests":[],"data":{}}"#,
        )
        .unwrap();
        let third = OemCatalog::load(&r, Some(&c)).unwrap();
        assert!(!third.cache_hit);
        assert!(third.cache_written);
        assert_eq!(third.ecus.len(), 4);
        assert_eq!(third.project_by_code("X52").unwrap().ecu_files.len(), 3);

        // Malformed ECU files are skipped, not fatal.
        std::fs::write(root.join("ecu-json").join("broken.json"), "{not json").unwrap();
        let fourth = OemCatalog::load(&r, Some(&c)).unwrap();
        assert_eq!(fourth.ecus.len(), 4);
        assert_eq!(fourth.skipped_files, vec!["broken.json"]);

        // Without a cache path the default `.oem-index.cache.json` is used.
        let _ = std::fs::remove_file(root.join("ecu-json").join("broken.json"));
        let default_cache = root.join(".oem-index.cache.json");
        let fifth = OemCatalog::load(&r, None).unwrap();
        assert!(!fifth.cache_hit);
        assert!(default_cache.exists());
        let sixth = OemCatalog::load(&r, None).unwrap();
        assert!(sixth.cache_hit);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_covers_vehicle_ecu_request_and_data() {
        let root = fixture("search");
        let r = root.to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&root.join("cache.json").to_string_lossy())).unwrap();

        let res = cat.search("logan", OemSearchKind::All, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Vehicle { project } if project.code == "X52"));
        assert!(!res.truncated);

        let res = cat.search("dpf", OemSearchKind::All, None, 20).unwrap();
        assert_eq!(res.matches.len(), 3, "{:?}", res.matches);
        assert!(matches!(&res.matches[0], OemSearchHit::Request { name, category, did, .. }
            if name == "ReadDpfSoot" && *category == "read-did" && *did == Some(0x200F)));
        assert!(matches!(&res.matches[1], OemSearchHit::Request { name, category, routine_id, did, .. }
            if name == "DpfRegeneration" && *category == "dpf" && *routine_id == Some(0x0201) && did.is_none()));
        assert!(matches!(&res.matches[2], OemSearchHit::Data { name, unit, .. }
            if name == "SootMass" && unit == "g"));

        // Request search by DID and by full sent bytes.
        let res = cat.search("22200F", OemSearchKind::Request, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Request { name, did, .. }
            if name == "ReadDpfSoot" && *did == Some(0x200F)));

        let res = cat.search("2001", OemSearchKind::Request, None, 20).unwrap();
        assert_eq!(res.matches.len(), 2);
        let res = cat.search("0202", OemSearchKind::Request, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Request { name, routine_id, category, .. }
            if name == "InjectorLearn" && *routine_id == Some(0x0202) && *category == "injector"));

        // ECU metadata search: name, auto-ident supplier, CAN id.
        let res = cat.search("abs_x79", OemSearchKind::Ecu, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Ecu { ecu } if ecu.name == "ABS_X79"));
        let res = cat.search("S300", OemSearchKind::Ecu, None, 20).unwrap();
        assert!(matches!(&res.matches[0], OemSearchHit::Ecu { ecu } if ecu.name == "EMS_X52"));
        let res = cat.search("7E0", OemSearchKind::Ecu, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Ecu { ecu } if ecu.file == "X52_EMS.json"));

        // Data search by description/unit.
        let res = cat.search("soot", OemSearchKind::Data, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Data { name, description, .. }
            if name == "SootMass" && description == "DPF soot mass"));

        // Vehicle search by code and by brand group name.
        let res = cat.search("x79ph2", OemSearchKind::Vehicle, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Vehicle { project } if project.code == "X79PH2"));
        let res = cat.search("daimler", OemSearchKind::Vehicle, None, 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_project_filter_limit_and_errors() {
        let root = fixture("filter");
        let r = root.to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&root.join("cache.json").to_string_lossy())).unwrap();

        // X52 links only X52_EMS + X52_UCH, so the shared DID 0x2001 matches once.
        let res = cat.search("2001", OemSearchKind::Request, Some("X52"), 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Request { name, file, .. }
            if name == "ReadEngineSpeed" && file == "X52_EMS.json"));
        // X79PH2 links only X79_ABS -> ReadWheelSpeed.
        let res = cat.search("2001", OemSearchKind::Request, Some("duster"), 20).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(matches!(&res.matches[0], OemSearchHit::Request { name, .. } if name == "ReadWheelSpeed"));

        // Limit truncates and flags it.
        let res = cat.search("dpf", OemSearchKind::All, None, 1).unwrap();
        assert_eq!(res.matches.len(), 1);
        assert!(res.truncated);

        // Vehicle matches are filtered by project too.
        let res = cat.search("dacia", OemSearchKind::Vehicle, Some("X52"), 20).unwrap();
        assert_eq!(res.matches.len(), 1);

        // Ambiguous / unknown projects and empty queries are errors.
        assert!(cat.resolve_project("Dacia").is_err());
        assert!(cat.resolve_project("Nope").is_err());
        assert!(cat.search("", OemSearchKind::All, None, 20).is_err());
        assert!(cat.search("dpf", OemSearchKind::All, None, 0).is_err());
        assert!(cat.search("dpf", OemSearchKind::All, Some("Nope"), 20).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn vehicle_guided_functions_and_simulator_run() {
        let root = fixture("guided");
        let r = root.to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&root.join("cache.json").to_string_lossy())).unwrap();
        let x52 = cat.resolve_project("X52").unwrap();

        let (guided, total) = cat.guided_functions(x52, 50).unwrap();
        assert_eq!(total, 2);
        assert_eq!(guided.len(), 2);
        assert_eq!(guided[0].file, "X52_EMS.json");
        assert_eq!(guided[0].ecu_name, "EMS_X52");
        assert_eq!(guided[0].name, "DpfRegeneration");
        assert_eq!(guided[0].routine_id, Some(0x0201));
        assert_eq!(guided[0].category, "dpf");
        assert_eq!(guided[0].sent_bytes, "31 01 02 01");
        assert_eq!(guided[1].name, "InjectorLearn");
        assert_eq!(guided[1].routine_id, Some(0x0202));
        assert_eq!(guided[1].category, "injector");

        let (limited, total) = cat.guided_functions(x52, 1).unwrap();
        assert_eq!(limited.len(), 1);
        assert_eq!(total, 2);
        assert!(cat.guided_functions(x52, 0).is_err());

        // Guided OEM routines execute in the imported-data simulator.
        let ems = cat.ecu_file_by_name("X52_EMS.json").unwrap();
        let input = std::fs::read_to_string(root.join("ecu-json").join(&ems.file)).unwrap();
        let db = crate::ddt4all_ecu::EcuDatabase::parse_json(&input).unwrap();
        let req = db.request_by_name("DpfRegeneration").unwrap();
        let mut transport = crate::ddt4all_ecu::ImportedTransport::new(db.clone());
        let mut client = crate::uds::UdsClient::new(
            &mut transport,
            crate::transport::SafetyMode::Simulation,
        );
        let run = crate::ddt4all_ecu::run_service_request(
            &mut client,
            &db,
            req,
            0x7E0,
            crate::ddt4all_ecu::ServiceAction::Start,
        )
        .unwrap();
        assert_eq!(run.routine_id, Some(0x0201));
        assert_eq!(run.status, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn brand_pack_and_health_aggregation() {
        let root = fixture("pack");
        let r = root.to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&root.join("cache.json").to_string_lossy())).unwrap();

        let renault = cat.brand_pack_vehicles("renault");
        assert_eq!(renault.len(), 2);
        assert_eq!(renault[0].code, "X52");
        assert_eq!(renault[1].code, "X79PH2");
        let mercedes = cat.brand_pack_vehicles("mercedes");
        assert_eq!(mercedes.len(), 1);
        assert!(cat.brand_pack_vehicles("vag").is_empty());

        let health = cat.health_for_brand("renault");
        assert_eq!(health.brand_pack, "renault");
        assert_eq!(health.vehicles_total, 2);
        assert_eq!(health.matched_vehicles, 2);
        assert_eq!(health.matched_ecu_files, 3);
        assert_eq!(health.vehicles.len(), 2);
        assert_eq!(health.vehicles[0].matched_ecu_files, 2);
        let json = crate::json::stringify(&health.to_json());
        assert!(json.contains("\"brand_pack\":\"renault\""), "{json}");
        assert!(json.contains("\"matched_ecu_files\":3"), "{json}");

        // Normalized auto-ident lookup (identify auto-match helper).
        let matched = cat.match_ecu_files(&["sw01".to_string(), "nope".to_string()]);
        assert_eq!(matched, vec!["X52_EMS.json"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn manifest_links_projects_by_declared_codes_and_skips_db_json() {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-oem-{}-manifest",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ecu_dir = root.join("ecu-json");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::write(
            root.join("projects.json"),
            r#"{
              "projects": {
                "All": {"code":"ALL","addressing":{},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[X52] - Dacia Logan": {"code":"X52","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[X90] - Dacia Sandero": {"code":"X90","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[X99PH3] - Renault Trafic Test Ph3": {"code":"X99PH3","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(ecu_dir.join("X52_EMS.json"), X52_EMS).unwrap();
        std::fs::write(
            ecu_dir.join("mystery_ecu.json"),
            r#"{"endian":"Big","ecuname":"MECHATRONIC_X90","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"requests":[{"name":"ReadSootTest","sentbytes":"221234","receivebyte_dataitems":{}}],"data":{}}"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("base_x99.json"),
            r#"{"endian":"Big","ecuname":"BASE_X99","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"requests":[],"data":{}}"#,
        )
        .unwrap();
        let manifest = r#"{"X52_EMS.json":{"projects":["x52","x90"],"ecuname":"EMS_X52"},"mystery_ecu.json":{"projects":["x90"],"ecuname":"MECHATRONIC_X90"},"base_x99.json":{"projects":["x99"],"ecuname":"BASE_X99"}}"#;
        std::fs::write(ecu_dir.join("db.json"), manifest).unwrap();

        let r = root.to_string_lossy().to_string();
        let cache = root.join("cache.json").to_string_lossy().to_string();
        let cat = OemCatalog::load(&r, Some(&cache)).unwrap();
        assert!(cat.manifest_present);
        assert_eq!(cat.manifest_entries, 3);
        assert_eq!(cat.ecus.len(), 3);
        assert!(cat.ecu_file_by_name("db.json").is_none());
        assert_eq!(cat.project_by_code("X52").unwrap().ecu_files, vec!["X52_EMS.json"]);
        assert_eq!(
            cat.project_by_code("X90").unwrap().ecu_files,
            vec!["X52_EMS.json", "mystery_ecu.json"]
        );
        // PH3 code falls back to the base x99 manifest code.
        assert_eq!(cat.project_by_code("X99PH3").unwrap().ecu_files, vec!["base_x99.json"]);
        assert_eq!(
            cat.ecu_file_by_name("X52_EMS.json").unwrap().declared_projects,
            vec!["x52".to_string(), "x90".to_string()]
        );
        let res = cat.search("x90", OemSearchKind::Ecu, None, 20).unwrap();
        assert_eq!(res.matches.len(), 2);

        let second = OemCatalog::load(&r, Some(&cache)).unwrap();
        assert!(second.cache_hit);
        // Changing db.json changes the manifest fingerprint -> cache rebuilds.
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"X52_EMS.json":{"projects":["x52","x90","x99ph3"],"ecuname":"EMS_X52"},"mystery_ecu.json":{"projects":["x90"],"ecuname":"MECHATRONIC_X90"},"base_x99.json":{"projects":["x99"],"ecuname":"BASE_X99"}}"#,
        )
        .unwrap();
        let third = OemCatalog::load(&r, Some(&cache)).unwrap();
        assert!(!third.cache_hit);
        assert!(third
            .project_by_code("X99PH3")
            .unwrap()
            .ecu_files
            .contains(&"X52_EMS.json".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn group_classification_and_ph_token_rules() {
        assert_eq!(classify_project("Dacia Logan", "X52"), OemGroup::Dacia);
        assert_eq!(classify_project("Dacia BM Lada", "XGA"), OemGroup::Dacia);
        assert_eq!(classify_project("Nissan Qashqai", "J10"), OemGroup::Nissan);
        assert_eq!(classify_project("Daimler w205", "W205"), OemGroup::Mercedes);
        assert_eq!(classify_project("Lada Vesta", "XGF"), OemGroup::Lada);
        assert_eq!(classify_project("Renault Clio II", "X65"), OemGroup::Renault);
        assert_eq!(classify_project("Alpine A110", "AS1"), OemGroup::Renault);
        assert_eq!(classify_project("Rsm Koleos", "H45"), OemGroup::Renault);
        assert_eq!(classify_project("Contrôle Cop Contrôle COP C1A", "XCOP_C1A"), OemGroup::Training);
        assert_eq!(classify_project("Ddt_Training DDT-Training C1A", "XPIV_C1A"), OemGroup::Training);
        assert_eq!(match_token("X79PH2"), "X79");
        assert_eq!(match_token("hfe"), "HFE");
        assert_eq!(match_token("X1310"), "X1310");
        assert_eq!(match_token("PH12"), "PH12");
        assert!(filename_matches_token("BVR_ON_CAN_X52_Vdiag_0C.json", "X52"));
        assert!(!filename_matches_token("X520_other.json", "X52"));
        assert!(filename_matches_token("x52-ems.json", "X52"));
    }
}
