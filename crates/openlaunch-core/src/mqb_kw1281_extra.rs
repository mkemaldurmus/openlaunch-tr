//! WP10 lane `wp10-mqb-kw1281`: VAG MQB module description, J533 DTC table
//! and `kw1281test` reference inventory (std-only, offline).
//!
//! Local-only sources read under `data/staged/seedkey_and_routines/`:
//!
//! * `mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml` (308 KB) — Volkswagen AG
//!   PDU API module description file (`FILE_VERSION="27.2.0"`,
//!   `MVCI_PART2_STANDARD_VERSION="2.2.0"`). The file contains 9 module types,
//!   12 protocol definitions, 54 resources, 4 bus types, 28 IO controls,
//!   222 communication parameters, 188 error codes and 11 pin types. It is a
//!   PDU-layer description, **not** an ODX/ECU request database: it defines
//!   zero diagnostic request templates (`request_definitions = 0` is reported
//!   honestly rather than inventing request rows). The vendor files are
//!   Volkswagen AG's under their owner's terms (`THIRD_PARTY_NOTICES.md`);
//!   no explicit license applies to this file, so provenance license is
//!   `"unspecified"` and confidence is `oem_manual` (OEM technical descriptor,
//!   still never vehicle-verified).
//! * `mqb_contitool/src/contitool/core/dtc_j533.py` (118 KB) — generated
//!   `J533_DTCS` Python dictionary with 773 unique 3-byte UDS codes mapped to
//!   `(ODIS display code, RU description, EN description)`. Three entries
//!   have an empty display code (the source itself says they are inferred /
//!   absent from ODIS-E); empty strings are preserved as-is, never filled in.
//!   ContiTool is licensed under the PolyForm Noncommercial License 1.0.0
//!   with Additional Terms (`LICENSE`); confidence is `imported_unverified`.
//! * `vag-kw1281test/` — `gmenounos/kw1281test` (MIT, `LICENSE.txt`) C#
//!   reference implementation for VW KW1281 / KWP2000 over K-Line and
//!   TP2.0/CAN. The inventory records every regular file (121 files excluding
//!   `.git`), grounded C# enum tables (`BlockTitle` 36, `ControllerAddress` 11,
//!   `DiagnosticService` 22, `ResponseCode` 29, `EcuProtocol` 2), cluster
//!   declarations (`Cluster/*.cs`), deterministic protocol token mentions and
//!   exact-path file provenance. Confidence is `imported_unverified`.
//!
//! ## Provenance rule (mandatory)
//!
//! Every record struct and every JSON output carries `source`, `license`,
//! `confidence` and `vehicle_verified`. `confidence` is restricted to
//! [`Confidence`] (`oem_manual` / `multi_source_confirmed` /
//! `forum_reported` / `imported_unverified`). [`Provenance`] keeps
//! `vehicle_verified` private and hard-wired to `false` through
//! [`Provenance::new`]; nothing in this module can mark data verified on a
//! real vehicle. Missing/empty source fields are preserved, never guessed.
//!
//! ## Grounded simulator smoke
//!
//! None of the three sources defines a UDS request/response CAN id pair or a
//! UDS DID: `MDF_VW.xml` carries PDU protocol/resource definitions (its
//! numeric IDs are PDU resource ids, not CAN ids), `dtc_j533.py` carries
//! gateway DTC rows, and `kw1281test` is a KW1281/KWP2000 C# reference.
//! Therefore the simulator smoke test uses only the crate's existing VAG
//! brand pack (`brands::by_id("vag")`, engine pair `0x7E0`/`0x7E8`) and DIDs
//! already grounded in the crate simulator/live catalog (`0x2001` in
//! `signals::SIGNAL_CATALOG` and `sim.rs`, `0xF190` VIN in `uds.rs`/`sim.rs`)
//! with `sim::MockTransport` and `ddt4all_ecu::simulate_read_did`. No id or
//! DID is invented here.
//!
//! Deterministic JSON helpers back the future CLI:
//! `mqb-extra <dir> summary | mdf [filter] | j533 [code]`, where `<dir>` may
//! be the `staged/seedkey_and_routines` directory, the `data` root, the
//! `mqb_contitool` / `VW_PDUAPI_27.2` directory, or the direct file/tree path.

use crate::json::Json;
use crate::transport::{Error, Result};
use crate::xml::{self, Element};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Constants & provenance
// ---------------------------------------------------------------------------

/// Logical source root (relative to the repository data directory).
pub const SEEDKEY_ROOT: &str = "data/staged/seedkey_and_routines";
/// Exact file path of the VAG PDU API module description inside `data/`.
pub const MDF_VW_SOURCE: &str =
    "data/staged/seedkey_and_routines/mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml";
/// Upstream repository of `mqb_contitool`.
pub const MQB_UPSTREAM: &str = "https://github.com/perkthefox/mqb_contitool";
/// Exact file path of the J533 DTC table inside `data/`.
pub const J533_SOURCE: &str =
    "data/staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py";
/// Exact directory path of the `kw1281test` checkout inside `data/`.
pub const KW1281TEST_SOURCE_ROOT: &str =
    "data/staged/seedkey_and_routines/vag-kw1281test";
/// Upstream repository of `kw1281test`.
pub const KW1281TEST_UPSTREAM: &str = "https://github.com/gmenounos/kw1281test";

/// License tag for the Volkswagen AG PDU file (owner terms, no explicit
/// license in the source tree).
pub const MDF_LICENSE: &str = "unspecified";
/// ContiTool's license (its own Python sources, including `dtc_j533.py`).
pub const J533_LICENSE: &str = "PolyForm-Noncommercial-1.0.0";
/// `gmenounos/kw1281test` license (`LICENSE.txt`).
pub const KW1281TEST_LICENSE: &str = "MIT";

/// Fixed provenance marker: records in this module are never verified on a
/// real vehicle. Kept public for tests/callers that assert the invariant.
pub const VEHICLE_VERIFIED: bool = false;

/// Confidence tier vocabulary fixed by WP10 (exactly four values).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    OemManual,
    MultiSourceConfirmed,
    ForumReported,
    ImportedUnverified,
}

impl Confidence {
    pub const ALL: &'static [Confidence] = &[
        Confidence::OemManual,
        Confidence::MultiSourceConfirmed,
        Confidence::ForumReported,
        Confidence::ImportedUnverified,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Confidence::OemManual => "oem_manual",
            Confidence::MultiSourceConfirmed => "multi_source_confirmed",
            Confidence::ForumReported => "forum_reported",
            Confidence::ImportedUnverified => "imported_unverified",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|confidence| confidence.as_str() == value)
    }
}

/// Per-record provenance. `vehicle_verified` is private and always `false`:
/// constructing through [`Provenance::new`] is the only way to build one, and
/// it cannot be flipped to `true`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub source: String,
    pub license: String,
    pub confidence: Confidence,
    vehicle_verified: bool,
}

impl Provenance {
    pub fn new(
        source: impl Into<String>,
        license: impl Into<String>,
        confidence: Confidence,
    ) -> Self {
        Provenance {
            source: source.into(),
            license: license.into(),
            confidence,
            vehicle_verified: VEHICLE_VERIFIED,
        }
    }

    /// Always `false`; data in this module is never verified on a vehicle.
    pub fn vehicle_verified(&self) -> bool {
        self.vehicle_verified
    }

    /// The four mandatory provenance fields as JSON object entries.
    pub fn json_fields(&self) -> Vec<(String, Json)> {
        vec![
            ("source".to_string(), Json::String(self.source.clone())),
            ("license".to_string(), Json::String(self.license.clone())),
            (
                "confidence".to_string(),
                Json::String(self.confidence.as_str().to_string()),
            ),
            ("vehicle_verified".to_string(), Json::Bool(self.vehicle_verified())),
        ]
    }

    pub fn to_json(&self) -> Json {
        Json::Object(self.json_fields())
    }
}

fn mdf_provenance() -> Provenance {
    Provenance::new(MDF_VW_SOURCE, MDF_LICENSE, Confidence::OemManual)
}

fn j533_provenance() -> Provenance {
    Provenance::new(
        J533_SOURCE,
        J533_LICENSE,
        Confidence::ImportedUnverified,
    )
}

fn kw1281test_root_provenance() -> Provenance {
    Provenance::new(
        KW1281TEST_UPSTREAM,
        KW1281TEST_LICENSE,
        Confidence::ImportedUnverified,
    )
}

fn kv(key: &str, value: Json) -> (String, Json) {
    (key.to_string(), value)
}

fn jstr(value: &str) -> Json {
    Json::String(value.to_string())
}

fn jnum(value: usize) -> Json {
    Json::Number(value as f64)
}

fn jstr_array(items: &[String]) -> Json {
    Json::Array(items.iter().map(|item| Json::String(item.clone())).collect())
}

fn count_map_json(map: &BTreeMap<String, usize>) -> Json {
    Json::Object(
        map.iter()
            .map(|(key, count)| (key.clone(), jnum(*count)))
            .collect(),
    )
}

fn with_provenance(mut fields: Vec<(String, Json)>, provenance: &Provenance) -> Json {
    fields.extend(provenance.json_fields());
    Json::Object(fields)
}

fn query_tokens(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .collect()
}

fn matches_tokens_lower(haystack_lower: &str, tokens: &[String]) -> bool {
    !tokens.is_empty() && tokens.iter().all(|token| haystack_lower.contains(token))
}

// ---------------------------------------------------------------------------
// File / path loading helpers
// ---------------------------------------------------------------------------

fn read_text_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    let text = String::from_utf8(bytes)
        .map_err(|e| Error::Protocol(format!("{}: invalid UTF-8: {e}", path.display())))?;
    Ok(text
        .strip_prefix('\u{feff}')
        .map(str::to_string)
        .unwrap_or(text))
}

fn resolve_source_file(dir: &str, candidates: &[&str], what: &str) -> Result<PathBuf> {
    let base = Path::new(dir);
    if base.is_file() {
        return Ok(base.to_path_buf());
    }
    for rel in candidates {
        let candidate = if rel.is_empty() {
            base.to_path_buf()
        } else {
            base.join(rel)
        };
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(Error::Io(format!(
        "missing {what} under '{dir}' (tried {})",
        candidates.join(", ")
    )))
}

fn resolve_source_dir(
    dir: &str,
    candidates: &[&str],
    marker: &str,
    what: &str,
) -> Result<PathBuf> {
    let base = Path::new(dir);
    for rel in candidates {
        let candidate = if rel.is_empty() {
            base.to_path_buf()
        } else {
            base.join(rel)
        };
        if candidate.join(marker).is_file() {
            return Ok(candidate);
        }
    }
    Err(Error::Io(format!(
        "missing {what} under '{dir}' (expected {marker} in one of: {})",
        candidates.join(", ")
    )))
}

const MDF_FILE_CANDIDATES: &[&str] = &[
    "mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml",
    "dpdu/VW_PDUAPI_27.2/MDF_VW.xml",
    "VW_PDUAPI_27.2/MDF_VW.xml",
    "staged/seedkey_and_routines/mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml",
    "data/staged/seedkey_and_routines/mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml",
];

const J533_FILE_CANDIDATES: &[&str] = &[
    "mqb_contitool/src/contitool/core/dtc_j533.py",
    "src/contitool/core/dtc_j533.py",
    "contitool/core/dtc_j533.py",
    "dtc_j533.py",
    "staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py",
    "data/staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py",
];

const KW1281TEST_DIR_CANDIDATES: &[&str] = &[
    "",
    "vag-kw1281test",
    "staged/seedkey_and_routines/vag-kw1281test",
    "data/staged/seedkey_and_routines/vag-kw1281test",
];

// ---------------------------------------------------------------------------
// MDF_VW.xml
// ---------------------------------------------------------------------------

/// One `<PINTYPE>` definition (e.g. `ID_HI` -> id 0, `HI`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfPinType {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub provenance: Provenance,
}

impl MdfPinType {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("kind", jstr("pin_type")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
            ],
            &self.provenance,
        )
    }
}

/// One module type (`<MODULETYPE>`): supported MVCI modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfModule {
    pub id: u32,
    pub short_name: String,
    pub description: String,
    pub resource_refs: Vec<String>,
    pub conflict_groups: Vec<Vec<String>>,
    pub io_ctrl_refs: Vec<String>,
    pub provenance: Provenance,
}

impl MdfModule {
    pub fn to_json(&self) -> Json {
        let groups = Json::Array(
            self.conflict_groups
                .iter()
                .map(|group| jstr_array(group))
                .collect(),
        );
        with_provenance(
            vec![
                kv("kind", jstr("module")),
                kv("id", jnum(self.id as usize)),
                kv("short_name", jstr(&self.short_name)),
                kv("description", jstr(&self.description)),
                kv("resource_refs", jstr_array(&self.resource_refs)),
                kv("conflict_groups", groups),
                kv("io_ctrl_refs", jstr_array(&self.io_ctrl_refs)),
            ],
            &self.provenance,
        )
    }
}

/// One communication-parameter override inside a protocol or bus type
/// (`<COMPARAM_REF>` wrapper).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfParamOverride {
    pub comparam_ref: String,
    pub default_value: String,
    pub min_value: Option<String>,
    pub max_value: Option<String>,
    pub provenance: Provenance,
}

impl MdfParamOverride {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("kind", jstr("param_override")),
                kv("comparam_ref", jstr(&self.comparam_ref)),
                kv("default_value", jstr(&self.default_value)),
                kv(
                    "min_value",
                    self.min_value.as_deref().map(jstr).unwrap_or(Json::Null),
                ),
                kv(
                    "max_value",
                    self.max_value.as_deref().map(jstr).unwrap_or(Json::Null),
                ),
            ],
            &self.provenance,
        )
    }
}

/// One top-level `<PROTOCOL>` definition (e.g. `MSP_KW1281_on_ISO_9141_2`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfProtocol {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub params: Vec<MdfParamOverride>,
    pub provenance: Provenance,
}

impl MdfProtocol {
    pub fn to_json(&self) -> Json {
        let params = Json::Array(self.params.iter().map(MdfParamOverride::to_json).collect());
        with_provenance(
            vec![
                kv("kind", jstr("protocol")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
                kv("param_override_count", jnum(self.params.len())),
                kv("param_overrides", params),
            ],
            &self.provenance,
        )
    }
}

/// One pin mapping inside a resource (`<PIN_ON_MODULE>` wrapper).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfResourcePin {
    pub pin: u32,
    pub pin_type_ref: String,
    pub provenance: Provenance,
}

impl MdfResourcePin {
    fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("pin", jnum(self.pin as usize)),
                kv("pin_type_ref", jstr(&self.pin_type_ref)),
            ],
            &self.provenance,
        )
    }
}

/// One top-level `<RESOURCE>` definition (canvas/pins/bus/protocol).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfResource {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub description: String,
    pub pins: Vec<MdfResourcePin>,
    pub bustype_ref: String,
    pub protocol_ref: String,
    pub provenance: Provenance,
}

impl MdfResource {
    pub fn to_json(&self) -> Json {
        let pins = Json::Array(self.pins.iter().map(MdfResourcePin::to_json).collect());
        with_provenance(
            vec![
                kv("kind", jstr("resource")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
                kv("description", jstr(&self.description)),
                kv("pins", pins),
                kv("bustype_ref", jstr(&self.bustype_ref)),
                kv("protocol_ref", jstr(&self.protocol_ref)),
            ],
            &self.provenance,
        )
    }
}

/// One top-level `<BUSTYPE>` definition (CAN, K-Line, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfBusType {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub params: Vec<MdfParamOverride>,
    pub provenance: Provenance,
}

impl MdfBusType {
    pub fn to_json(&self) -> Json {
        let params = Json::Array(self.params.iter().map(MdfParamOverride::to_json).collect());
        with_provenance(
            vec![
                kv("kind", jstr("bustype")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
                kv("param_override_count", jnum(self.params.len())),
                kv("param_overrides", params),
            ],
            &self.provenance,
        )
    }
}

/// One top-level `<COMPARAM>` definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfComparam {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub data_type: String,
    pub default_value: String,
    pub class: String,
    pub layer: String,
    pub provenance: Provenance,
}

impl MdfComparam {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("kind", jstr("comparam")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
                kv("data_type", jstr(&self.data_type)),
                kv("default_value", jstr(&self.default_value)),
                kv("class", jstr(&self.class)),
                kv("layer", jstr(&self.layer)),
            ],
            &self.provenance,
        )
    }
}

/// One top-level `<ERROR_CODE>` definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfErrorCode {
    pub id: u32,
    pub short_name: String,
    pub description: String,
    pub provenance: Provenance,
}

impl MdfErrorCode {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("kind", jstr("error_code")),
                kv("id", jnum(self.id as usize)),
                kv("short_name", jstr(&self.short_name)),
                kv("description", jstr(&self.description)),
            ],
            &self.provenance,
        )
    }
}

/// One `<IO_CTRL>` definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfIoCtrl {
    pub id: u32,
    pub eid: String,
    pub short_name: String,
    pub provenance: Provenance,
}

impl MdfIoCtrl {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("kind", jstr("io_ctrl")),
                kv("id", jnum(self.id as usize)),
                kv("eid", jstr(&self.eid)),
                kv("short_name", jstr(&self.short_name)),
            ],
            &self.provenance,
        )
    }
}

/// Parsed `MDF_VW.xml` module description file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdfModuleDescription {
    pub file_version: String,
    pub part2_version: String,
    pub description: String,
    pub supplier_name: String,
    pub pin_types: Vec<MdfPinType>,
    pub modules: Vec<MdfModule>,
    pub protocols: Vec<MdfProtocol>,
    pub resources: Vec<MdfResource>,
    pub bus_types: Vec<MdfBusType>,
    pub io_ctrls: Vec<MdfIoCtrl>,
    pub comparams: Vec<MdfComparam>,
    pub error_codes: Vec<MdfErrorCode>,
    pub provenance: Provenance,
}

/// Borrowed reference to any parsed MDF definition record.
#[derive(Clone, Copy, Debug)]
pub enum MdfRecordRef<'a> {
    Module(&'a MdfModule),
    Protocol(&'a MdfProtocol),
    Resource(&'a MdfResource),
    BusType(&'a MdfBusType),
    IoCtrl(&'a MdfIoCtrl),
    Comparam(&'a MdfComparam),
    ErrorCode(&'a MdfErrorCode),
    PinType(&'a MdfPinType),
}

impl MdfRecordRef<'_> {
    pub fn kind(&self) -> &'static str {
        match self {
            MdfRecordRef::Module(_) => "module",
            MdfRecordRef::Protocol(_) => "protocol",
            MdfRecordRef::Resource(_) => "resource",
            MdfRecordRef::BusType(_) => "bustype",
            MdfRecordRef::IoCtrl(_) => "io_ctrl",
            MdfRecordRef::Comparam(_) => "comparam",
            MdfRecordRef::ErrorCode(_) => "error_code",
            MdfRecordRef::PinType(_) => "pin_type",
        }
    }

    /// Short name / primary key of the record.
    pub fn key(&self) -> &str {
        match self {
            MdfRecordRef::Module(m) => &m.short_name,
            MdfRecordRef::Protocol(p) => &p.short_name,
            MdfRecordRef::Resource(r) => &r.short_name,
            MdfRecordRef::BusType(b) => &b.short_name,
            MdfRecordRef::IoCtrl(i) => &i.short_name,
            MdfRecordRef::Comparam(c) => &c.short_name,
            MdfRecordRef::ErrorCode(e) => &e.short_name,
            MdfRecordRef::PinType(p) => &p.short_name,
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            MdfRecordRef::Module(m) => m.to_json(),
            MdfRecordRef::Protocol(p) => p.to_json(),
            MdfRecordRef::Resource(r) => r.to_json(),
            MdfRecordRef::BusType(b) => b.to_json(),
            MdfRecordRef::IoCtrl(i) => i.to_json(),
            MdfRecordRef::Comparam(c) => c.to_json(),
            MdfRecordRef::ErrorCode(e) => e.to_json(),
            MdfRecordRef::PinType(p) => p.to_json(),
        }
    }

    fn haystack(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        match self {
            MdfRecordRef::Module(m) => {
                parts.extend([
                    "module".to_string(),
                    "moduletype".to_string(),
                    m.id.to_string(),
                    m.short_name.clone(),
                    m.description.clone(),
                ]);
            }
            MdfRecordRef::Protocol(p) => {
                parts.extend([
                    "protocol".to_string(),
                    p.id.to_string(),
                    p.eid.clone(),
                    p.short_name.clone(),
                ]);
                for param in &p.params {
                    append_param_haystack(&mut parts, param);
                }
            }
            MdfRecordRef::Resource(r) => {
                parts.extend([
                    "resource".to_string(),
                    r.id.to_string(),
                    r.eid.clone(),
                    r.short_name.clone(),
                    r.description.clone(),
                ]);
                for pin in &r.pins {
                    parts.push(pin.pin.to_string());
                    parts.push(pin.pin_type_ref.clone());
                }
                parts.push(r.bustype_ref.clone());
                parts.push(r.protocol_ref.clone());
            }
            MdfRecordRef::BusType(b) => {
                parts.extend([
                    "bustype".to_string(),
                    "bustype".to_string(),
                    b.id.to_string(),
                    b.eid.clone(),
                    b.short_name.clone(),
                ]);
                for param in &b.params {
                    append_param_haystack(&mut parts, param);
                }
            }
            MdfRecordRef::IoCtrl(i) => {
                parts.extend([
                    "io_ctrl".to_string(),
                    "io_ctrl".to_string(),
                    i.id.to_string(),
                    i.eid.clone(),
                    i.short_name.clone(),
                ]);
            }
            MdfRecordRef::Comparam(c) => {
                parts.extend([
                    "comparam".to_string(),
                    "comparam".to_string(),
                    c.id.to_string(),
                    c.eid.clone(),
                    c.short_name.clone(),
                    c.data_type.clone(),
                    c.default_value.clone(),
                    c.class.clone(),
                    c.layer.clone(),
                ]);
            }
            MdfRecordRef::ErrorCode(e) => {
                parts.extend([
                    "error_code".to_string(),
                    e.id.to_string(),
                    e.short_name.clone(),
                    e.description.clone(),
                ]);
            }
            MdfRecordRef::PinType(p) => {
                parts.extend([
                    "pin_type".to_string(),
                    p.id.to_string(),
                    p.eid.clone(),
                    p.short_name.clone(),
                ]);
            }
        }
        parts.join(" ")
    }
}

fn append_param_haystack(parts: &mut Vec<String>, param: &MdfParamOverride) {
    parts.push(param.comparam_ref.clone());
    parts.push(param.default_value.clone());
    if let Some(min) = &param.min_value {
        parts.push(min.clone());
    }
    if let Some(max) = &param.max_value {
        parts.push(max.clone());
    }
}

fn req_child<'a>(element: &'a Element, name: &str, ctx: &str) -> Result<&'a Element> {
    element
        .child(name)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing <{name}>")))
}

fn req_text(element: &Element, name: &str, ctx: &str) -> Result<String> {
    let child = req_child(element, name, ctx)?;
    let text = child.text_trimmed();
    if text.is_empty() {
        return Err(Error::Protocol(format!("{ctx}: empty <{name}>")));
    }
    Ok(text.to_string())
}

fn opt_text(element: &Element, name: &str, ctx: &str) -> Result<Option<String>> {
    match element.child(name) {
        None => Ok(None),
        Some(child) => {
            let text = child.text_trimmed();
            if text.is_empty() {
                Err(Error::Protocol(format!("{ctx}: empty <{name}>")))
            } else {
                Ok(Some(text.to_string()))
            }
        }
    }
}

fn req_attr<'a>(element: &'a Element, name: &str, ctx: &str) -> Result<&'a str> {
    element
        .attr(name)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing attribute {name}")))
}

fn parse_numeric_id(text: &str, ctx: &str) -> Result<u32> {
    text.parse::<u32>()
        .map_err(|_| Error::Protocol(format!("{ctx}: invalid numeric ID {text:?}")))
}

fn parse_param_overrides(
    element: &Element,
    ctx: &str,
    provenance: &Provenance,
) -> Result<Vec<MdfParamOverride>> {
    let mut out = Vec::new();
    for (index, wrapper) in element.children_named("COMPARAM_REF").enumerate() {
        let item_ctx = format!("{ctx}.COMPARAM_REF[{index}]");
        let default_value = req_text(wrapper, "DEFAULT_VALUE", &item_ctx)?;
        let min_value = opt_text(wrapper, "MIN_VALUE", &item_ctx)?;
        let max_value = opt_text(wrapper, "MAX_VALUE", &item_ctx)?;
        if min_value.is_some() != max_value.is_some() {
            return Err(Error::Protocol(format!(
                "{item_ctx}: incomplete MIN_VALUE/MAX_VALUE range"
            )));
        }
        let comparam = req_child(wrapper, "COMPARAM", &item_ctx)?;
        let comparam_ref = req_attr(comparam, "IDREF", &item_ctx)?.to_string();
        out.push(MdfParamOverride {
            comparam_ref,
            default_value,
            min_value,
            max_value,
            provenance: provenance.clone(),
        });
    }
    Ok(out)
}

fn check_unique_ids(category: &str, ids: &[(u32, &str)]) -> Result<()> {
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    for (id, name) in ids {
        if !seen.insert(*id) {
            return Err(Error::Protocol(format!(
                "MDF_VW.xml: duplicate {category} id {id} (at {name})"
            )));
        }
    }
    Ok(())
}

impl MdfModuleDescription {
    /// Parse `MDF_VW.xml` text with [`crate::xml::parse`].
    pub fn parse(input: &str) -> Result<Self> {
        let root = xml::parse(input)?;
        if root.name != "MVCI_MODULE_DESCRIPTION" {
            return Err(Error::Protocol(format!(
                "MDF_VW.xml: expected root <MVCI_MODULE_DESCRIPTION>, got <{}>",
                root.name
            )));
        }
        let root_ctx = "MDF_VW.xml root";
        let file_version = req_attr(&root, "FILE_VERSION", root_ctx)?.to_string();
        let part2_version =
            req_attr(&root, "MVCI_PART2_STANDARD_VERSION", root_ctx)?.to_string();
        let description = req_text(&root, "DESCRIPTION", root_ctx)?;
        let supplier_name = req_text(&root, "SUPPLIER_NAME", root_ctx)?;
        let provenance = mdf_provenance();

        let mut pin_types = Vec::new();
        for (index, element) in root.children_named("PINTYPE").enumerate() {
            let ctx = format!("MDF_VW.xml PINTYPE[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            pin_types.push(MdfPinType {
                id,
                eid,
                short_name,
                provenance: provenance.clone(),
            });
        }

        let mut modules = Vec::new();
        for (index, element) in root.children_named("MODULETYPE").enumerate() {
            let ctx = format!("MDF_VW.xml MODULETYPE[{index}]");
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let description = req_text(element, "DESCRIPTION", &ctx)?;
            let mut resource_refs = Vec::new();
            for reference in element.children_named("RESOURCE") {
                resource_refs.push(req_attr(reference, "IDREF", &ctx)?.to_string());
            }
            let mut conflict_groups = Vec::new();
            for (group_index, group) in element
                .children_named("RESOURCE_CONFLICT_GROUP")
                .enumerate()
            {
                let group_ctx = format!("{ctx}.RESOURCE_CONFLICT_GROUP[{group_index}]");
                let mut refs = Vec::new();
                for reference in group.children_named("RESOURCE") {
                    refs.push(req_attr(reference, "IDREF", &group_ctx)?.to_string());
                }
                conflict_groups.push(refs);
            }
            let mut io_ctrl_refs = Vec::new();
            for reference in element.children_named("IO_CTRL") {
                io_ctrl_refs.push(req_attr(reference, "IDREF", &ctx)?.to_string());
            }
            modules.push(MdfModule {
                id,
                short_name,
                description,
                resource_refs,
                conflict_groups,
                io_ctrl_refs,
                provenance: provenance.clone(),
            });
        }

        let mut resources = Vec::new();
        for (index, element) in root.children_named("RESOURCE").enumerate() {
            let ctx = format!("MDF_VW.xml RESOURCE[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let description = req_text(element, "DESCRIPTION", &ctx)?;
            let mut pins = Vec::new();
            for (pin_index, wrapper) in element.children_named("PIN_ON_MODULE").enumerate() {
                let pin_ctx = format!("{ctx}.PIN_ON_MODULE[{pin_index}]");
                let pin = parse_numeric_id(&req_text(wrapper, "PIN_ON_MODULE", &pin_ctx)?, &pin_ctx)?;
                let pin_type = req_child(wrapper, "PINTYPE", &pin_ctx)?;
                let pin_type_ref = req_attr(pin_type, "IDREF", &pin_ctx)?.to_string();
                pins.push(MdfResourcePin {
                    pin,
                    pin_type_ref,
                    provenance: provenance.clone(),
                });
            }
            let bustype_ref = req_attr(req_child(element, "BUSTYPE", &ctx)?, "IDREF", &ctx)?
                .to_string();
            let protocol_ref =
                req_attr(req_child(element, "PROTOCOL", &ctx)?, "IDREF", &ctx)?.to_string();
            resources.push(MdfResource {
                id,
                eid,
                short_name,
                description,
                pins,
                bustype_ref,
                protocol_ref,
                provenance: provenance.clone(),
            });
        }

        let mut protocols = Vec::new();
        for (index, element) in root.children_named("PROTOCOL").enumerate() {
            let ctx = format!("MDF_VW.xml PROTOCOL[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let params = parse_param_overrides(element, &ctx, &provenance)?;
            protocols.push(MdfProtocol {
                id,
                eid,
                short_name,
                params,
                provenance: provenance.clone(),
            });
        }

        let mut bus_types = Vec::new();
        for (index, element) in root.children_named("BUSTYPE").enumerate() {
            let ctx = format!("MDF_VW.xml BUSTYPE[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let params = parse_param_overrides(element, &ctx, &provenance)?;
            bus_types.push(MdfBusType {
                id,
                eid,
                short_name,
                params,
                provenance: provenance.clone(),
            });
        }

        let mut io_ctrls = Vec::new();
        for (index, element) in root.children_named("IO_CTRL").enumerate() {
            let ctx = format!("MDF_VW.xml IO_CTRL[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            io_ctrls.push(MdfIoCtrl {
                id,
                eid,
                short_name,
                provenance: provenance.clone(),
            });
        }

        let mut comparams = Vec::new();
        for (index, element) in root.children_named("COMPARAM").enumerate() {
            let ctx = format!("MDF_VW.xml COMPARAM[{index}]");
            let eid = req_attr(element, "EID", &ctx)?.to_string();
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let data_type = req_text(element, "DATA_TYPE", &ctx)?;
            let default_value = req_text(element, "DEFAULT_VALUE", &ctx)?;
            let class = req_text(element, "CLASS", &ctx)?;
            let layer = req_text(element, "LAYER", &ctx)?;
            comparams.push(MdfComparam {
                id,
                eid,
                short_name,
                data_type,
                default_value,
                class,
                layer,
                provenance: provenance.clone(),
            });
        }

        let mut error_codes = Vec::new();
        for (index, element) in root.children_named("ERROR_CODE").enumerate() {
            let ctx = format!("MDF_VW.xml ERROR_CODE[{index}]");
            let id = parse_numeric_id(&req_text(element, "ID", &ctx)?, &ctx)?;
            let short_name = req_text(element, "SHORT_NAME", &ctx)?;
            let description = req_text(element, "DESCRIPTION", &ctx)?;
            error_codes.push(MdfErrorCode {
                id,
                short_name,
                description,
                provenance: provenance.clone(),
            });
        }

        let mut seen_eids: BTreeSet<String> = BTreeSet::new();
        for (eid, ctx) in pin_types
            .iter()
            .map(|p| (&p.eid, "PINTYPE"))
            .chain(resources.iter().map(|r| (&r.eid, "RESOURCE")))
            .chain(protocols.iter().map(|p| (&p.eid, "PROTOCOL")))
            .chain(bus_types.iter().map(|b| (&b.eid, "BUSTYPE")))
            .chain(io_ctrls.iter().map(|i| (&i.eid, "IO_CTRL")))
            .chain(comparams.iter().map(|c| (&c.eid, "COMPARAM")))
        {
            if !seen_eids.insert(eid.clone()) {
                return Err(Error::Protocol(format!(
                    "MDF_VW.xml: duplicate EID {eid} ({ctx})"
                )));
            }
        }

        check_unique_ids(
            "PINTYPE",
            &pin_types
                .iter()
                .map(|p| (p.id, p.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "MODULETYPE",
            &modules
                .iter()
                .map(|m| (m.id, m.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "RESOURCE",
            &resources
                .iter()
                .map(|r| (r.id, r.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "PROTOCOL",
            &protocols
                .iter()
                .map(|p| (p.id, p.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "BUSTYPE",
            &bus_types
                .iter()
                .map(|b| (b.id, b.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "IO_CTRL",
            &io_ctrls
                .iter()
                .map(|i| (i.id, i.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "COMPARAM",
            &comparams
                .iter()
                .map(|c| (c.id, c.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;
        check_unique_ids(
            "ERROR_CODE",
            &error_codes
                .iter()
                .map(|e| (e.id, e.short_name.as_str()))
                .collect::<Vec<_>>(),
        )?;

        let pin_type_eids: BTreeSet<&str> = pin_types.iter().map(|p| p.eid.as_str()).collect();
        let resource_eids: BTreeSet<&str> = resources.iter().map(|r| r.eid.as_str()).collect();
        let protocol_eids: BTreeSet<&str> = protocols.iter().map(|p| p.eid.as_str()).collect();
        let bustype_eids: BTreeSet<&str> = bus_types.iter().map(|b| b.eid.as_str()).collect();
        let io_ctrl_eids: BTreeSet<&str> = io_ctrls.iter().map(|i| i.eid.as_str()).collect();
        let comparam_eids: BTreeSet<&str> = comparams.iter().map(|c| c.eid.as_str()).collect();

        for module in &modules {
            for reference in &module.resource_refs {
                if !resource_eids.contains(reference.as_str()) {
                    return Err(Error::Protocol(format!(
                        "MDF_VW.xml: module {} references unknown resource {reference}",
                        module.short_name
                    )));
                }
            }
            for group in &module.conflict_groups {
                for reference in group {
                    if !resource_eids.contains(reference.as_str()) {
                        return Err(Error::Protocol(format!(
                            "MDF_VW.xml: module {} conflict group references unknown resource {reference}",
                            module.short_name
                        )));
                    }
                }
            }
            for reference in &module.io_ctrl_refs {
                if !io_ctrl_eids.contains(reference.as_str()) {
                    return Err(Error::Protocol(format!(
                        "MDF_VW.xml: module {} references unknown IO_CTRL {reference}",
                        module.short_name
                    )));
                }
            }
        }
        for resource in &resources {
            for pin in &resource.pins {
                if !pin_type_eids.contains(pin.pin_type_ref.as_str()) {
                    return Err(Error::Protocol(format!(
                        "MDF_VW.xml: resource {} references unknown PINTYPE {}",
                        resource.short_name, pin.pin_type_ref
                    )));
                }
            }
            if !bustype_eids.contains(resource.bustype_ref.as_str()) {
                return Err(Error::Protocol(format!(
                    "MDF_VW.xml: resource {} references unknown BUSTYPE {}",
                    resource.short_name, resource.bustype_ref
                )));
            }
            if !protocol_eids.contains(resource.protocol_ref.as_str()) {
                return Err(Error::Protocol(format!(
                    "MDF_VW.xml: resource {} references unknown PROTOCOL {}",
                    resource.short_name, resource.protocol_ref
                )));
            }
        }
        for protocol in &protocols {
            for param in &protocol.params {
                if !comparam_eids.contains(param.comparam_ref.as_str()) {
                    return Err(Error::Protocol(format!(
                        "MDF_VW.xml: protocol {} references unknown COMPARAM {}",
                        protocol.short_name, param.comparam_ref
                    )));
                }
            }
        }
        for bus_type in &bus_types {
            for param in &bus_type.params {
                if !comparam_eids.contains(param.comparam_ref.as_str()) {
                    return Err(Error::Protocol(format!(
                        "MDF_VW.xml: bustype {} references unknown COMPARAM {}",
                        bus_type.short_name, param.comparam_ref
                    )));
                }
            }
        }

        Ok(MdfModuleDescription {
            file_version,
            part2_version,
            description,
            supplier_name,
            pin_types,
            modules,
            protocols,
            resources,
            bus_types,
            io_ctrls,
            comparams,
            error_codes,
            provenance,
        })
    }

    /// Load and parse `MDF_VW.xml` starting from any documented source root.
    pub fn load_from_dir(dir: &str) -> Result<Self> {
        let path = resolve_source_file(dir, MDF_FILE_CANDIDATES, "MDF_VW.xml")?;
        let text = read_text_file(&path)?;
        Self::parse(&text)
    }

    pub fn total_definitions(&self) -> usize {
        self.pin_types.len()
            + self.modules.len()
            + self.protocols.len()
            + self.resources.len()
            + self.bus_types.len()
            + self.io_ctrls.len()
            + self.comparams.len()
            + self.error_codes.len()
    }

    /// `MDF_VW.xml` is a PDU API module description and contains no request
    /// templates; this stays 0 unless a future source adds them.
    pub fn request_definition_count(&self) -> usize {
        0
    }

    pub fn module(&self, key: &str) -> Option<&MdfModule> {
        let key = key.trim();
        self.modules.iter().find(|module| {
            module.short_name.eq_ignore_ascii_case(key) || module.id.to_string() == key
        })
    }

    pub fn protocol(&self, key: &str) -> Option<&MdfProtocol> {
        let key = key.trim();
        self.protocols.iter().find(|protocol| {
            protocol.eid.eq_ignore_ascii_case(key)
                || protocol.short_name.eq_ignore_ascii_case(key)
                || protocol.id.to_string() == key
        })
    }

    pub fn resource(&self, key: &str) -> Option<&MdfResource> {
        let key = key.trim();
        self.resources.iter().find(|resource| {
            resource.eid.eq_ignore_ascii_case(key)
                || resource.short_name.eq_ignore_ascii_case(key)
                || resource.id.to_string() == key
        })
    }

    pub fn bus_type(&self, key: &str) -> Option<&MdfBusType> {
        let key = key.trim();
        self.bus_types.iter().find(|bus_type| {
            bus_type.eid.eq_ignore_ascii_case(key)
                || bus_type.short_name.eq_ignore_ascii_case(key)
                || bus_type.id.to_string() == key
        })
    }

    pub fn io_ctrl(&self, key: &str) -> Option<&MdfIoCtrl> {
        let key = key.trim();
        self.io_ctrls.iter().find(|io_ctrl| {
            io_ctrl.eid.eq_ignore_ascii_case(key)
                || io_ctrl.short_name.eq_ignore_ascii_case(key)
                || io_ctrl.id.to_string() == key
        })
    }

    pub fn comparam(&self, key: &str) -> Option<&MdfComparam> {
        let key = key.trim();
        self.comparams.iter().find(|comparam| {
            comparam.eid.eq_ignore_ascii_case(key)
                || comparam.short_name.eq_ignore_ascii_case(key)
                || comparam.id.to_string() == key
        })
    }

    pub fn error_code(&self, key: &str) -> Option<&MdfErrorCode> {
        let key = key.trim();
        self.error_codes.iter().find(|error_code| {
            error_code.short_name.eq_ignore_ascii_case(key)
                || error_code.id.to_string() == key
        })
    }

    pub fn pin_type(&self, key: &str) -> Option<&MdfPinType> {
        let key = key.trim();
        self.pin_types.iter().find(|pin_type| {
            pin_type.eid.eq_ignore_ascii_case(key)
                || pin_type.short_name.eq_ignore_ascii_case(key)
                || pin_type.id.to_string() == key
        })
    }

    /// All definition records in deterministic category/source order.
    pub fn all_records(&self) -> Vec<MdfRecordRef<'_>> {
        let mut out = Vec::with_capacity(self.total_definitions());
        out.extend(self.modules.iter().map(MdfRecordRef::Module));
        out.extend(self.protocols.iter().map(MdfRecordRef::Protocol));
        out.extend(self.resources.iter().map(MdfRecordRef::Resource));
        out.extend(self.bus_types.iter().map(MdfRecordRef::BusType));
        out.extend(self.io_ctrls.iter().map(MdfRecordRef::IoCtrl));
        out.extend(self.comparams.iter().map(MdfRecordRef::Comparam));
        out.extend(self.error_codes.iter().map(MdfRecordRef::ErrorCode));
        out.extend(self.pin_types.iter().map(MdfRecordRef::PinType));
        out
    }

    fn matching_records(&self, query: &str) -> Vec<MdfRecordRef<'_>> {
        let trimmed = query.trim();
        let tokens = query_tokens(trimmed);
        let mut out = Vec::new();
        for record in self.all_records() {
            if tokens.is_empty() || matches_tokens_lower(&record.haystack().to_lowercase(), &tokens)
            {
                out.push(record);
            }
        }
        out
    }

    /// Deterministic filter over definition records. An empty query matches
    /// every record; `limit == 0` returns no rows. Matching is
    /// case-insensitive and all whitespace-separated query tokens must occur
    /// in the record's searchable fields (kind, id/eid, short name,
    /// description and referenced/comparam values where present).
    pub fn filter(&self, query: &str, limit: usize) -> Vec<MdfRecordRef<'_>> {
        if limit == 0 {
            return Vec::new();
        }
        self.matching_records(query)
            .into_iter()
            .take(limit)
            .collect()
    }

    /// Deterministic summary JSON (with mandatory provenance fields).
    pub fn summary_json(&self) -> Json {
        let protocol_param_overrides: usize = self
            .protocols
            .iter()
            .map(|protocol| protocol.params.len())
            .sum();
        let bustype_param_overrides: usize = self
            .bus_types
            .iter()
            .map(|bus_type| bus_type.params.len())
            .sum();
        let resource_pins: usize = self
            .resources
            .iter()
            .map(|resource| resource.pins.len())
            .sum();
        let module_resource_refs: usize = self
            .modules
            .iter()
            .map(|module| module.resource_refs.len())
            .sum();
        let module_conflict_refs: usize = self
            .modules
            .iter()
            .flat_map(|module| module.conflict_groups.iter())
            .map(Vec::len)
            .sum();
        let module_io_ctrl_refs: usize = self
            .modules
            .iter()
            .map(|module| module.io_ctrl_refs.len())
            .sum();
        with_provenance(
            vec![
                kv("file_version", jstr(&self.file_version)),
                kv("part2_version", jstr(&self.part2_version)),
                kv("description", jstr(&self.description)),
                kv("supplier_name", jstr(&self.supplier_name)),
                kv("source_url", jstr(MQB_UPSTREAM)),
                kv("pin_types", jnum(self.pin_types.len())),
                kv("modules", jnum(self.modules.len())),
                kv("protocols", jnum(self.protocols.len())),
                kv("resources", jnum(self.resources.len())),
                kv("bustypes", jnum(self.bus_types.len())),
                kv("io_ctrls", jnum(self.io_ctrls.len())),
                kv("comparams", jnum(self.comparams.len())),
                kv("error_codes", jnum(self.error_codes.len())),
                kv("total_definitions", jnum(self.total_definitions())),
                kv("resource_pin_entries", jnum(resource_pins)),
                kv("protocol_param_overrides", jnum(protocol_param_overrides)),
                kv("bustype_param_overrides", jnum(bustype_param_overrides)),
                kv("module_resource_refs", jnum(module_resource_refs)),
                kv("module_conflict_group_refs", jnum(module_conflict_refs)),
                kv("module_io_ctrl_refs", jnum(module_io_ctrl_refs)),
                kv("request_definitions", jnum(self.request_definition_count())),
            ],
            &self.provenance,
        )
    }

    /// Deterministic JSON for `mdf [filter]`: matched/returned counts, the
    /// summary and the matched records. `filter == None` (or blank) returns
    /// the whole catalog up to `limit`.
    pub fn filter_json(&self, filter: Option<&str>, limit: usize) -> Json {
        let query = filter.map(str::trim).unwrap_or("");
        let matched = self.matching_records(query);
        let matched_count = matched.len();
        let returned: Vec<Json> = matched
            .into_iter()
            .take(limit)
            .map(|record| record.to_json())
            .collect();
        with_provenance(
            vec![
                kv(
                    "filter",
                    if query.is_empty() {
                        Json::Null
                    } else {
                        jstr(query)
                    },
                ),
                kv("matched", jnum(matched_count)),
                kv("returned", jnum(returned.len())),
                kv("summary", self.summary_json()),
                kv("matches", Json::Array(returned)),
            ],
            &self.provenance,
        )
    }

    /// Deterministic search JSON wrapper (`query` + counts + records).
    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        let trimmed = query.trim();
        let matched = self.matching_records(trimmed);
        let matched_count = if trimmed.is_empty() { 0 } else { matched.len() };
        let records: Vec<Json> = if trimmed.is_empty() || limit == 0 {
            Vec::new()
        } else {
            matched.into_iter().take(limit).map(|r| r.to_json()).collect()
        };
        with_provenance(
            vec![
                kv("query", jstr(trimmed)),
                kv("matched", jnum(matched_count)),
                kv("returned", jnum(records.len())),
                kv("matches", Json::Array(records)),
            ],
            &self.provenance,
        )
    }
}

// ---------------------------------------------------------------------------
// dtc_j533.py
// ---------------------------------------------------------------------------

/// One gateway (J533) DTC row from `J533_DTCS`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct J533Dtc {
    pub code: u32,
    pub display_code: String,
    pub description_ru: String,
    pub description_en: String,
    pub provenance: Provenance,
}

impl J533Dtc {
    pub fn code_hex(&self) -> String {
        format!("0x{:06X}", self.code)
    }

    pub fn code_hex_bare(&self) -> String {
        format!("{:06X}", self.code)
    }

    fn haystack_lower(&self) -> String {
        format!(
            "{} {} 0x{:X} {} {} {}",
            self.code_hex(),
            self.code_hex_bare(),
            self.code,
            self.display_code,
            self.description_ru,
            self.description_en
        )
        .to_lowercase()
    }

    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("code", jstr(&self.code_hex())),
                kv("code_hex", jstr(&self.code_hex_bare())),
                kv("display_code", jstr(&self.display_code)),
                kv("description_ru", jstr(&self.description_ru)),
                kv("description_en", jstr(&self.description_en)),
            ],
            &self.provenance,
        )
    }
}

/// Parse a J533 DTC code from `"000101"`, `"0x000101"`, `"101"` etc.
/// Accepts 1..=6 hex digits with an optional `0x`/`0X` prefix.
pub fn parse_j533_code(input: &str) -> Result<u32> {
    let trimmed = input.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty()
        || hex.len() > 6
        || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Error::Protocol(format!(
            "invalid J533 DTC code {input:?}: expected 1-6 hex digits with optional 0x prefix"
        )));
    }
    u32::from_str_radix(hex, 16)
        .map_err(|_| Error::Protocol(format!("invalid J533 DTC code {input:?}")))
}

struct PyDictParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> PyDictParser<'a> {
    fn err(&self, message: impl Into<String>) -> Error {
        Error::Protocol(format!(
            "dtc_j533.py at byte {}: {}",
            self.pos,
            message.into()
        ))
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn starts_with(&self, pattern: &str) -> bool {
        self.src[self.pos..].starts_with(pattern)
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                self.pos += 1;
            }
            if self.peek() == Some(b'#') {
                while let Some(byte) = self.peek() {
                    self.pos += 1;
                    if byte == b'\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn skip_docstring(&mut self) -> Result<()> {
        for delimiter in ["\"\"\"", "'''"] {
            if self.starts_with(delimiter) {
                self.pos += delimiter.len();
                match self.src[self.pos..].find(delimiter) {
                    Some(offset) => {
                        self.pos += offset + delimiter.len();
                        return Ok(());
                    }
                    None => return Err(self.err("unterminated module docstring")),
                }
            }
        }
        Ok(())
    }

    fn expect_byte(&mut self, expected: u8) -> Result<()> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(format!("expected '{}'", expected as char)))
        }
    }

    fn expect_ident(&mut self, ident: &str) -> Result<()> {
        if !self.starts_with(ident) {
            return Err(self.err(format!("expected identifier `{ident}`")));
        }
        let after = self.src.as_bytes().get(self.pos + ident.len()).copied();
        if after.is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
            return Err(self.err(format!("unexpected identifier starting with `{ident}`")));
        }
        self.pos += ident.len();
        Ok(())
    }

    fn parse_hex_key(&mut self) -> Result<u32> {
        if !(self.starts_with("0x") || self.starts_with("0X")) {
            return Err(self.err("expected 0x-prefixed 6-digit hex DTC key"));
        }
        self.pos += 2;
        let start = self.pos;
        while matches!(self.peek(), Some(byte) if byte.is_ascii_hexdigit()) {
            self.pos += 1;
        }
        let digits = &self.src[start..self.pos];
        if digits.len() != 6 {
            return Err(self.err(format!(
                "expected exactly 6 hex digits in DTC key, got {}",
                digits.len()
            )));
        }
        u32::from_str_radix(digits, 16).map_err(|_| self.err("invalid hex DTC key"))
    }

    fn parse_hex_digits(&mut self, count: usize) -> Result<u32> {
        let start = self.pos;
        for _ in 0..count {
            match self.peek() {
                Some(byte) if byte.is_ascii_hexdigit() => self.pos += 1,
                _ => return Err(self.err(format!("expected {count} hex digits in escape"))),
            }
        }
        u32::from_str_radix(&self.src[start..self.pos], 16)
            .map_err(|_| self.err("invalid escape digits"))
    }

    fn parse_string(&mut self) -> Result<String> {
        let quote = match self.peek() {
            Some(byte @ (b'\'' | b'"')) => byte,
            _ => return Err(self.err("expected quoted string literal")),
        };
        self.pos += 1;
        let mut out = String::new();
        loop {
            let byte = match self.peek() {
                Some(byte) => byte,
                None => return Err(self.err("unterminated string literal")),
            };
            if byte == quote {
                self.pos += 1;
                return Ok(out);
            }
            if byte == b'\n' || byte == b'\r' {
                return Err(self.err("newline inside single-line string literal"));
            }
            if byte == b'\\' {
                self.pos += 1;
                let escape = match self.peek() {
                    Some(value) => value,
                    None => return Err(self.err("truncated escape sequence")),
                };
                self.pos += 1;
                match escape {
                    b'\\' => out.push('\\'),
                    b'\'' => out.push('\''),
                    b'"' => out.push('"'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'x' => {
                        let value = self.parse_hex_digits(2)?;
                        out.push(
                            char::from_u32(value)
                                .ok_or_else(|| self.err("invalid \\x escape"))?,
                        );
                    }
                    b'u' => {
                        let value = self.parse_hex_digits(4)?;
                        out.push(
                            char::from_u32(value)
                                .ok_or_else(|| self.err("invalid \\u escape"))?,
                        );
                    }
                    b'U' => {
                        let value = self.parse_hex_digits(8)?;
                        out.push(
                            char::from_u32(value)
                                .ok_or_else(|| self.err("invalid \\U escape"))?,
                        );
                    }
                    other => {
                        return Err(self.err(format!(
                            "unsupported escape sequence \\{}",
                            other as char
                        )))
                    }
                }
            } else {
                let ch = self.src[self.pos..]
                    .chars()
                    .next()
                    .ok_or_else(|| self.err("invalid UTF-8"))?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
    }

    fn parse_tuple(&mut self) -> Result<(String, String, String)> {
        self.expect_byte(b'(')?;
        self.skip_ws_and_comments();
        let display = self.parse_string()?;
        self.skip_ws_and_comments();
        self.expect_byte(b',')?;
        self.skip_ws_and_comments();
        let ru = self.parse_string()?;
        self.skip_ws_and_comments();
        self.expect_byte(b',')?;
        self.skip_ws_and_comments();
        let en = self.parse_string()?;
        self.skip_ws_and_comments();
        if self.peek() == Some(b',') {
            self.pos += 1;
            self.skip_ws_and_comments();
        }
        self.expect_byte(b')')?;
        Ok((display, ru, en))
    }
}

/// Parsed `J533_DTCS` table, sorted by numeric 3-byte DTC code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct J533DtcCatalog {
    pub entries: Vec<J533Dtc>,
    pub provenance: Provenance,
}

/// Grounded parser for the generated `dtc_j533.py` literal table. Rejects
/// malformed input instead of guessing: wrong assignment name, non-6-digit
/// hex keys, duplicate keys, non-3-tuples, bad escapes, unterminated strings/
/// dicts and trailing junk all return `Error::Protocol`.
pub fn parse_dtc_j533_py(input: &str) -> Result<J533DtcCatalog> {
    let src = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut parser = PyDictParser { src, pos: 0 };
    parser.skip_ws_and_comments();
    parser.skip_docstring()?;
    parser.skip_ws_and_comments();
    parser.expect_ident("J533_DTCS")?;
    parser.skip_ws_and_comments();
    if parser.peek() == Some(b':') {
        parser.pos += 1;
        let mut found_equals = false;
        while let Some(byte) = parser.peek() {
            if byte == b'=' {
                found_equals = true;
                break;
            }
            if byte == b'\n' || byte == b'\r' {
                break;
            }
            parser.pos += 1;
        }
        if !found_equals {
            return Err(parser.err("expected '=' after J533_DTCS annotation"));
        }
    }
    parser.skip_ws_and_comments();
    parser.expect_byte(b'=')?;
    parser.skip_ws_and_comments();
    parser.expect_byte(b'{')?;

    let provenance = j533_provenance();
    let mut entries = Vec::new();
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    loop {
        parser.skip_ws_and_comments();
        match parser.peek() {
            Some(b'}') => {
                parser.pos += 1;
                break;
            }
            None => return Err(parser.err("unterminated J533_DTCS dictionary")),
            _ => {}
        }
        let code = parser.parse_hex_key()?;
        if !seen.insert(code) {
            return Err(parser.err(format!("duplicate J533 DTC key 0x{code:06X}")));
        }
        parser.skip_ws_and_comments();
        parser.expect_byte(b':')?;
        parser.skip_ws_and_comments();
        let (display_code, description_ru, description_en) = parser.parse_tuple()?;
        entries.push(J533Dtc {
            code,
            display_code,
            description_ru,
            description_en,
            provenance: provenance.clone(),
        });
        parser.skip_ws_and_comments();
        match parser.peek() {
            Some(b',') => parser.pos += 1,
            Some(b'}') => {
                parser.pos += 1;
                break;
            }
            Some(_) => return Err(parser.err("expected ',' or '}' after J533_DTCS entry")),
            None => return Err(parser.err("unterminated J533_DTCS dictionary")),
        }
    }
    parser.skip_ws_and_comments();
    if parser.peek().is_some() {
        return Err(parser.err("trailing content after J533_DTCS dictionary"));
    }
    entries.sort_by_key(|entry| entry.code);
    Ok(J533DtcCatalog {
        entries,
        provenance,
    })
}

impl J533DtcCatalog {
    pub fn parse(input: &str) -> Result<Self> {
        parse_dtc_j533_py(input)
    }

    pub fn load_from_dir(dir: &str) -> Result<Self> {
        let path = resolve_source_file(dir, J533_FILE_CANDIDATES, "dtc_j533.py")?;
        let text = read_text_file(&path)?;
        Self::parse(&text)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn lookup_by_value(&self, code: u32) -> Option<&J533Dtc> {
        self.entries
            .binary_search_by_key(&code, |entry| entry.code)
            .ok()
            .map(|index| &self.entries[index])
    }

    /// Lookup by `"0x000101"`, `"000101"` or `"101"`; returns `None` for
    /// invalid or unknown codes.
    pub fn lookup(&self, code: &str) -> Option<&J533Dtc> {
        parse_j533_code(code).ok().and_then(|value| self.lookup_by_value(value))
    }

    /// Deterministic case-insensitive token search over code, display code and
    /// both descriptions. Empty query or `limit == 0` yields no rows.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&J533Dtc> {
        let trimmed = query.trim();
        let tokens = query_tokens(trimmed);
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for entry in &self.entries {
            if matches_tokens_lower(&entry.haystack_lower(), &tokens) {
                out.push(entry);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn summary_json(&self) -> Json {
        let empty_display = self
            .entries
            .iter()
            .filter(|entry| entry.display_code.is_empty())
            .count();
        let slash_display = self
            .entries
            .iter()
            .filter(|entry| entry.display_code.contains(" / "))
            .count();
        let single_display = self.len().saturating_sub(empty_display + slash_display);
        let mut display_formats: BTreeMap<String, usize> = BTreeMap::new();
        display_formats.insert("empty".to_string(), empty_display);
        display_formats.insert("single".to_string(), single_display);
        display_formats.insert("slash".to_string(), slash_display);
        let min_code = self
            .entries
            .first()
            .map(J533Dtc::code_hex)
            .unwrap_or_default();
        let max_code = self
            .entries
            .last()
            .map(J533Dtc::code_hex)
            .unwrap_or_default();
        with_provenance(
            vec![
                kv("source_url", jstr(MQB_UPSTREAM)),
                kv("total", jnum(self.len())),
                kv("unique_codes", jnum(self.len())),
                kv("empty_display_codes", jnum(empty_display)),
                kv("slash_display_codes", jnum(slash_display)),
                kv("display_formats", count_map_json(&display_formats)),
                kv("min_code", jstr(&min_code)),
                kv("max_code", jstr(&max_code)),
            ],
            &self.provenance,
        )
    }

    pub fn lookup_json(&self, code: &str) -> Json {
        let trimmed = code.trim();
        match parse_j533_code(trimmed) {
            Ok(value) => match self.lookup_by_value(value) {
                Some(entry) => with_provenance(
                    vec![
                        kv("query", jstr(trimmed)),
                        kv("found", Json::Bool(true)),
                        kv("code", jstr(&entry.code_hex())),
                        kv("entry", entry.to_json()),
                    ],
                    &self.provenance,
                ),
                None => with_provenance(
                    vec![
                        kv("query", jstr(trimmed)),
                        kv("found", Json::Bool(false)),
                        kv("code", jstr(&format!("0x{value:06X}"))),
                        kv("entry", Json::Null),
                    ],
                    &self.provenance,
                ),
            },
            Err(_) => with_provenance(
                vec![
                    kv("query", jstr(trimmed)),
                    kv("found", Json::Bool(false)),
                    kv("code", Json::Null),
                    kv("entry", Json::Null),
                    kv(
                        "error",
                        jstr("invalid J533 DTC code: expected 1-6 hex digits with optional 0x prefix"),
                    ),
                ],
                &self.provenance,
            ),
        }
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        let trimmed = query.trim();
        let tokens = query_tokens(trimmed);
        let matched: Vec<&J533Dtc> = if tokens.is_empty() {
            Vec::new()
        } else {
            self.entries
                .iter()
                .filter(|entry| matches_tokens_lower(&entry.haystack_lower(), &tokens))
                .collect()
        };
        let records: Vec<Json> = matched
            .iter()
            .take(limit)
            .map(|entry| entry.to_json())
            .collect();
        with_provenance(
            vec![
                kv("query", jstr(trimmed)),
                kv("matched", jnum(matched.len())),
                kv("returned", jnum(records.len())),
                kv("matches", Json::Array(records)),
            ],
            &self.provenance,
        )
    }

    /// All rows for a code or full summary when `code` is `None` (future CLI
    /// `mqb-extra <dir> j533 [code]`).
    pub fn j533_json(&self, code: Option<&str>) -> Json {
        match code {
            Some(value) => self.lookup_json(value),
            None => self.summary_json(),
        }
    }
}

// ---------------------------------------------------------------------------
// kw1281test reference inventory
// ---------------------------------------------------------------------------

/// One regular file from the `kw1281test` checkout (`.git` excluded).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kw1281FileRef {
    pub path: String,
    pub kind: &'static str,
    pub bytes: u64,
    pub lines: Option<usize>,
    pub provenance: Provenance,
}

impl Kw1281FileRef {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("record_type", jstr("file")),
                kv("path", jstr(&self.path)),
                kv("kind", jstr(self.kind)),
                kv("bytes", jnum(self.bytes as usize)),
                kv(
                    "lines",
                    self.lines.map(jnum).unwrap_or(Json::Null),
                ),
            ],
            &self.provenance,
        )
    }
}

/// One C# type declaration found in `Cluster/*.cs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kw1281ClusterRef {
    pub name: String,
    pub declaration_kind: &'static str,
    pub file: String,
    pub line: usize,
    pub implements: Vec<String>,
    pub instantiation_refs: usize,
    pub provenance: Provenance,
}

impl Kw1281ClusterRef {
    pub fn implements_icluster(&self) -> bool {
        self.implements.iter().any(|item| item == "ICluster")
    }

    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("record_type", jstr("cluster")),
                kv("name", jstr(&self.name)),
                kv("declaration_kind", jstr(self.declaration_kind)),
                kv("file", jstr(&self.file)),
                kv("line", jnum(self.line)),
                kv("implements", jstr_array(&self.implements)),
                kv("instantiation_refs", jnum(self.instantiation_refs)),
            ],
            &self.provenance,
        )
    }
}

/// Deterministic protocol token mention across UTF-8 text files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kw1281ProtocolMention {
    pub token: String,
    pub occurrences: usize,
    pub lines: usize,
    pub files: Vec<String>,
    pub provenance: Provenance,
}

impl Kw1281ProtocolMention {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("record_type", jstr("protocol_mention")),
                kv("token", jstr(&self.token)),
                kv("occurrences", jnum(self.occurrences)),
                kv("lines", jnum(self.lines)),
                kv("file_count", jnum(self.files.len())),
                kv("files", jstr_array(&self.files)),
            ],
            &self.provenance,
        )
    }
}

/// One member of a grounded C# enum table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kw1281EnumValue {
    pub enum_name: &'static str,
    pub name: String,
    pub value: u32,
    pub provenance: Provenance,
}

impl Kw1281EnumValue {
    pub fn to_json(&self) -> Json {
        with_provenance(
            vec![
                kv("record_type", jstr("enum_value")),
                kv("enum", jstr(self.enum_name)),
                kv("name", jstr(&self.name)),
                kv("value", jnum(self.value as usize)),
                kv("value_hex", jstr(&format!("0x{:02X}", self.value))),
            ],
            &self.provenance,
        )
    }
}

const KW1281_PROTOCOL_TOKENS: &[&str] = &[
    "KW1281", "KWP2000", "KW2000", "TP20", "TP2.0", "ISO 14230", "ISO14230", "K-Line", "CAN",
    "EDC15", "EDC16", "VW2000", "TP16",
];

/// Parsed reference inventory of `vag-kw1281test`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kw1281TestInventory {
    pub files: Vec<Kw1281FileRef>,
    pub clusters: Vec<Kw1281ClusterRef>,
    pub protocol_mentions: Vec<Kw1281ProtocolMention>,
    pub block_titles: Vec<Kw1281EnumValue>,
    pub controller_addresses: Vec<Kw1281EnumValue>,
    pub kwp2000_services: Vec<Kw1281EnumValue>,
    pub kwp2000_response_codes: Vec<Kw1281EnumValue>,
    pub ecu_protocols: Vec<Kw1281EnumValue>,
    pub provenance: Provenance,
}

fn classify_kw1281_file(rel_path: &str) -> &'static str {
    let extension = Path::new(rel_path)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    match extension.as_deref() {
        Some("cs") => {
            if rel_path.starts_with("Tests/") {
                "test_source"
            } else {
                "source"
            }
        }
        Some("py") => "python",
        Some("ps1") => "script",
        Some("csproj" | "slnx") => "project",
        Some("md") => "doc",
        Some("txt") => "text",
        Some("bin") => "binary",
        Some("a66") => "assembly",
        Some("json" | "yml") => "config",
        _ => "other",
    }
}

fn walk_relative_files(root: &Path) -> Result<Vec<String>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
        let read_dir = fs::read_dir(dir)
            .map_err(|e| Error::Io(format!("read dir {}: {e}", dir.display())))?;
        let mut entries = Vec::new();
        for entry in read_dir {
            entries.push(entry.map_err(|e| Error::Io(format!("read dir {}: {e}", dir.display())))?);
        }
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if entry.file_name() == ".git" {
                continue;
            }
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|e| Error::Io(format!("stat {}: {e}", path.display())))?;
            if file_type.is_dir() {
                walk(base, &path, out)?;
            } else if file_type.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .map_err(|e| Error::Io(format!("relative path {}: {e}", path.display())))?;
                let rel_string = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(rel_string);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

fn is_csharp_ident(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn parse_csharp_integer(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        return u32::from_str_radix(hex, 16).ok();
    }
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u32>().ok()
}

fn parse_csharp_enum(
    text: &str,
    enum_name: &'static str,
    source: &str,
) -> Result<Vec<Kw1281EnumValue>> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let needle = format!("enum {enum_name}");
    let mut offset = 0usize;
    let mut body_offset = None;
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("//") {
            if let Some(position) = trimmed.find(&needle) {
                let after_name = &trimmed[position + needle.len()..];
                let boundary_ok = after_name
                    .chars()
                    .next()
                    .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || ch == '_'));
                if boundary_ok {
                    let line_start = offset + (line.len() - trimmed.len());
                    body_offset = Some(line_start + position + needle.len());
                    break;
                }
            }
        }
        offset += line.len();
    }
    let anchor = body_offset.ok_or_else(|| {
        Error::Protocol(format!("{source}: enum {enum_name} not found"))
    })?;
    let brace_rel = src[anchor..].find('{').ok_or_else(|| {
        Error::Protocol(format!("{source}: enum {enum_name} has no opening brace"))
    })?;
    let after_open = &src[anchor + brace_rel + 1..];
    let provenance = Provenance::new(source, KW1281TEST_LICENSE, Confidence::ImportedUnverified);
    let mut out: Vec<Kw1281EnumValue> = Vec::new();
    let mut next_implicit: u32 = 0;
    for raw_line in after_open.lines() {
        let without_comment = raw_line.split("//").next().unwrap_or("");
        let trimmed = without_comment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('}') {
            let tail = rest.trim();
            if !tail.is_empty() && tail != ";" {
                return Err(Error::Protocol(format!(
                    "{source}: trailing text after enum {enum_name} closing brace"
                )));
            }
            return Ok(out);
        }
        let item = trimmed.strip_suffix(',').map(str::trim).unwrap_or(trimmed);
        if item.contains('{') || item.contains('}') {
            return Err(Error::Protocol(format!(
                "{source}: malformed enum {enum_name} member {item:?}"
            )));
        }
        let (name_part, value_part) = match item.split_once('=') {
            Some((name, value)) => (name.trim(), Some(value.trim())),
            None => (item, None),
        };
        if !is_csharp_ident(name_part) {
            return Err(Error::Protocol(format!(
                "{source}: invalid enum {enum_name} member name {name_part:?}"
            )));
        }
        if out.iter().any(|value| value.name == name_part) {
            return Err(Error::Protocol(format!(
                "{source}: duplicate enum {enum_name} member {name_part}"
            )));
        }
        let value = match value_part {
            Some(raw) => parse_csharp_integer(raw).ok_or_else(|| {
                Error::Protocol(format!(
                    "{source}: invalid enum {enum_name} value for {name_part}: {raw:?}"
                ))
            })?,
            None => next_implicit,
        };
        out.push(Kw1281EnumValue {
            enum_name,
            name: name_part.to_string(),
            value,
            provenance: provenance.clone(),
        });
        next_implicit = value.checked_add(1).ok_or_else(|| {
            Error::Protocol(format!("{source}: enum {enum_name} value overflow"))
        })?;
    }
    Err(Error::Protocol(format!(
        "{source}: unterminated enum {enum_name}"
    )))
}

fn parse_csharp_type_declaration(line: &str) -> Option<(String, &'static str, Vec<String>)> {
    let without_comment = line.split("//").next().unwrap_or("");
    let trimmed = without_comment.trim();
    if trimmed.is_empty() || trimmed.starts_with('*') || trimmed.starts_with("/*") {
        return None;
    }
    const MODIFIERS: &[&str] = &[
        "public",
        "internal",
        "private",
        "protected",
        "sealed",
        "static",
        "abstract",
        "partial",
        "readonly",
        "unsafe",
        "new",
        "file",
        "ref",
    ];
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut index = 0usize;
    while index < tokens.len() && MODIFIERS.contains(&tokens[index]) {
        index += 1;
    }
    if index >= tokens.len() {
        return None;
    }
    let declaration_kind = match tokens[index] {
        "class" => "class",
        "interface" => "interface",
        "struct" => "struct",
        "enum" => "enum",
        "record" => "record",
        _ => return None,
    };
    index += 1;
    if index >= tokens.len() {
        return None;
    }
    let name_token = tokens[index];
    let name = name_token
        .split([':', '{', '<'])
        .next()
        .unwrap_or("")
        .trim();
    if name.is_empty() || !is_csharp_ident(name) {
        return None;
    }
    let name_position = trimmed.find(name_token)?;
    let after_name = &trimmed[name_position + name_token.len()..];
    let mut implements = Vec::new();
    if let Some(colon) = after_name.find(':') {
        let after_colon = &after_name[colon + 1..];
        let before_brace = after_colon.split('{').next().unwrap_or("");
        for item in before_brace.split(',') {
            let interface = item.trim();
            if !interface.is_empty() {
                implements.push(interface.to_string());
            }
        }
    }
    Some((name.to_string(), declaration_kind, implements))
}

fn required_kw1281_text<'a>(
    texts: &'a BTreeMap<String, String>,
    relative_path: &str,
) -> Result<&'a str> {
    texts
        .get(relative_path)
        .map(String::as_str)
        .ok_or_else(|| Error::Io(format!("kw1281test: missing required file {relative_path}")))
}

impl Kw1281TestInventory {
    pub fn load_from_dir(dir: &str) -> Result<Self> {
        let root = resolve_source_dir(
            dir,
            KW1281TEST_DIR_CANDIDATES,
            "kw1281test.csproj",
            "kw1281test source tree",
        )?;
        let paths = walk_relative_files(&root)?;
        let root_provenance = kw1281test_root_provenance();
        let mut files = Vec::with_capacity(paths.len());
        let mut texts: BTreeMap<String, String> = BTreeMap::new();
        for relative in paths {
            let full_path = root.join(&relative);
            let metadata = fs::metadata(&full_path)
                .map_err(|e| Error::Io(format!("stat {}: {e}", full_path.display())))?;
            let kind = classify_kw1281_file(&relative);
            let text = if kind == "binary" {
                None
            } else {
                let bytes = fs::read(&full_path)
                    .map_err(|e| Error::Io(format!("read {}: {e}", full_path.display())))?;
                String::from_utf8(bytes).ok().map(|decoded| {
                    decoded
                        .strip_prefix('\u{feff}')
                        .map(str::to_string)
                        .unwrap_or(decoded)
                })
            };
            let lines = text.as_ref().map(|body| body.lines().count());
            if let Some(body) = &text {
                texts.insert(relative.clone(), body.clone());
            }
            files.push(Kw1281FileRef {
                path: relative.clone(),
                kind,
                bytes: metadata.len(),
                lines,
                provenance: Provenance::new(
                    format!("{KW1281TEST_SOURCE_ROOT}/{relative}"),
                    KW1281TEST_LICENSE,
                    Confidence::ImportedUnverified,
                ),
            });
        }

        let enum_sources = [
            ("BlockTitle.cs", "BlockTitle"),
            ("ControllerAddress.cs", "ControllerAddress"),
            ("Kwp2000/DiagnosticService.cs", "DiagnosticService"),
            ("Kwp2000/ResponseCode.cs", "ResponseCode"),
            ("Tester.Kwp2000Diag.cs", "EcuProtocol"),
        ];
        let mut parsed_enums: BTreeMap<&'static str, Vec<Kw1281EnumValue>> = BTreeMap::new();
        for (relative, enum_name) in enum_sources {
            let text = required_kw1281_text(&texts, relative)?;
            let source = format!("{KW1281TEST_SOURCE_ROOT}/{relative}");
            let values = parse_csharp_enum(text, enum_name, &source)?;
            parsed_enums.insert(enum_name, values);
        }

        // Protocol tokens over every decoded text file (binary .bin excluded
        // because they are not UTF-8 text; invalid UTF-8 files are skipped
        // naturally by decode_utf8_without_bom -> None).
        let mut protocol_mentions = Vec::new();
        let token_lowers: Vec<(String, String)> = KW1281_PROTOCOL_TOKENS
            .iter()
            .map(|token| ((*token).to_string(), token.to_lowercase()))
            .collect();
        let mut token_stats: BTreeMap<String, (usize, usize, Vec<String>)> = token_lowers
            .iter()
            .map(|(token, _)| (token.clone(), (0usize, 0usize, Vec::new())))
            .collect();
        for (relative, body) in &texts {
            let lower = body.to_lowercase();
            let lines: Vec<&str> = lower.lines().collect();
            for (token, token_lower) in &token_lowers {
                let occurrences = lower.matches(token_lower.as_str()).count();
                if occurrences > 0 {
                    let line_hits = lines
                        .iter()
                        .filter(|line| line.contains(token_lower.as_str()))
                        .count();
                    let entry = token_stats.get_mut(token).expect("token stats initialized");
                    entry.0 += occurrences;
                    entry.1 += line_hits;
                    entry.2.push(relative.clone());
                }
            }
        }
        for (token, _) in &token_lowers {
            let (occurrences, lines, mut token_files) =
                token_stats.remove(token).expect("token stats initialized");
            token_files.sort();
            protocol_mentions.push(Kw1281ProtocolMention {
                token: token.clone(),
                occurrences,
                lines,
                files: token_files,
                provenance: root_provenance.clone(),
            });
        }

        // Cluster declarations from `Cluster/*.cs`, in sorted path/line order.
        let csharp_texts: Vec<&String> = files
            .iter()
            .filter(|file| file.path.ends_with(".cs"))
            .filter_map(|file| texts.get(&file.path))
            .collect();
        let mut clusters = Vec::new();
        for file in &files {
            if !file.path.starts_with("Cluster/") || !file.path.ends_with(".cs") {
                continue;
            }
            let Some(body) = texts.get(&file.path) else {
                continue;
            };
            for (line_index, line) in body.lines().enumerate() {
                let Some((name, kind, implements)) = parse_csharp_type_declaration(line) else {
                    continue;
                };
                let pattern = format!("new {name}(");
                let instantiation_refs = csharp_texts
                    .iter()
                    .map(|text| text.matches(&pattern).count())
                    .sum();
                clusters.push(Kw1281ClusterRef {
                    name,
                    declaration_kind: kind,
                    file: file.path.clone(),
                    line: line_index + 1,
                    implements,
                    instantiation_refs,
                    provenance: file.provenance.clone(),
                });
            }
        }

        Ok(Kw1281TestInventory {
            files,
            clusters,
            protocol_mentions,
            block_titles: parsed_enums
                .remove("BlockTitle")
                .expect("BlockTitle enum parsed"),
            controller_addresses: parsed_enums
                .remove("ControllerAddress")
                .expect("ControllerAddress enum parsed"),
            kwp2000_services: parsed_enums
                .remove("DiagnosticService")
                .expect("DiagnosticService enum parsed"),
            kwp2000_response_codes: parsed_enums
                .remove("ResponseCode")
                .expect("ResponseCode enum parsed"),
            ecu_protocols: parsed_enums
                .remove("EcuProtocol")
                .expect("EcuProtocol enum parsed"),
            provenance: root_provenance,
        })
    }

    pub fn file(&self, relative_path: &str) -> Option<&Kw1281FileRef> {
        self.files
            .iter()
            .find(|file| file.path == relative_path)
    }

    pub fn cluster(&self, name: &str) -> Option<&Kw1281ClusterRef> {
        self.clusters
            .iter()
            .find(|cluster| cluster.name.eq_ignore_ascii_case(name))
    }

    pub fn protocol_mention(&self, token: &str) -> Option<&Kw1281ProtocolMention> {
        self.protocol_mentions
            .iter()
            .find(|mention| mention.token.eq_ignore_ascii_case(token))
    }

    fn enum_lookup<'a>(
        values: &'a [Kw1281EnumValue],
        name: &str,
    ) -> Option<&'a Kw1281EnumValue> {
        values
            .iter()
            .find(|value| value.name.eq_ignore_ascii_case(name))
    }

    pub fn block_title(&self, name: &str) -> Option<&Kw1281EnumValue> {
        Self::enum_lookup(&self.block_titles, name)
    }

    pub fn controller_address(&self, name: &str) -> Option<&Kw1281EnumValue> {
        Self::enum_lookup(&self.controller_addresses, name)
    }

    pub fn kwp2000_service(&self, name: &str) -> Option<&Kw1281EnumValue> {
        Self::enum_lookup(&self.kwp2000_services, name)
    }

    pub fn kwp2000_response_code(&self, name: &str) -> Option<&Kw1281EnumValue> {
        Self::enum_lookup(&self.kwp2000_response_codes, name)
    }

    pub fn ecu_protocol(&self, name: &str) -> Option<&Kw1281EnumValue> {
        Self::enum_lookup(&self.ecu_protocols, name)
    }

    pub fn cluster_implementation_count(&self) -> usize {
        self.clusters
            .iter()
            .filter(|cluster| cluster.implements_icluster())
            .count()
    }

    pub fn cluster_instantiation_refs(&self) -> usize {
        self.clusters
            .iter()
            .map(|cluster| cluster.instantiation_refs)
            .sum()
    }

    pub fn summary_json(&self) -> Json {
        let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
        let mut csharp_files = 0usize;
        let mut source_files = 0usize;
        let mut test_csharp_files = 0usize;
        let mut csharp_lines = 0usize;
        let mut total_bytes = 0u64;
        for file in &self.files {
            *by_kind.entry(file.kind.to_string()).or_insert(0) += 1;
            total_bytes += file.bytes;
            match file.kind {
                "source" => {
                    source_files += 1;
                    csharp_files += 1;
                    csharp_lines += file.lines.unwrap_or(0);
                }
                "test_source" => {
                    test_csharp_files += 1;
                    csharp_files += 1;
                    csharp_lines += file.lines.unwrap_or(0);
                }
                _ => {}
            }
        }
        let mut protocol_tokens: BTreeMap<String, Json> = BTreeMap::new();
        for mention in &self.protocol_mentions {
            protocol_tokens.insert(
                mention.token.clone(),
                Json::Object(vec![
                    kv("occurrences", jnum(mention.occurrences)),
                    kv("lines", jnum(mention.lines)),
                    kv("files", jnum(mention.files.len())),
                ]),
            );
        }
        let cluster_implementations = self.cluster_implementation_count();
        let cluster_files = self
            .clusters
            .iter()
            .map(|cluster| cluster.file.as_str())
            .collect::<BTreeSet<_>>()
            .len();
        let protocol_tokens_json =
            Json::Object(protocol_tokens.into_iter().collect::<Vec<(String, Json)>>());
        with_provenance(
            vec![
                kv("source_url", jstr(KW1281TEST_UPSTREAM)),
                kv("files", jnum(self.files.len())),
                kv("csharp_files", jnum(csharp_files)),
                kv("source_files", jnum(source_files)),
                kv("test_csharp_files", jnum(test_csharp_files)),
                kv("total_bytes", jnum(total_bytes as usize)),
                kv("csharp_lines", jnum(csharp_lines)),
                kv("files_by_kind", count_map_json(&by_kind)),
                kv("protocol_mentions", protocol_tokens_json),
                kv("cluster_files", jnum(cluster_files)),
                kv("clusters", jnum(self.clusters.len())),
                kv(
                    "cluster_icluster_implementations",
                    jnum(cluster_implementations),
                ),
                kv(
                    "cluster_instantiation_refs",
                    jnum(self.cluster_instantiation_refs()),
                ),
                kv("block_titles", jnum(self.block_titles.len())),
                kv("controller_addresses", jnum(self.controller_addresses.len())),
                kv("kwp2000_services", jnum(self.kwp2000_services.len())),
                kv(
                    "kwp2000_response_codes",
                    jnum(self.kwp2000_response_codes.len()),
                ),
                kv(
                    "ecu_protocols",
                    Json::Array(
                        self.ecu_protocols
                            .iter()
                            .map(|value| jstr(&value.name))
                            .collect(),
                    ),
                ),
            ],
            &self.provenance,
        )
    }

    fn search_candidates(&self) -> Vec<(String, Json)> {
        let mut candidates = Vec::new();
        for file in &self.files {
            let haystack = format!("file {} {}", file.path, file.kind).to_lowercase();
            candidates.push((haystack, file.to_json()));
        }
        for cluster in &self.clusters {
            let haystack = format!(
                "cluster {} {} {} {}",
                cluster.name,
                cluster.declaration_kind,
                cluster.file,
                cluster.implements.join(" ")
            )
            .to_lowercase();
            candidates.push((haystack, cluster.to_json()));
        }
        for mention in &self.protocol_mentions {
            let haystack = format!(
                "protocol_mention {} {} {}",
                mention.token,
                mention.occurrences,
                mention.files.join(" ")
            )
            .to_lowercase();
            candidates.push((haystack, mention.to_json()));
        }
        let enum_groups: [&[Kw1281EnumValue]; 5] = [
            &self.block_titles,
            &self.controller_addresses,
            &self.kwp2000_services,
            &self.kwp2000_response_codes,
            &self.ecu_protocols,
        ];
        for group in enum_groups {
            for value in group {
                let haystack = format!(
                    "enum_value {} {} {} 0x{:02X}",
                    value.enum_name, value.name, value.value, value.value
                )
                .to_lowercase();
                candidates.push((haystack, value.to_json()));
            }
        }
        candidates
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        let trimmed = query.trim();
        let tokens = query_tokens(trimmed);
        let mut matched = 0usize;
        let mut records = Vec::new();
        if !tokens.is_empty() && limit > 0 {
            for (haystack, json) in self.search_candidates() {
                if matches_tokens_lower(&haystack, &tokens) {
                    matched += 1;
                    if records.len() < limit {
                        records.push(json);
                    }
                }
            }
        }
        with_provenance(
            vec![
                kv("query", jstr(trimmed)),
                kv("matched", jnum(matched)),
                kv("returned", jnum(records.len())),
                kv("matches", Json::Array(records)),
            ],
            &self.provenance,
        )
    }
}

// ---------------------------------------------------------------------------
// Combined bundle
// ---------------------------------------------------------------------------

/// All three parsed sources for `mqb-extra <dir> summary|mdf [filter]|j533 [code]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MqbExtraDataset {
    pub mdf: MdfModuleDescription,
    pub j533: J533DtcCatalog,
    pub kw1281test: Kw1281TestInventory,
}

impl MqbExtraDataset {
    /// Load all three sources from `dir` (see module docs for accepted roots).
    pub fn load(dir: &str) -> Result<Self> {
        Ok(MqbExtraDataset {
            mdf: MdfModuleDescription::load_from_dir(dir)?,
            j533: J533DtcCatalog::load_from_dir(dir)?,
            kw1281test: Kw1281TestInventory::load_from_dir(dir)?,
        })
    }

    /// Deterministic aggregate summary. Top-level provenance is conservative
    /// (aggregate bundle license `"unspecified"`, confidence
    /// `imported_unverified`); each component summary and `sources` entry
    /// carries its exact source/license/confidence.
    pub fn summary_json(&self) -> Json {
        let sources = Json::Array(vec![
            Json::Object(vec![
                kv("component", jstr("mdf_vw_xml")),
                kv("source", jstr(&self.mdf.provenance.source)),
                kv("license", jstr(&self.mdf.provenance.license)),
                kv(
                    "confidence",
                    jstr(self.mdf.provenance.confidence.as_str()),
                ),
                kv(
                    "vehicle_verified",
                    Json::Bool(self.mdf.provenance.vehicle_verified()),
                ),
            ]),
            Json::Object(vec![
                kv("component", jstr("j533_dtc_py")),
                kv("source", jstr(&self.j533.provenance.source)),
                kv("license", jstr(&self.j533.provenance.license)),
                kv(
                    "confidence",
                    jstr(self.j533.provenance.confidence.as_str()),
                ),
                kv(
                    "vehicle_verified",
                    Json::Bool(self.j533.provenance.vehicle_verified()),
                ),
            ]),
            Json::Object(vec![
                kv("component", jstr("kw1281test")),
                kv("source", jstr(&self.kw1281test.provenance.source)),
                kv("license", jstr(&self.kw1281test.provenance.license)),
                kv(
                    "confidence",
                    jstr(self.kw1281test.provenance.confidence.as_str()),
                ),
                kv(
                    "vehicle_verified",
                    Json::Bool(self.kw1281test.provenance.vehicle_verified()),
                ),
            ]),
        ]);
        let aggregate = Provenance::new(
            SEEDKEY_ROOT,
            "unspecified",
            Confidence::ImportedUnverified,
        );
        with_provenance(
            vec![
                kv("sources", sources),
                kv("mdf_vw_xml", self.mdf.summary_json()),
                kv("j533_dtc_py", self.j533.summary_json()),
                kv("kw1281test", self.kw1281test.summary_json()),
            ],
            &aggregate,
        )
    }

    /// `mdf [filter]` helper.
    pub fn mdf_json(&self, filter: Option<&str>, limit: usize) -> Json {
        self.mdf.filter_json(filter, limit)
    }

    /// `j533 [code]` helper: lookup when a code is supplied, summary otherwise.
    pub fn j533_json(&self, code: Option<&str>) -> Json {
        self.j533.j533_json(code)
    }

    pub fn j533_search_json(&self, query: &str, limit: usize) -> Json {
        self.j533.search_json(query, limit)
    }

    pub fn kw1281test_json(&self) -> Json {
        self.kw1281test.summary_json()
    }

    pub fn kw1281test_search_json(&self, query: &str, limit: usize) -> Json {
        self.kw1281test.search_json(query, limit)
    }
}

/// Convenience free-function alias for [`MqbExtraDataset::load`].
pub fn load_mqb_extra_dir(dir: &str) -> Result<MqbExtraDataset> {
    MqbExtraDataset::load(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn seedkey_root() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [
            manifest.join("../../data/staged/seedkey_and_routines"),
            PathBuf::from("data/staged/seedkey_and_routines"),
            PathBuf::from("../../data/staged/seedkey_and_routines"),
        ]
        .into_iter()
        .find(|path| path.is_dir())
    }

    fn real_dataset() -> Option<&'static MqbExtraDataset> {
        static CACHE: OnceLock<Option<MqbExtraDataset>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = seedkey_root()?;
                Some(
                    MqbExtraDataset::load(&root.to_string_lossy())
                        .expect("real MQB/KW1281 dataset should parse"),
                )
            })
            .as_ref()
    }

    fn assert_provenance(json: &Json, source: &str, license: &str, confidence: &str) {
        assert_eq!(json.get("source").and_then(Json::as_str), Some(source));
        assert_eq!(json.get("license").and_then(Json::as_str), Some(license));
        assert_eq!(
            json.get("confidence").and_then(Json::as_str),
            Some(confidence)
        );
        assert_eq!(json.get("vehicle_verified"), Some(&Json::Bool(false)));
    }

    fn roundtrip(json: &Json) -> Json {
        let text = crate::json::stringify(json);
        crate::json::parse(&text).expect("JSON output must round-trip")
    }

    #[test]
    fn provenance_vocabulary_is_exact_and_vehicle_verified_is_never_true() {
        let expected = [
            (Confidence::OemManual, "oem_manual"),
            (Confidence::MultiSourceConfirmed, "multi_source_confirmed"),
            (Confidence::ForumReported, "forum_reported"),
            (Confidence::ImportedUnverified, "imported_unverified"),
        ];
        assert_eq!(Confidence::ALL.len(), expected.len());
        for (confidence, text) in expected {
            assert_eq!(confidence.as_str(), text);
            assert_eq!(Confidence::parse(text), Some(confidence));
        }
        assert_eq!(Confidence::parse("verified"), None);
        assert_eq!(Confidence::parse("OEM_MANUAL"), None);

        let provenance = Provenance::new("some/path.xml", "unspecified", Confidence::OemManual);
        assert!(!provenance.vehicle_verified());
        let json = provenance.to_json();
        assert_provenance(&json, "some/path.xml", "unspecified", "oem_manual");
        assert_eq!(
            json.as_object().map(|entries| entries.len()),
            Some(4),
            "provenance JSON must carry exactly the four mandatory fields"
        );
        // Fields are private to the constructor: no code path can set true.
        assert_eq!(roundtrip(&json), json);
    }

    #[test]
    fn real_mdf_vw_counts_lookups_and_filter() {
        let Some(dataset) = real_dataset() else {
            return;
        };
        let mdf = &dataset.mdf;

        assert_eq!(mdf.file_version, "27.2.0");
        assert_eq!(mdf.part2_version, "2.2.0");
        assert_eq!(mdf.supplier_name, "Volkswagen AG");
        assert_eq!(
            mdf.description,
            "Module description file (MDF), created on Mon Feb 13 08:28:28 2023"
        );

        // Exact discovered definition counts from MDF_VW.xml.
        assert_eq!(mdf.pin_types.len(), 11);
        assert_eq!(mdf.modules.len(), 9);
        assert_eq!(mdf.protocols.len(), 12);
        assert_eq!(mdf.resources.len(), 54);
        assert_eq!(mdf.bus_types.len(), 4);
        assert_eq!(mdf.io_ctrls.len(), 28);
        assert_eq!(mdf.comparams.len(), 222);
        assert_eq!(mdf.error_codes.len(), 188);
        assert_eq!(mdf.total_definitions(), 528);
        assert_eq!(mdf.request_definition_count(), 0);

        // Lookup helpers: modules, protocols, resources, params, errors.
        let vas = mdf.module("VAS6154").expect("VAS6154 module");
        assert_eq!(vas.id, 3);
        assert_eq!(vas.description, "VAS6154 MVCI");
        assert_eq!(vas.resource_refs.len(), 24);
        assert_eq!(vas.io_ctrl_refs.len(), 23);
        assert_eq!(
            vas.conflict_groups.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![8, 2, 7, 7, 6]
        );
        assert_eq!(mdf.module("14").map(|m| m.short_name.as_str()), Some("VAS6154A"));
        let j2534 = mdf.module("J2534").expect("J2534 module");
        assert_eq!(j2534.id, 12);
        assert_eq!(j2534.resource_refs.len(), 15);
        assert_eq!(j2534.io_ctrl_refs.len(), 11);
        assert_eq!(j2534.conflict_groups.len(), 3);
        assert!(mdf.module("missing").is_none());

        let kw_kline = mdf
            .protocol("MSP_KW1281_on_ISO_9141_2")
            .expect("KW1281 K-line protocol");
        assert_eq!(kw_kline.id, 103);
        assert_eq!(kw_kline.eid, "ID_MSP_KW1281_on_ISO_9141_2");
        assert_eq!(kw_kline.params.len(), 36);
        let first_param = &kw_kline.params[0];
        assert_eq!(first_param.comparam_ref, "ID_CP_P2Max");
        assert_eq!(first_param.default_value, "1100000");
        assert_eq!(first_param.min_value.as_deref(), Some("0"));
        assert_eq!(first_param.max_value.as_deref(), Some("125000000"));
        let kw_tp16 = mdf.protocol("MSP_KW1281_on_TP16").expect("KW1281 TP16");
        assert_eq!(kw_tp16.id, 104);
        assert_eq!(kw_tp16.params.len(), 62);
        assert_eq!(
            mdf.protocol("ID_ISO_15765_3_on_ISO_15765_2")
                .map(|p| (p.id, p.params.len())),
            Some((2, 71))
        );
        assert_eq!(
            mdf.protocol("260").map(|p| p.short_name.as_str()),
            Some("ISO_14229_5_on_ISO_13400_2")
        );
        assert!(mdf.protocol("nope").is_none());

        let kline_res = mdf
            .resource("VAS6154_KW1281_KLINE1_OBD7")
            .expect("KW1281 K-line resource");
        assert_eq!(kline_res.id, 805_503_505);
        assert_eq!(kline_res.eid, "ID_2_VAS6154_KW1281_KLINE1_OBD7");
        assert_eq!(
            kline_res.description,
            "KLINE1 (ISO_9141_2_UART) on pin 7 for protocol MSP_KW1281_on_ISO_9141_2"
        );
        assert_eq!(kline_res.pins.len(), 1);
        assert_eq!(kline_res.pins[0].pin, 7);
        assert_eq!(kline_res.pins[0].pin_type_ref, "ID_K");
        assert_eq!(kline_res.bustype_ref, "ID_ISO_9141_2_UART");
        assert_eq!(kline_res.protocol_ref, "ID_MSP_KW1281_on_ISO_9141_2");
        let can_res = mdf
            .resource("SOCKET_CAN_KW1281_TP16_CAN1_HS_OBD6_14")
            .expect("SocketCAN KW1281 TP16 resource");
        assert_eq!(can_res.id, 806_289_415);
        assert_eq!(can_res.pins.len(), 2);
        assert_eq!(
            (can_res.pins[0].pin, can_res.pins[0].pin_type_ref.as_str()),
            (6, "ID_HI")
        );
        assert_eq!(
            (can_res.pins[1].pin, can_res.pins[1].pin_type_ref.as_str()),
            (14, "ID_LOW")
        );
        assert_eq!(can_res.bustype_ref, "ID_ISO_11898_2_DWCAN");
        assert_eq!(can_res.protocol_ref, "ID_MSP_KW1281_on_TP16");
        assert_eq!(mdf.resource("806289415").map(|r| r.short_name.as_str()), Some("SOCKET_CAN_KW1281_TP16_CAN1_HS_OBD6_14"));

        let bus = mdf.bus_type("ISO_11898_2_DWCAN").expect("CAN bus type");
        assert_eq!((bus.id, bus.params.len()), (0, 10));
        assert_eq!(
            mdf.bus_type("XDE_5024_UART").map(|b| (b.id, b.params.len())),
            Some((3, 0))
        );
        let cp = mdf.comparam("CP_CanTransmissionTime").expect("comparam");
        assert_eq!(cp.id, 1);
        assert_eq!(cp.eid, "ID_CP_CanTransmissionTime");
        assert_eq!(cp.data_type, "PDU_PT_UNUM32");
        assert_eq!(cp.default_value, "0");
        assert_eq!(cp.class, "TIMING");
        assert_eq!(cp.layer, "APPLICATION");
        assert_eq!(
            mdf.comparam("ID_CP_CanTransmissionTime").map(|c| c.id),
            Some(1)
        );
        let io = mdf.io_ctrl("PDU_IOCTL_GET_ETH_SWITCH_STATE").expect("io ctrl");
        assert_eq!(io.id, 134);
        assert_eq!(io.eid, "ID_PDU_IOCTL_GET_ETH_SWITCH_STATE");
        let pin = mdf.pin_type("HI").expect("pin type HI");
        assert_eq!(pin.id, 0);
        assert_eq!(pin.eid, "ID_HI");
        let err = mdf.error_code("ERR_NOT_IMPLEMENTED_YET").expect("error code");
        assert_eq!(err.id, 301);
        assert_eq!(
            err.description,
            "Indicates that an error occured, which is not defined up to now"
        );
        let last_err = mdf
            .error_code("PDU_XTRA_ERR_RAWCAN_INVALID_LENGTH")
            .expect("last error code");
        assert_eq!(last_err.id, 7400);
        assert_eq!(last_err.description, "Invalid length of TX message");

        // Deterministic filter/search (substring, all tokens, empty/limit).
        let hits = mdf.filter("KW1281", 500);
        assert_eq!(hits.len(), 39);
        assert_eq!(hits[0].kind(), "protocol");
        assert_eq!(hits[0].key(), "MSP_KW1281_on_ISO_9141_2");
        assert_eq!(hits[1].key(), "MSP_KW1281_on_TP16");
        assert_eq!(hits[2].kind(), "resource");
        assert_eq!(hits[2].key(), "VAS6154_KW1281_TP16_CAN1_HS_OBD6_14");
        assert_eq!(
            mdf.filter("KW1281", 3).len(),
            3,
            "limit must cap filter results"
        );
        assert!(mdf.filter("KW1281", 0).is_empty());
        assert!(mdf.filter("no-such-definition", 10).is_empty());
        assert_eq!(mdf.filter("", 10).len(), 10);
        assert_eq!(mdf.filter("", 1000).len(), 528);
        let exact_protocol_hits = mdf.filter("MSP_KW1281_on_ISO_9141_2", 10);
        assert_eq!(exact_protocol_hits.len(), 5);
        assert_eq!(exact_protocol_hits[0].kind(), "protocol");
        assert!(exact_protocol_hits[1..]
            .iter()
            .all(|hit| hit.kind() == "resource"));
        let vas_hits = mdf.filter("VAS6154", 100);
        assert_eq!(vas_hits.len(), 27);
        assert_eq!(vas_hits[0].key(), "VAS6154");
        assert!(mdf.filter("CAN", 10).iter().any(|hit| hit.kind() == "resource"));
        let repeated = mdf.filter("KW1281", 500);
        assert_eq!(repeated.len(), hits.len());
        assert_eq!(
            repeated.iter().map(|h| (h.kind(), h.key())).collect::<Vec<_>>(),
            hits.iter().map(|h| (h.kind(), h.key())).collect::<Vec<_>>()
        );

        // Summary JSON + provenance on every record JSON.
        let summary = mdf.summary_json();
        assert_provenance(&summary, MDF_VW_SOURCE, "unspecified", "oem_manual");
        assert_eq!(summary.get("pin_types").and_then(Json::as_u32), Some(11));
        assert_eq!(summary.get("modules").and_then(Json::as_u32), Some(9));
        assert_eq!(summary.get("protocols").and_then(Json::as_u32), Some(12));
        assert_eq!(summary.get("resources").and_then(Json::as_u32), Some(54));
        assert_eq!(summary.get("bustypes").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("io_ctrls").and_then(Json::as_u32), Some(28));
        assert_eq!(summary.get("comparams").and_then(Json::as_u32), Some(222));
        assert_eq!(summary.get("error_codes").and_then(Json::as_u32), Some(188));
        assert_eq!(summary.get("total_definitions").and_then(Json::as_u32), Some(528));
        assert_eq!(summary.get("resource_pin_entries").and_then(Json::as_u32), Some(98));
        assert_eq!(summary.get("protocol_param_overrides").and_then(Json::as_u32), Some(724));
        assert_eq!(summary.get("bustype_param_overrides").and_then(Json::as_u32), Some(24));
        assert_eq!(summary.get("module_resource_refs").and_then(Json::as_u32), Some(81));
        assert_eq!(summary.get("module_conflict_group_refs").and_then(Json::as_u32), Some(107));
        assert_eq!(summary.get("module_io_ctrl_refs").and_then(Json::as_u32), Some(143));
        assert_eq!(summary.get("request_definitions").and_then(Json::as_u32), Some(0));
        assert_eq!(roundtrip(&summary), summary);
        assert_eq!(
            crate::json::stringify(&summary),
            crate::json::stringify(&mdf.summary_json())
        );

        for record in mdf.all_records() {
            let json = record.to_json();
            assert_provenance(&json, MDF_VW_SOURCE, "unspecified", "oem_manual");
            assert_eq!(json.get("kind").and_then(Json::as_str), Some(record.kind()));
        }
        // No request records exist because the file defines none.
        assert!(!mdf.all_records().iter().any(|record| record.kind() == "request"));

        let filter_json = mdf.filter_json(Some("KW1281"), 5);
        assert_provenance(&filter_json, MDF_VW_SOURCE, "unspecified", "oem_manual");
        assert_eq!(filter_json.get("matched").and_then(Json::as_u32), Some(39));
        assert_eq!(filter_json.get("returned").and_then(Json::as_u32), Some(5));
        assert_eq!(
            filter_json
                .get("matches")
                .and_then(Json::as_array)
                .map(|items| items.len()),
            Some(5)
        );
        assert_eq!(roundtrip(&filter_json), filter_json);
        let all_json = mdf.filter_json(None, 1000);
        assert_eq!(all_json.get("matched").and_then(Json::as_u32), Some(528));
        assert_eq!(all_json.get("returned").and_then(Json::as_u32), Some(528));
        let search_json = mdf.search_json("KW1281", 2);
        assert_provenance(&search_json, MDF_VW_SOURCE, "unspecified", "oem_manual");
        assert_eq!(search_json.get("matched").and_then(Json::as_u32), Some(39));
        assert_eq!(search_json.get("returned").and_then(Json::as_u32), Some(2));
        let empty_search = mdf.search_json("   ", 5);
        assert_eq!(empty_search.get("returned").and_then(Json::as_u32), Some(0));
        assert_eq!(roundtrip(&search_json), search_json);
    }

    #[test]
    fn real_j533_counts_lookups_and_search() {
        let Some(dataset) = real_dataset() else {
            return;
        };
        let j533 = &dataset.j533;
        assert_eq!(j533.len(), 773);
        assert_eq!(j533.entries.len(), 773);
        assert!(!j533.is_empty());
        assert_eq!(j533.entries.first().map(|e| e.code), Some(0x000101));
        assert_eq!(j533.entries.last().map(|e| e.code), Some(0xEA6500));
        assert!(j533.entries.windows(2).all(|pair| pair[0].code < pair[1].code));

        let first = j533.lookup("0x000101").expect("0x000101 lookup");
        assert_eq!(first.code_hex(), "0x000101");
        assert_eq!(first.display_code, "B200044 / B200000");
        assert_eq!(first.description_ru, "Внутренняя неисправность блока: ОЗУ");
        assert_eq!(first.description_en, "Internal fault: RAM");
        assert_eq!(j533.lookup("000101").map(|e| e.code), Some(0x000101));
        assert_eq!(j533.lookup("101").map(|e| e.code), Some(0x000101));
        assert_eq!(j533.lookup_by_value(0x000101).map(|e| e.code), Some(0x000101));
        assert!(j533.lookup("0xFFFFFF").is_none());
        assert!(j533.lookup("not-hex").is_none());

        // Empty ODIS-E display codes are preserved, never fabricated.
        let empty_1 = j533.lookup("0x000400").expect("0x000400");
        assert_eq!(empty_1.display_code, "");
        assert_eq!(
            empty_1.description_en,
            "Invalid data set, function 00 (not in ODIS-E, inferred from 000402/000407)"
        );
        let empty_2 = j533.lookup("0x000600").expect("0x000600");
        assert_eq!(empty_2.display_code, "");
        let empty_3 = j533.lookup("0x8613E2").expect("0x8613E2");
        assert_eq!(empty_3.display_code, "");
        assert_eq!(
            empty_3.description_en,
            "Hands-on detection module: fault (not in ODIS-E, inferred from neighbouring codes)"
        );
        let last = j533.lookup("0xEA6500").expect("last code");
        assert_eq!(last.display_code, "U110100");
        assert_eq!(last.description_en, "Component Protection active");
        assert_eq!(
            j533.lookup("0x20214").map(|e| e.description_en.as_str()),
            Some("No communication with module 17 — instrument cluster")
        );

        // Exact search counts (case-insensitive tokens across code/display/ru/en).
        let watchdog = j533.search("watchdog", 100);
        assert_eq!(watchdog.len(), 3);
        assert_eq!(watchdog[0].code, 0x000104);
        assert_eq!(watchdog[2].code, 0x000106);
        assert_eq!(j533.search("U112600", 500).len(), 199);
        assert_eq!(j533.search("B200044", 10).len(), 1);
        assert_eq!(j533.search("component protection", 100).len(), 8);
        assert_eq!(j533.search("ОЗУ", 100).len(), 2);
        assert_eq!(j533.search("ODIS-E", 100).len(), 3);
        assert_eq!(j533.search("0x000101", 10).len(), 1);
        assert_eq!(
            j533.search("нет связи с блоком 17", 10).len(),
            1,
            "Cyrillic query must match RU descriptions"
        );
        assert_eq!(j533.search("watchdog", 2).len(), 2);
        assert!(j533.search("watchdog", 0).is_empty());
        assert!(j533.search("   ", 10).is_empty());
        assert!(j533.search("no-such-dtc-token", 10).is_empty());

        let summary = j533.summary_json();
        assert_provenance(
            &summary,
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_eq!(summary.get("total").and_then(Json::as_u32), Some(773));
        assert_eq!(summary.get("unique_codes").and_then(Json::as_u32), Some(773));
        assert_eq!(summary.get("empty_display_codes").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("slash_display_codes").and_then(Json::as_u32), Some(13));
        assert_eq!(summary.get("min_code").and_then(Json::as_str), Some("0x000101"));
        assert_eq!(summary.get("max_code").and_then(Json::as_str), Some("0xEA6500"));
        assert_eq!(
            summary
                .get("display_formats")
                .and_then(|value| value.get("single"))
                .and_then(Json::as_u32),
            Some(757)
        );
        assert_eq!(roundtrip(&summary), summary);

        let lookup_json = j533.lookup_json("0x000101");
        assert_provenance(
            &lookup_json,
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_eq!(lookup_json.get("found"), Some(&Json::Bool(true)));
        let entry_json = lookup_json.get("entry").expect("entry json");
        assert_provenance(
            entry_json,
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_eq!(
            entry_json.get("description_en").and_then(Json::as_str),
            Some("Internal fault: RAM")
        );
        assert_eq!(roundtrip(&lookup_json), lookup_json);

        let missing = j533.lookup_json("0xFFFFFF");
        assert_provenance(
            &missing,
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_eq!(missing.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing.get("entry"), Some(&Json::Null));
        let invalid = j533.lookup_json("zzzz");
        assert_eq!(invalid.get("found"), Some(&Json::Bool(false)));
        assert!(invalid.get("error").and_then(Json::as_str).is_some());

        let search_json = j533.search_json("watchdog", 2);
        assert_provenance(
            &search_json,
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_eq!(search_json.get("matched").and_then(Json::as_u32), Some(3));
        assert_eq!(search_json.get("returned").and_then(Json::as_u32), Some(2));
        assert_eq!(
            search_json
                .get("matches")
                .and_then(Json::as_array)
                .map(|items| items.len()),
            Some(2)
        );
        assert_eq!(roundtrip(&search_json), search_json);
    }

    #[test]
    fn real_kw1281test_inventory_counts_lookups_and_search() {
        let Some(dataset) = real_dataset() else {
            return;
        };
        let inv = &dataset.kw1281test;

        assert_eq!(inv.files.len(), 121);
        assert_eq!(inv.clusters.len(), 14);
        assert_eq!(inv.protocol_mentions.len(), 13);
        assert_eq!(inv.block_titles.len(), 36);
        assert_eq!(inv.controller_addresses.len(), 11);
        assert_eq!(inv.kwp2000_services.len(), 22);
        assert_eq!(inv.kwp2000_response_codes.len(), 29);
        assert_eq!(inv.ecu_protocols.len(), 2);
        assert_eq!(inv.cluster_implementation_count(), 6);
        assert_eq!(inv.cluster_instantiation_refs(), 29);

        let license_file = inv.file("LICENSE.txt").expect("LICENSE.txt");
        assert_eq!(license_file.kind, "text");
        assert_eq!(license_file.bytes, 1071);
        assert_eq!(license_file.lines, Some(21));
        let loader_bin = inv.file("EDC15/Loader.bin").expect("Loader.bin");
        assert_eq!(loader_bin.kind, "binary");
        assert_eq!(loader_bin.bytes, 1084);
        assert_eq!(loader_bin.lines, None);
        let vdo_cluster_file = inv.file("Cluster/VdoCluster.cs").expect("VdoCluster.cs");
        assert_eq!(vdo_cluster_file.kind, "source");
        assert_eq!(vdo_cluster_file.bytes, 37_665);
        assert_eq!(vdo_cluster_file.lines, Some(1111));
        let vdo_test = inv
            .file("Tests/Cluster/VdoClusterTests.cs")
            .expect("VdoClusterTests.cs");
        assert_eq!(vdo_test.kind, "test_source");
        assert_eq!(vdo_test.lines, Some(135));
        assert!(inv.file(".git/config").is_none());
        assert!(inv.file("missing.cs").is_none());

        let vdo = inv.cluster("VdoCluster").expect("VdoCluster");
        assert_eq!(vdo.declaration_kind, "class");
        assert_eq!(vdo.file, "Cluster/VdoCluster.cs");
        assert_eq!(vdo.line, 11);
        assert_eq!(vdo.implements, vec!["ICluster".to_string()]);
        assert!(vdo.implements_icluster());
        assert_eq!(vdo.instantiation_refs, 10);
        let marelli = inv.cluster("MarelliCluster").expect("MarelliCluster");
        assert_eq!(marelli.line, 10);
        assert_eq!(marelli.instantiation_refs, 4);
        let marelli_agd = inv.cluster("MarelliAgdCluster").expect("MarelliAgdCluster");
        assert_eq!(marelli_agd.implements, vec!["IDisposable".to_string()]);
        let bosch = inv.cluster("BoschRBxCluster").expect("BoschRBxCluster");
        assert_eq!(bosch.instantiation_refs, 2);
        let icluster = inv.cluster("ICluster").expect("ICluster");
        assert_eq!(icluster.declaration_kind, "interface");
        assert_eq!(icluster.line, 6);
        assert_eq!(icluster.instantiation_refs, 0);
        let key_finder = inv.cluster("VdoKeyFinder").expect("VdoKeyFinder");
        assert_eq!(key_finder.line, 7);
        assert_eq!(key_finder.instantiation_refs, 0);
        let constants = inv.cluster("Constants").expect("nested Constants");
        assert_eq!(constants.file, "Cluster/AudiC5Cluster.cs");
        assert_eq!(constants.line, 474);
        let audi_b5 = inv.cluster("AudiA4B5VdoCluster").expect("AudiA4B5VdoCluster");
        assert!(audi_b5.implements.is_empty());
        assert_eq!(audi_b5.instantiation_refs, 0);
        assert!(inv.cluster("NoSuchCluster").is_none());
        assert_eq!(
            inv.clusters
                .iter()
                .filter(|cluster| cluster.implements_icluster())
                .map(|cluster| cluster.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "AudiA4B5VdoClusterWithoutImmo",
                "AudiC5Cluster",
                "BoschRBxCluster",
                "MarelliCluster",
                "MotometerBOOCluster",
                "VdoCluster"
            ]
        );

        let kw = inv.protocol_mention("KW1281").expect("KW1281 mention");
        assert_eq!((kw.occurrences, kw.lines, kw.files.len()), (335, 319, 97));
        assert_eq!(kw.files.first().map(String::as_str), Some(".gitignore"));
        assert!(kw.files.contains(&"Airbag/IAirbagModule.cs".to_string()));
        let kwp = inv.protocol_mention("KWP2000").expect("KWP2000 mention");
        assert_eq!((kwp.occurrences, kwp.lines, kwp.files.len()), (361, 338, 25));
        assert_eq!(kwp.files.first().map(String::as_str), Some("CanBus/TP20.cs"));
        let tp20 = inv.protocol_mention("TP20").expect("TP20 mention");
        assert_eq!((tp20.occurrences, tp20.lines, tp20.files.len()), (29, 24, 4));
        let can = inv.protocol_mention("CAN").expect("CAN mention");
        assert_eq!((can.occurrences, can.lines, can.files.len()), (397, 364, 44));
        let kline = inv.protocol_mention("K-Line").expect("K-Line mention");
        assert_eq!((kline.occurrences, kline.lines, kline.files.len()), (32, 32, 17));
        let iso = inv.protocol_mention("ISO14230").expect("ISO14230 mention");
        assert_eq!((iso.occurrences, iso.lines, iso.files.len()), (11, 11, 6));
        let tp16 = inv.protocol_mention("TP16").expect("TP16 mention");
        assert_eq!((tp16.occurrences, tp16.lines, tp16.files.len()), (0, 0, 0));
        let vw2000 = inv.protocol_mention("VW2000").expect("VW2000 mention");
        assert_eq!((vw2000.occurrences, vw2000.lines, vw2000.files.len()), (0, 0, 0));
        assert!(inv.protocol_mention("NOPE").is_none());

        let group_read = inv.block_title("GroupRead").expect("GroupRead title");
        assert_eq!(group_read.value, 0x29);
        assert_eq!(group_read.enum_name, "BlockTitle");
        assert_eq!(inv.block_title("ACK").map(|v| v.value), Some(0x09));
        assert_eq!(inv.block_title("Missing"), None);
        let cluster_addr = inv.controller_address("Cluster").expect("Cluster address");
        assert_eq!(cluster_addr.value, 0x17);
        assert_eq!(
            inv.controller_address("CanGateway").map(|v| v.value),
            Some(0x19)
        );
        assert_eq!(inv.controller_address("Radio").map(|v| v.value), Some(0x56));
        let service = inv
            .kwp2000_service("readDataByLocalIdentifier")
            .expect("service");
        assert_eq!(service.value, 0x21);
        assert_eq!(
            inv.kwp2000_service("startRoutineByLocalIdentifier")
                .map(|v| v.value),
            Some(0x31)
        );
        assert_eq!(
            inv.kwp2000_service("securityAccess").map(|v| v.value),
            Some(0x27)
        );
        assert_eq!(
            inv.kwp2000_response_code("requestOutOfRange")
                .map(|v| v.value),
            Some(0x31)
        );
        assert_eq!(
            inv.kwp2000_response_code("serviceNotSupportedInActiveDiagnosticSession")
                .map(|v| v.value),
            Some(0x80)
        );
        assert_eq!(
            inv.ecu_protocols
                .iter()
                .map(|v| (v.name.as_str(), v.value))
                .collect::<Vec<_>>(),
            vec![("Kw1281", 0), ("Kwp2000", 1)]
        );
        assert_eq!(inv.ecu_protocol("Kwp2000").map(|v| v.value), Some(1));

        let summary = inv.summary_json();
        assert_provenance(
            &summary,
            KW1281TEST_UPSTREAM,
            "MIT",
            "imported_unverified",
        );
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(121));
        assert_eq!(summary.get("csharp_files").and_then(Json::as_u32), Some(89));
        assert_eq!(summary.get("source_files").and_then(Json::as_u32), Some(78));
        assert_eq!(summary.get("test_csharp_files").and_then(Json::as_u32), Some(11));
        assert_eq!(summary.get("total_bytes").and_then(Json::as_u32), Some(1_139_158));
        assert_eq!(summary.get("csharp_lines").and_then(Json::as_u32), Some(25_353));
        assert_eq!(summary.get("cluster_files").and_then(Json::as_u32), Some(13));
        assert_eq!(summary.get("clusters").and_then(Json::as_u32), Some(14));
        assert_eq!(
            summary
                .get("cluster_icluster_implementations")
                .and_then(Json::as_u32),
            Some(6)
        );
        assert_eq!(
            summary
                .get("cluster_instantiation_refs")
                .and_then(Json::as_u32),
            Some(29)
        );
        assert_eq!(summary.get("block_titles").and_then(Json::as_u32), Some(36));
        assert_eq!(
            summary.get("controller_addresses").and_then(Json::as_u32),
            Some(11)
        );
        assert_eq!(
            summary.get("kwp2000_services").and_then(Json::as_u32),
            Some(22)
        );
        assert_eq!(
            summary
                .get("kwp2000_response_codes")
                .and_then(Json::as_u32),
            Some(29)
        );
        let kinds = summary.get("files_by_kind").expect("files_by_kind");
        for (kind, count) in [
            ("assembly", 7u32),
            ("binary", 10),
            ("config", 2),
            ("doc", 2),
            ("other", 3),
            ("project", 3),
            ("python", 2),
            ("script", 2),
            ("source", 78),
            ("test_source", 11),
            ("text", 1),
        ] {
            assert_eq!(
                kinds.get(kind).and_then(Json::as_u32),
                Some(count),
                "kind {kind}"
            );
        }
        let tokens = summary.get("protocol_mentions").expect("protocol_mentions");
        assert_eq!(
            tokens
                .get("KW1281")
                .and_then(|v| v.get("occurrences"))
                .and_then(Json::as_u32),
            Some(335)
        );
        assert_eq!(
            tokens
                .get("KWP2000")
                .and_then(|v| v.get("files"))
                .and_then(Json::as_u32),
            Some(25)
        );
        assert_eq!(roundtrip(&summary), summary);

        for record in [
            license_file.to_json(),
            vdo.to_json(),
            kw.to_json(),
            group_read.to_json(),
        ] {
            assert_eq!(record.get("vehicle_verified"), Some(&Json::Bool(false)));
            assert_eq!(record.get("license").and_then(Json::as_str), Some("MIT"));
            assert_eq!(
                record.get("confidence").and_then(Json::as_str),
                Some("imported_unverified")
            );
            assert_eq!(roundtrip(&record), record);
        }
        assert_eq!(
            license_file.to_json().get("source").and_then(Json::as_str),
            Some("data/staged/seedkey_and_routines/vag-kw1281test/LICENSE.txt")
        );

        let search = inv.search_json("VdoKeyFinder", 20);
        assert_provenance(
            &search,
            KW1281TEST_UPSTREAM,
            "MIT",
            "imported_unverified",
        );
        let matches = search
            .get("matches")
            .and_then(Json::as_array)
            .expect("matches array");
        assert!(matches.iter().any(|item| {
            item.get("record_type").and_then(Json::as_str) == Some("cluster")
                && item.get("name").and_then(Json::as_str) == Some("VdoKeyFinder")
        }));
        let limited = inv.search_json("VdoKeyFinder", 1);
        assert_eq!(limited.get("returned").and_then(Json::as_u32), Some(1));
        let service_search = inv.search_json("readDataByLocalIdentifier", 5);
        assert!(service_search
            .get("matches")
            .and_then(Json::as_array)
            .is_some_and(|items| items.iter().any(|item| {
                item.get("enum").and_then(Json::as_str) == Some("DiagnosticService")
            })));
        assert_eq!(
            inv.search_json("   ", 5).get("returned").and_then(Json::as_u32),
            Some(0)
        );
        assert_eq!(roundtrip(&search), search);
    }

    #[test]
    fn real_combined_dataset_summary_and_cli_helpers() {
        let Some(dataset) = real_dataset() else {
            return;
        };
        let summary = dataset.summary_json();
        assert_provenance(
            &summary,
            SEEDKEY_ROOT,
            "unspecified",
            "imported_unverified",
        );
        assert_eq!(summary.get("source").and_then(Json::as_str), Some(SEEDKEY_ROOT));
        assert_eq!(
            summary
                .get("sources")
                .and_then(Json::as_array)
                .map(|items| items.len()),
            Some(3)
        );
        let sources = summary
            .get("sources")
            .and_then(Json::as_array)
            .expect("sources");
        assert_eq!(sources[0].get("component").and_then(Json::as_str), Some("mdf_vw_xml"));
        assert_provenance(
            &sources[0],
            MDF_VW_SOURCE,
            "unspecified",
            "oem_manual",
        );
        assert_provenance(
            &sources[1],
            J533_SOURCE,
            "PolyForm-Noncommercial-1.0.0",
            "imported_unverified",
        );
        assert_provenance(
            &sources[2],
            KW1281TEST_UPSTREAM,
            "MIT",
            "imported_unverified",
        );
        assert_eq!(
            summary
                .get("mdf_vw_xml")
                .and_then(|value| value.get("total_definitions"))
                .and_then(Json::as_u32),
            Some(528)
        );
        assert_eq!(
            summary
                .get("j533_dtc_py")
                .and_then(|value| value.get("total"))
                .and_then(Json::as_u32),
            Some(773)
        );
        assert_eq!(
            summary
                .get("kw1281test")
                .and_then(|value| value.get("files"))
                .and_then(Json::as_u32),
            Some(121)
        );
        assert_eq!(roundtrip(&summary), summary);
        assert_eq!(
            crate::json::stringify(&summary),
            crate::json::stringify(&dataset.summary_json())
        );

        let mdf_json = dataset.mdf_json(Some("KW1281"), 4);
        assert_eq!(mdf_json.get("matched").and_then(Json::as_u32), Some(39));
        assert_eq!(mdf_json.get("returned").and_then(Json::as_u32), Some(4));
        let j533_summary = dataset.j533_json(None);
        assert_eq!(j533_summary.get("total").and_then(Json::as_u32), Some(773));
        let j533_lookup = dataset.j533_json(Some("000101"));
        assert_eq!(j533_lookup.get("found"), Some(&Json::Bool(true)));
        let j533_search = dataset.j533_search_json("watchdog", 3);
        assert_eq!(j533_search.get("matched").and_then(Json::as_u32), Some(3));
        assert_eq!(
            dataset.kw1281test_json().get("files").and_then(Json::as_u32),
            Some(121)
        );
        let kw_search = dataset.kw1281test_search_json("GroupRead", 5);
        assert!(
            kw_search
                .get("matches")
                .and_then(Json::as_array)
                .is_some_and(|items| !items.is_empty())
        );
        assert_eq!(
            crate::json::stringify(&dataset.mdf_json(Some("KW1281"), 4)),
            crate::json::stringify(&mdf_json)
        );
    }

    #[test]
    fn malformed_mdf_inputs_are_rejected() {
        assert!(MdfModuleDescription::parse("").is_err());
        assert!(MdfModuleDescription::parse("<FOO/>").is_err());
        assert!(MdfModuleDescription::parse("<MVCI_MODULE_DESCRIPTION>").is_err());
        assert!(MdfModuleDescription::parse("<A>&bogus;</A>").is_err());

        let minimal = r#"<?xml version="1.0"?>
<MVCI_MODULE_DESCRIPTION FILE_VERSION="1.0" MVCI_PART2_STANDARD_VERSION="2.2.0">
  <DESCRIPTION>test</DESCRIPTION>
  <SUPPLIER_NAME>test supplier</SUPPLIER_NAME>
</MVCI_MODULE_DESCRIPTION>"#;
        let parsed = MdfModuleDescription::parse(minimal).expect("minimal valid MDF");
        assert_eq!(parsed.total_definitions(), 0);
        assert_eq!(parsed.request_definition_count(), 0);

        let missing_version = minimal.replace(" FILE_VERSION=\"1.0\"", "");
        assert!(MdfModuleDescription::parse(&missing_version).is_err());
        let missing_desc = minimal.replace("<DESCRIPTION>test</DESCRIPTION>", "");
        assert!(MdfModuleDescription::parse(&missing_desc).is_err());
        let bad_root = minimal.replace("MVCI_MODULE_DESCRIPTION", "WRONG_ROOT");
        assert!(MdfModuleDescription::parse(&bad_root).is_err());

        let bad_id = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <MODULETYPE><ID>not-a-number</ID><SHORT_NAME>M</SHORT_NAME><DESCRIPTION>d</DESCRIPTION></MODULETYPE>
</MVCI_MODULE_DESCRIPTION>"#;
        let err = MdfModuleDescription::parse(bad_id).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "expected protocol error, got {err:?}");

        let missing_module_name = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <MODULETYPE><ID>1</ID><DESCRIPTION>d</DESCRIPTION></MODULETYPE>
</MVCI_MODULE_DESCRIPTION>"#;
        assert!(MdfModuleDescription::parse(missing_module_name).is_err());

        let dangling_module_resource = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <MODULETYPE><ID>1</ID><SHORT_NAME>M</SHORT_NAME><DESCRIPTION>d</DESCRIPTION>
    <RESOURCE IDREF="ID_MISSING"/></MODULETYPE>
</MVCI_MODULE_DESCRIPTION>"#;
        let err = MdfModuleDescription::parse(dangling_module_resource).unwrap_err();
        assert!(err.to_string().contains("unknown resource"), "{err}");

        let missing_param_ref = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <PROTOCOL EID="ID_P"><ID>1</ID><SHORT_NAME>P</SHORT_NAME>
    <COMPARAM_REF><DEFAULT_VALUE>0</DEFAULT_VALUE><COMPARAM/></COMPARAM_REF>
  </PROTOCOL>
</MVCI_MODULE_DESCRIPTION>"#;
        assert!(MdfModuleDescription::parse(missing_param_ref).is_err());

        let incomplete_range = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <COMPARAM EID="ID_CP_X"><ID>1</ID><SHORT_NAME>CP_X</SHORT_NAME><DATA_TYPE>T</DATA_TYPE><DEFAULT_VALUE>0</DEFAULT_VALUE><CLASS>C</CLASS><LAYER>L</LAYER></COMPARAM>
  <PROTOCOL EID="ID_P"><ID>1</ID><SHORT_NAME>P</SHORT_NAME>
    <COMPARAM_REF><DEFAULT_VALUE>0</DEFAULT_VALUE><MIN_VALUE>0</MIN_VALUE><COMPARAM IDREF="ID_CP_X"/></COMPARAM_REF>
  </PROTOCOL>
</MVCI_MODULE_DESCRIPTION>"#;
        let err = MdfModuleDescription::parse(incomplete_range).unwrap_err();
        assert!(err.to_string().contains("incomplete MIN_VALUE/MAX_VALUE"), "{err}");

        let duplicate_eid = r#"<MVCI_MODULE_DESCRIPTION FILE_VERSION="1" MVCI_PART2_STANDARD_VERSION="2">
  <DESCRIPTION>x</DESCRIPTION><SUPPLIER_NAME>y</SUPPLIER_NAME>
  <IO_CTRL EID="ID_X"><ID>1</ID><SHORT_NAME>A</SHORT_NAME></IO_CTRL>
  <PINTYPE EID="ID_X"><ID>0</ID><SHORT_NAME>HI</SHORT_NAME></PINTYPE>
</MVCI_MODULE_DESCRIPTION>"#;
        let err = MdfModuleDescription::parse(duplicate_eid).unwrap_err();
        assert!(err.to_string().contains("duplicate EID"), "{err}");

        assert!(matches!(
            MdfModuleDescription::load_from_dir("/nonexistent-mqb-extra"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn malformed_j533_inputs_are_rejected() {
        let valid = r#""""demo docstring"""
J533_DTCS: dict[int, tuple[str, str, str]] = {
    0x000102: ('B200045', 'ПЗУ', 'Internal fault: ROM'),
    0x000101: ('B200044 / B200000', 'ОЗУ', 'Internal fault: RAM'),
}
"#;
        let parsed = parse_dtc_j533_py(valid).expect("valid fixture");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed.entries[0].code, 0x000101);
        assert_eq!(parsed.entries[1].code, 0x000102);
        assert_eq!(parsed.entries[0].description_ru, "ОЗУ");
        assert_eq!(parsed.lookup("101").map(|e| e.code), Some(0x000101));

        let empty_dict = parse_dtc_j533_py("J533_DTCS = {}\n").expect("empty dict");
        assert!(empty_dict.is_empty());

        for bad in [
            "",
            "OTHER_DTCS = {}\n",
            "J533_DTCS = {\n    0x101: ('a', 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0xGGGGGG: ('a', 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0x000101 ('a', 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b', 'c', 'd'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b', 'c')\n    0x000102: ('d', 'e', 'f'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b'),\n    0x000101: ('c', 'd', 'e'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('unterminated, 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b', 'c')\n",
            "J533_DTCS = {\n    0x000101: ('a\\q', 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a\nnewline', 'b', 'c'),\n}\n",
            "J533_DTCS = {\n    0x000101: ('a', 'b', 'c'),\n}\nEXTRA = 1\n",
            "\"\"\"unterminated docstring\nJ533_DTCS = {}\n",
            "J533_DTCS: dict[int] = missing\n",
        ] {
            let err = parse_dtc_j533_py(bad)
                .err()
                .unwrap_or_else(|| panic!("malformed input must fail: {bad:?}"));
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        let err = parse_j533_code("0x1234567").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(parse_j533_code("").is_err());
        assert!(parse_j533_code("0xZZ").is_err());
        assert_eq!(parse_j533_code("0X000101").unwrap(), 0x000101);
        assert!(matches!(
            J533DtcCatalog::load_from_dir("/nonexistent-mqb-extra"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn malformed_kw1281test_helpers_and_missing_paths_are_rejected() {
        assert!(parse_csharp_enum("", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("class X {}", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum Other { A = 1, }", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum X\n{\n A = 0xZZ,\n}", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum X\n{\n A = 1,\n", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum X\n{\n not valid member\n}", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum X\n{\n A = 1,\n A = 2,\n}", "X", "x.cs").is_err());
        assert!(parse_csharp_enum("enum X\n{\n A = 1,\n}\nextra", "X", "x.cs").is_ok());
        let parsed = parse_csharp_enum(
            "internal enum X\n{\n A = 0x01, // comment\n B,\n C = 9,\n}",
            "X",
            "x.cs",
        )
        .expect("valid enum fixture");
        assert_eq!(
            parsed
                .iter()
                .map(|v| (v.name.as_str(), v.value, v.enum_name))
                .collect::<Vec<_>>(),
            vec![("A", 1, "X"), ("B", 2, "X"), ("C", 9, "X")]
        );
        assert_eq!(parsed[0].provenance.source, "x.cs");
        assert_eq!(parsed[0].provenance.license, "MIT");
        assert_eq!(parsed[0].provenance.confidence, Confidence::ImportedUnverified);
        assert!(!parsed[0].provenance.vehicle_verified());

        assert_eq!(
            parse_csharp_type_declaration("internal sealed class Foo : ICluster, IDisposable"),
            Some((
                "Foo".to_string(),
                "class",
                vec!["ICluster".to_string(), "IDisposable".to_string()]
            ))
        );
        assert_eq!(parse_csharp_type_declaration("var @interface = x;"), None);
        assert_eq!(
            parse_csharp_type_declaration("private static class Constants"),
            Some(("Constants".to_string(), "class", Vec::new()))
        );
        assert!(parse_csharp_type_declaration("    // class Commented").is_none());

        assert!(matches!(
            Kw1281TestInventory::load_from_dir("/nonexistent-mqb-extra"),
            Err(Error::Io(_))
        ));
        assert!(matches!(
            MqbExtraDataset::load("/nonexistent-mqb-extra"),
            Err(Error::Io(_))
        ));
        assert!(matches!(
            load_mqb_extra_dir("/nonexistent-mqb-extra"),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn simulator_smoke_uses_only_existing_vag_pack_ids_and_dids() {
        use crate::brands;
        use crate::ddt4all_ecu::simulate_read_did;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;

        // Honesty note: none of MDF_VW.xml, dtc_j533.py or kw1281test supplies
        // a UDS request/response id pair or DID. All ids/DIDs below are
        // already grounded in the crate: `vag` brand pack engine pair
        // 0x7E0/0x7E8 (brands.rs), live signal DID 0x2001
        // (signals::SIGNAL_CATALOG + sim.rs) and VIN DID 0xF190
        // (uds.rs/sim.rs). No values are invented for this lane.
        let vag = brands::by_id("vag").expect("built-in VAG pack");
        let engine = vag
            .ecus
            .iter()
            .find(|ecu| ecu.name == "Engine")
            .expect("VAG engine ECU");
        assert_eq!((engine.request_id, engine.response_id), (0x7E0, 0x7E8));
        assert_eq!(crate::signals::signals_for_did(0x2001).len(), 1);

        let mut mock = MockTransport::new(vag);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let raw = client
            .read_did(engine.request_id, 0x2001)
            .expect("MockTransport answers grounded VAG live DID");
        // Tick 0: 780 rpm * 4 = 3120 (sim::sim_signal_raw).
        assert_eq!(raw, 3120u16.to_be_bytes().to_vec());
        let vin = client
            .read_did(engine.request_id, 0xF190)
            .expect("MockTransport answers VIN DID");
        assert_eq!(vin, vag.vin.as_bytes());
        let decoded = crate::signals::read_live_signals(
            &mut client,
            engine.request_id,
            &[crate::signals::signals_for_did(0x2001)[0]],
        )
        .expect("decode live RPM via existing signal catalog");
        assert_eq!(decoded.len(), 1);
        // Third UDS request against MockTransport (tick 2): 780 + 2 * 15 = 810 rpm.
        assert_eq!(decoded[0].value, 810.0);
        assert_eq!(decoded[0].text, "810 rpm");

        let imported = simulate_read_did(0x7E0, 0x7E8, 0x2001)
            .expect("ddt4all_ecu::simulate_read_did with grounded pair/DID");
        assert_eq!(imported, vec![0x01]);

        // The MDF protocol names are grounded but are PDU protocol ids, not
        // CAN ids; they are asserted only as parsed metadata, never fed to
        // the simulator as a CAN id or DID.
        if let Some(dataset) = real_dataset() {
            assert!(dataset.mdf.protocol("MSP_KW1281_on_ISO_9141_2").is_some());
            assert!(dataset.mdf.resource("VAS6154_KW1281_KLINE1_OBD7").is_some());
        }
    }
}
