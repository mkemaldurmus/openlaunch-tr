//! Lada / VAZ OEM depth module (WP4 brand #13).
//!
//! Provides a descriptive model-family catalog for Lada / VAZ, model coverage
//! joined against a loaded ddt4all [`OemCatalog`], simulator-based
//! verification of the locally linked ECU definition files
//! (`ImportedTransport` + `UdsClient`: one live `0x22` read response and one
//! `0x31` routine response per verified model), a deterministic JSON report,
//! a scanner for the local-only external source corpus under `data/lada/` and
//! a forward-compatible Automotive-9 DTC lookup helper.
//!
//! The catalog contains metadata only (id, brand, model, years, platform,
//! project codes, tier); no CAN ids, DIDs, DTCs, routines or seed-key tables
//! are invented here. Every probe is read at runtime from local ddt4all ECU
//! JSON files. The five local Lada-related ddt4all project codes are covered
//! once each: `RF90` (Lada Largus), `XGA` (Dacia BM Lada, shared B0/Dacia-Lada
//! project kept in Tier B), `XGF` (Lada Vesta), `XJN` (Lada XJN, Tier B) and
//! `XJO` (Lada XJO, Tier B). Models without a local ddt4all project keep an
//! empty `project_codes` list and are reported as gaps.
//!
//! The external sources scanned by [`scan_lada_dir`] live in local
//! `data/lada/` (gitignored): a MIT-licensed Lada car profile (parhipov /
//! OBDScanner) and MIT-licensed VAZ/LADA DTC dictionaries (weissvv / CarLab,
//! extracted to JSON). Checks of opendbc (120 DBC files), Caruspex
//! (`data/ecus`, `data/pids`, `data/dtc`) and all 954 OBDb repositories found
//! no Lada/VAZ files. DTC lookup delegates to the existing Automotive-9
//! dictionaries through [`lada_dtc_lookup`] (`Auto9Db::lookup_named`),
//! iterating the brand ids `lada` and `vaz` via
//! `automotive9::brand_manufacturers`. Today that mapping has no Lada / VAZ
//! manufacturer entry and `data/automotive9/` has no such dictionary, so the
//! lookup returns an empty list; the iteration is already wired so a future
//! mapping or dictionary file is picked up without touching this module.

use crate::automotive9::Auto9Db;
use crate::dbc::DbcDatabase;
use crate::ddt4all_ecu::{
    run_service_request, EcuDatabase, EcuRequestDef, ImportedRun, ImportedTransport, ServiceAction,
};
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::oem::OemCatalog;
use crate::transport::{Error, Result, SafetyMode};
use crate::uds::UdsClient;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Priority tier: A = mainstream Turkey-market Lada / VAZ families, B = niche /
/// EV / planned / uncertain-codename families (brand-gate required).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadaTier {
    A,
    B,
}

impl LadaTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            LadaTier::A => "A",
            LadaTier::B => "B",
        }
    }
}

/// One Lada / VAZ model family and the local ddt4all project codes it owns
/// (metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LadaModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub project_codes: &'static [&'static str],
    pub tier: LadaTier,
}

/// All Lada / VAZ model families: 10 Tier A entries (PLAN §10.3 / §11 target
/// families) followed by 9 Tier B entries (EVs, planned models, Granta FL,
/// Niva Travel and the ambiguous/codename ddt4all projects).
///
/// Brand is the canonical id `lada`; ids are unique lowercase-kebab. All five
/// real local Lada-related ddt4all project codes (`RF90`, `XGA`, `XGF`,
/// `XJN`, `XJO`) appear in exactly one entry each. Families without a local
/// ddt4all project keep an empty `project_codes` slice. Platform and year
/// strings are descriptive only and grounded in PLAN §10.3 / §11, the project
/// names and the MIT parhipov Lada car profile model list.
pub static LADA_MODELS: &[LadaModel] = &[
    // Lada — Tier A
    LadaModel {
        id: "lada-vesta",
        brand: "lada",
        model: "Vesta",
        years: "2015-2025",
        platform: "Lada B/C (2180, incl. SW/Cross)",
        project_codes: &["XGF"],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-granta",
        brand: "lada",
        model: "Granta",
        years: "2011-2025",
        platform: "Lada B/C (2190)",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-largus",
        brand: "lada",
        model: "Largus",
        years: "2012-2025",
        platform: "B0 / R90-F90",
        project_codes: &["RF90"],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-niva-legend",
        brand: "lada",
        model: "Niva Legend / 4x4",
        years: "2006-2025",
        platform: "VAZ-2121 / 21214",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-xray",
        brand: "lada",
        model: "XRAY",
        years: "2016-2022",
        platform: "Lada B (GAB, incl. Cross)",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-kalina",
        brand: "lada",
        model: "Kalina",
        years: "2004-2018",
        platform: "Lada B (1117/1118/1119, 2192/2194)",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-priora",
        brand: "lada",
        model: "Priora",
        years: "2007-2018",
        platform: "Lada B (2170)",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-4x4-urban",
        brand: "lada",
        model: "4x4 Urban",
        years: "2014-2020",
        platform: "VAZ-2121 Urban",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-largus-cross",
        brand: "lada",
        model: "Largus Cross",
        years: "2015-2025",
        platform: "B0 Cross (R90/F90)",
        project_codes: &[],
        tier: LadaTier::A,
    },
    LadaModel {
        id: "lada-samara",
        brand: "lada",
        model: "Samara / Samara 2",
        years: "1987-2013",
        platform: "VAZ-2108/2109/2113/2114/2115",
        project_codes: &[],
        tier: LadaTier::A,
    },
    // Lada — Tier B
    LadaModel {
        id: "lada-e-largus",
        brand: "lada",
        model: "e-Largus (EV)",
        years: "2023-2025",
        platform: "B0 EV (R90/F90)",
        project_codes: &[],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-e-niva",
        brand: "lada",
        model: "e-Niva (EV)",
        years: "2023-2025",
        platform: "4x4 EV",
        project_codes: &[],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-aura-azimut",
        brand: "lada",
        model: "Aura / Azimut",
        years: "2024-2025",
        platform: "Vesta tabanli",
        project_codes: &[],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-iskra",
        brand: "lada",
        model: "Iskra (planlanan)",
        years: "2024-2025",
        platform: "Lada B/C (planlanan)",
        project_codes: &[],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-xjn",
        brand: "lada",
        model: "Lada XJN",
        years: "Bilinmiyor",
        platform: "XJN (C1A ECU dosyalari)",
        project_codes: &["XJN"],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-xjo",
        brand: "lada",
        model: "Lada XJO",
        years: "Bilinmiyor",
        platform: "XJO (C1A ECU dosyalari)",
        project_codes: &["XJO"],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-bm-lada-xga",
        brand: "lada",
        model: "Lada / Dacia BM Lada",
        years: "Bilinmiyor",
        platform: "XGA (B0 / Dacia-Lada)",
        project_codes: &["XGA"],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-granta-fl",
        brand: "lada",
        model: "Granta FL",
        years: "2018-2025",
        platform: "Lada B/C (2190 FL)",
        project_codes: &[],
        tier: LadaTier::B,
    },
    LadaModel {
        id: "lada-niva-travel",
        brand: "lada",
        model: "Niva Travel",
        years: "2021-2025",
        platform: "VAZ-2123",
        project_codes: &[],
        tier: LadaTier::B,
    },
];

/// Tier A models in catalog order.
pub fn tier_a_models() -> Vec<&'static LadaModel> {
    LADA_MODELS
        .iter()
        .filter(|model| model.tier == LadaTier::A)
        .collect()
}

/// Tier B models in catalog order.
pub fn tier_b_models() -> Vec<&'static LadaModel> {
    LADA_MODELS
        .iter()
        .filter(|model| model.tier == LadaTier::B)
        .collect()
}

/// Models belonging to `brand` (case-insensitive, trimmed), catalog order.
pub fn models_by_brand(brand: &str) -> Vec<&'static LadaModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    LADA_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Lookup by model id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static LadaModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    LADA_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Resolve an exact model id or exact ddt4all project code (case-insensitive,
/// trimmed).
pub fn model_for_query(query: &str) -> Option<&'static LadaModel> {
    let wanted = query.trim();
    if wanted.is_empty() {
        return None;
    }
    model_by_id(wanted).or_else(|| {
        LADA_MODELS.iter().find(|model| {
            model
                .project_codes
                .iter()
                .any(|code| code.eq_ignore_ascii_case(wanted))
        })
    })
}

/// Model-level coverage joined from one loaded [`OemCatalog`].
///
/// `linked_projects` counts model project codes that exist in the catalog and
/// have at least one linked ECU file; `linked_files` is the number of distinct
/// ECU files linked by all project codes of the model (catalog order);
/// `missing_codes` lists project codes absent from the catalog entirely
/// (extension field, serialized only when non-empty).
#[derive(Clone, Debug, PartialEq)]
pub struct LadaCoverage {
    pub model_id: String,
    pub brand: String,
    pub model: String,
    pub years: String,
    pub platform: String,
    pub tier: LadaTier,
    pub project_codes: Vec<String>,
    pub linked_projects: usize,
    pub linked_files: usize,
    pub can_slots: usize,
    pub doip_slots: usize,
    pub missing_codes: Vec<String>,
}

impl LadaCoverage {
    /// Deterministic JSON object with the same fields as this struct
    /// (`missing_codes` only when non-empty).
    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            (
                "model_id".to_string(),
                Json::String(self.model_id.clone()),
            ),
            ("brand".to_string(), Json::String(self.brand.clone())),
            ("model".to_string(), Json::String(self.model.clone())),
            ("years".to_string(), Json::String(self.years.clone())),
            (
                "platform".to_string(),
                Json::String(self.platform.clone()),
            ),
            (
                "tier".to_string(),
                Json::String(self.tier.as_str().to_string()),
            ),
            (
                "project_codes".to_string(),
                json_strings(&self.project_codes),
            ),
            (
                "linked_projects".to_string(),
                Json::Number(self.linked_projects as f64),
            ),
            (
                "linked_files".to_string(),
                Json::Number(self.linked_files as f64),
            ),
            (
                "can_slots".to_string(),
                Json::Number(self.can_slots as f64),
            ),
            (
                "doip_slots".to_string(),
                Json::Number(self.doip_slots as f64),
            ),
        ];
        if !self.missing_codes.is_empty() {
            entries.push((
                "missing_codes".to_string(),
                json_strings(&self.missing_codes),
            ));
        }
        Json::Object(entries)
    }
}

fn json_strings(items: &[String]) -> Json {
    Json::Array(items.iter().cloned().map(Json::String).collect())
}

/// Distinct ECU files linked by any project code of `codes`, in catalog
/// (`catalog.ecus`) order.
fn linked_files_for_codes(catalog: &OemCatalog, codes: &[&'static str]) -> Vec<String> {
    let mut files: BTreeSet<String> = BTreeSet::new();
    for code in codes {
        if let Some(project) = catalog.project_by_code(code) {
            for file in &project.ecu_files {
                files.insert(file.clone());
            }
        }
    }
    if files.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for ecu in &catalog.ecus {
        if files.contains(&ecu.file) && seen.insert(ecu.file.clone()) {
            out.push(ecu.file.clone());
        }
    }
    // Defensive: include linked files not present in catalog.ecus (should not
    // happen for catalogs built by OemCatalog::load).
    for file in files {
        if seen.insert(file.clone()) {
            out.push(file);
        }
    }
    out
}

/// Join a static model definition against a loaded ddt4all catalog.
pub fn model_coverage(catalog: &OemCatalog, model: &LadaModel) -> LadaCoverage {
    let mut linked_projects = 0usize;
    let mut can_slots = 0usize;
    let mut doip_slots = 0usize;
    let mut missing_codes = Vec::new();
    for code in model.project_codes {
        match catalog.project_by_code(code) {
            Some(project) => {
                if !project.ecu_files.is_empty() {
                    linked_projects += 1;
                }
                can_slots += project.can;
                doip_slots += project.doip;
            }
            None => missing_codes.push((*code).to_string()),
        }
    }
    let linked_files = linked_files_for_codes(catalog, model.project_codes).len();
    LadaCoverage {
        model_id: model.id.to_string(),
        brand: model.brand.to_string(),
        model: model.model.to_string(),
        years: model.years.to_string(),
        platform: model.platform.to_string(),
        tier: model.tier,
        project_codes: model
            .project_codes
            .iter()
            .map(|code| (*code).to_string())
            .collect(),
        linked_projects,
        linked_files,
        can_slots,
        doip_slots,
        missing_codes,
    }
}

/// One accepted simulator probe (live `0x22` read or `0x31` routine).
#[derive(Clone, Debug, PartialEq)]
pub struct SimCheck {
    pub file: String,
    pub ecu_name: String,
    pub request_name: String,
    pub did: Option<u16>,
    pub routine_id: Option<u16>,
    pub items: usize,
    pub response_len: usize,
}

impl SimCheck {
    /// Deterministic JSON object; `did` / `routine_id` are rendered as
    /// `"0x2001"` / `"0x0201"` hex strings or `null`.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".to_string(), Json::String(self.file.clone())),
            (
                "ecu_name".to_string(),
                Json::String(self.ecu_name.clone()),
            ),
            (
                "request_name".to_string(),
                Json::String(self.request_name.clone()),
            ),
            (
                "did".to_string(),
                match self.did {
                    Some(value) => Json::String(format!("0x{value:04X}")),
                    None => Json::Null,
                },
            ),
            (
                "routine_id".to_string(),
                match self.routine_id {
                    Some(value) => Json::String(format!("0x{value:04X}")),
                    None => Json::Null,
                },
            ),
            ("items".to_string(), Json::Number(self.items as f64)),
            (
                "response_len".to_string(),
                Json::Number(self.response_len as f64),
            ),
        ])
    }
}

/// Simulator verification result for one model family.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelVerification {
    pub model_id: String,
    pub brand: String,
    pub model: String,
    pub tier: LadaTier,
    pub linked_files: usize,
    pub probes: usize,
    pub live: Option<SimCheck>,
    pub routine: Option<SimCheck>,
    pub error: Option<String>,
    pub ok: bool,
}

impl ModelVerification {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "model_id".to_string(),
                Json::String(self.model_id.clone()),
            ),
            ("brand".to_string(), Json::String(self.brand.clone())),
            ("model".to_string(), Json::String(self.model.clone())),
            (
                "tier".to_string(),
                Json::String(self.tier.as_str().to_string()),
            ),
            (
                "linked_files".to_string(),
                Json::Number(self.linked_files as f64),
            ),
            ("probes".to_string(), Json::Number(self.probes as f64)),
            (
                "live".to_string(),
                match &self.live {
                    Some(check) => check.to_json(),
                    None => Json::Null,
                },
            ),
            (
                "routine".to_string(),
                match &self.routine {
                    Some(check) => check.to_json(),
                    None => Json::Null,
                },
            ),
            (
                "error".to_string(),
                match &self.error {
                    Some(message) => Json::String(message.clone()),
                    None => Json::Null,
                },
            ),
            ("ok".to_string(), Json::Bool(self.ok)),
        ])
    }
}

/// Whether every received field of `request` can be synthesized by the
/// shared `ImportedTransport` without hitting its large non-ASCII field
/// shift overflow (`synth_field` builds raw values in a `u64`; fields longer
/// than 8 bytes that are not marked `bytesascii` panic in the simulator).
/// Such requests are skipped as a probe target instead of crashing the
/// report; the limitation is documented in `docs/gaps_lada.md`.
fn request_sim_safe(db: &EcuDatabase, request: &EcuRequestDef) -> bool {
    request.received_items.iter().all(|item| {
        if item.first_byte == 0 {
            return true;
        }
        match db.data_by_name(&item.name) {
            Some(data) => data.bytes_ascii || data.bytescount <= 8,
            None => true,
        }
    })
}

fn probe_request(
    db: &EcuDatabase,
    request: &EcuRequestDef,
    action: ServiceAction,
) -> Result<ImportedRun> {
    let mut transport = ImportedTransport::new(db.clone());
    let request_id = db.meta.send_id.unwrap_or(0x7E0);
    let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
    if let Some(recv_id) = db.meta.recv_id {
        client.set_response_id(request_id, recv_id);
    }
    run_service_request(&mut client, db, request, request_id, action)
}

/// Verify one model in the imported-ECU simulator: find one live `0x22` read
/// (response starts `0x62`, at least one decoded item) and one `0x31` routine
/// (response starts `0x71`, `Start` action), probing at most
/// `max_probe_files.max(1)` linked files in catalog order and stopping as soon
/// as both are found.
pub fn verify_model(
    catalog: &OemCatalog,
    model: &LadaModel,
    max_probe_files: usize,
) -> ModelVerification {
    let files = linked_files_for_codes(catalog, model.project_codes);
    let linked_files = files.len();
    let mut verification = ModelVerification {
        model_id: model.id.to_string(),
        brand: model.brand.to_string(),
        model: model.model.to_string(),
        tier: model.tier,
        linked_files,
        probes: 0,
        live: None,
        routine: None,
        error: None,
        ok: false,
    };
    if files.is_empty() {
        verification.error = Some("no linked ECU files for model".into());
        return verification;
    }
    let cap = max_probe_files.max(1);
    for file in files.iter().take(cap) {
        verification.probes += 1;
        let Ok(text) = catalog.read_ecu_file(file) else {
            continue;
        };
        let Ok(db) = EcuDatabase::parse_json(&text) else {
            continue;
        };

        if verification.live.is_none() {
            if let Some(request) = db.first_live_request() {
                if request_sim_safe(&db, request) {
                    if let Ok(run) = probe_request(&db, request, ServiceAction::Template) {
                        if run.response.first() == Some(&0x62) && !run.items.is_empty() {
                            verification.live = Some(SimCheck {
                                file: file.clone(),
                                ecu_name: db.meta.name.clone(),
                                request_name: request.name.clone(),
                                did: request.read_did(),
                                routine_id: None,
                                items: run.items.len(),
                                response_len: run.response.len(),
                            });
                        }
                    }
                }
            }
        }

        if verification.routine.is_none() {
            let service_requests = db.service_requests();
            let routine_request = service_requests
                .iter()
                .find(|entry| {
                    entry.routine_id.is_some() && request_sim_safe(&db, entry.request)
                })
                .or_else(|| {
                    service_requests
                        .iter()
                        .find(|entry| request_sim_safe(&db, entry.request))
                })
                .map(|entry| entry.request);
            if let Some(request) = routine_request {
                if let Ok(run) = probe_request(&db, request, ServiceAction::Start) {
                    if run.response.first() == Some(&0x71) {
                        // `run.status` mirrors response[4] when present.
                        verification.routine = Some(SimCheck {
                            file: file.clone(),
                            ecu_name: db.meta.name.clone(),
                            request_name: request.name.clone(),
                            did: request.read_did(),
                            routine_id: run.routine_id,
                            items: run.items.len(),
                            response_len: run.response.len(),
                        });
                    }
                }
            }
        }

        if verification.live.is_some() && verification.routine.is_some() {
            break;
        }
    }

    if verification.live.is_none() || verification.routine.is_none() {
        let suffix = format!(
            " in {} probed file(s) of {} linked",
            verification.probes, linked_files
        );
        verification.error =
            Some(
                match (verification.live.is_none(), verification.routine.is_none()) {
                    (true, true) => format!("no live 0x22 or routine 0x31 response verified{suffix}"),
                    (true, false) => format!("no live 0x22 response verified{suffix}"),
                    (false, true) => format!("no routine 0x31 response verified{suffix}"),
                    _ => unreachable!(),
                },
            );
    }
    verification.ok =
        verification.live.is_some() && verification.routine.is_some() && verification.error.is_none();
    verification
}

/// Verify all Tier A models (Tier A order).
pub fn verify_tier_a(catalog: &OemCatalog, max_probe_files: usize) -> Vec<ModelVerification> {
    tier_a_models()
        .into_iter()
        .map(|model| verify_model(catalog, model, max_probe_files))
        .collect()
}

/// Aggregated counts for a local Lada / VAZ source tree.
#[derive(Clone, Debug, PartialEq)]
pub struct LadaSources {
    pub root: String,
    /// Number of `.dbc` files discovered (case-insensitive extension).
    pub dbc_files: usize,
    /// Total messages across successfully parsed `.dbc` files.
    pub dbc_messages: usize,
    /// Total signals across successfully parsed `.dbc` files.
    pub dbc_signals: usize,
    /// Non-DBC files located under a directory component named `caruspex`.
    pub caruspex_files: usize,
    /// `default.json` files under an `obdb` component (one per OBDb repo).
    pub obdb_repos: usize,
    /// Total commands across successfully parsed OBDb signalsets.
    pub obdb_commands: usize,
    /// Total signals across successfully parsed OBDb signalsets.
    pub obdb_signals: usize,
    /// `.json` files located under a directory component named `dtc`.
    pub dtc_files: usize,
    /// All remaining files (licenses, READMEs, YAML/CSV/JSON notes, …).
    pub other_files: usize,
}

impl LadaSources {
    /// Deterministic JSON object with the same fields as this struct.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".to_string(), Json::String(self.root.clone())),
            (
                "dbc_files".to_string(),
                Json::Number(self.dbc_files as f64),
            ),
            (
                "dbc_messages".to_string(),
                Json::Number(self.dbc_messages as f64),
            ),
            (
                "dbc_signals".to_string(),
                Json::Number(self.dbc_signals as f64),
            ),
            (
                "caruspex_files".to_string(),
                Json::Number(self.caruspex_files as f64),
            ),
            (
                "obdb_repos".to_string(),
                Json::Number(self.obdb_repos as f64),
            ),
            (
                "obdb_commands".to_string(),
                Json::Number(self.obdb_commands as f64),
            ),
            (
                "obdb_signals".to_string(),
                Json::Number(self.obdb_signals as f64),
            ),
            (
                "dtc_files".to_string(),
                Json::Number(self.dtc_files as f64),
            ),
            (
                "other_files".to_string(),
                Json::Number(self.other_files as f64),
            ),
        ])
    }
}

/// Recursively scan `dir` and aggregate Lada / VAZ source
/// counts.
///
/// * `*.dbc` (case-insensitive) → [`DbcDatabase::parse`]: file count and
///   message/signal totals for successfully parsed files; malformed or
///   unreadable files count as files but add no messages or signals.
/// * Any other file under a directory component named `caruspex`
///   (case-insensitive) → `caruspex_files`.
/// * `default.json` under a directory component named `obdb` →
///   `obdb_repos` plus [`ObdbFile::parse`] totals for `obdb_commands` and
///   `obdb_signals`. Each `default.json` counts as one repo even when it is
///   unreadable or malformed; such files add no commands/signals.
/// * `*.json` under a directory component named `dtc` → `dtc_files`
///   (counted as-is, not parsed).
/// * Remaining files → `other_files`.
///
/// A missing, unreadable or non-directory `dir` returns [`Error::Io`].
/// Traversal order is sorted so results are deterministic.
pub fn scan_lada_dir(dir: &str) -> Result<LadaSources> {
    let root = Path::new(dir);
    let mut out = LadaSources {
        root: dir.to_string(),
        dbc_files: 0,
        dbc_messages: 0,
        dbc_signals: 0,
        caruspex_files: 0,
        obdb_repos: 0,
        obdb_commands: 0,
        obdb_signals: 0,
        dtc_files: 0,
        other_files: 0,
    };
    scan_dir_recursive(root, &mut out)?;
    Ok(out)
}

fn scan_dir_recursive(dir: &Path, out: &mut LadaSources) -> Result<()> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let file_type = meta.file_type();
        if file_type.is_dir() {
            scan_dir_recursive(&path, out)?;
        } else if file_type.is_file() {
            scan_file(&path, out);
        } else if file_type.is_symlink() {
            // Follow symlinked files only (never symlinked directories, to
            // avoid cycles in local data trees).
            if let Ok(target) = std::fs::metadata(&path) {
                if target.is_file() {
                    scan_file(&path, out);
                }
            }
        }
    }
    Ok(())
}

fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(err) => Some(String::from_utf8_lossy(err.as_bytes()).into_owned()),
    }
}

fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
}

fn under_named_dir(path: &Path, name: &str) -> bool {
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            component
                .as_os_str()
                .to_str()
                .is_some_and(|dir| dir.eq_ignore_ascii_case(name))
        })
    })
}

fn is_default_json(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("default.json"))
}

fn scan_file(path: &Path, out: &mut LadaSources) {
    let extension = extension_lower(path);

    if extension.as_deref() == Some("dbc") {
        out.dbc_files += 1;
        let Some(text) = read_text_lossy(path) else {
            return;
        };
        if let Ok(db) = DbcDatabase::parse(&text) {
            out.dbc_messages += db.messages.len();
            out.dbc_signals += db
                .messages
                .iter()
                .map(|message| message.signals.len())
                .sum::<usize>();
        }
        return;
    }

    if under_named_dir(path, "caruspex") {
        out.caruspex_files += 1;
        return;
    }

    if under_named_dir(path, "obdb") && is_default_json(path) {
        out.obdb_repos += 1;
        let Some(text) = read_text_lossy(path) else {
            return;
        };
        if let Ok(file) = ObdbFile::parse(&text) {
            out.obdb_commands += file.commands.len();
            out.obdb_signals += file
                .commands
                .iter()
                .map(|command| command.signals.len())
                .sum::<usize>();
        }
        return;
    }

    if extension.as_deref() == Some("json") && under_named_dir(path, "dtc") {
        out.dtc_files += 1;
        return;
    }

    out.other_files += 1;
}

/// Deterministic JSON report for the Lada / VAZ catalog:
/// coverage joined against `catalog`, simulator verification for every model
/// (probing at most `max_probe_files.max(1)` linked files per model), brand
/// aggregates and optional external source counts.
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`,
/// `linked_models` (coverage `linked_files > 0`), `verified_models`
/// (verification `ok`), `brands` (`[{brand, models, tier_a, tier_b, linked,
/// verified}]`, first-appearance order: `lada`),
/// `models` (coverage fields plus `verification`, catalog order) and `sources`
/// when `sources` is `Some`.
pub fn lada_report_json(
    catalog: &OemCatalog,
    max_probe_files: usize,
    sources: Option<&LadaSources>,
) -> Json {
    let total = LADA_MODELS.len();
    let tier_a_total = tier_a_models().len();
    let tier_b_total = total - tier_a_total;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in LADA_MODELS {
        if !brand_names.contains(&model.brand) {
            brand_names.push(model.brand);
        }
    }

    let mut models = Vec::with_capacity(total);
    let mut linked_models = 0usize;
    let mut verified_models = 0usize;
    // brand -> (models, tier_a, tier_b, linked, verified)
    let mut brand_stats: Vec<(&'static str, usize, usize, usize, usize, usize)> = brand_names
        .iter()
        .map(|brand| (*brand, 0usize, 0usize, 0usize, 0usize, 0usize))
        .collect();

    for model in LADA_MODELS {
        let coverage = model_coverage(catalog, model);
        let verification = verify_model(catalog, model, max_probe_files);
        let linked = coverage.linked_files > 0;
        if linked {
            linked_models += 1;
        }
        if verification.ok {
            verified_models += 1;
        }
        if let Some(stats) = brand_stats
            .iter_mut()
            .find(|entry| entry.0 == model.brand)
        {
            stats.1 += 1;
            if model.tier == LadaTier::A {
                stats.2 += 1;
            } else {
                stats.3 += 1;
            }
            if linked {
                stats.4 += 1;
            }
            if verification.ok {
                stats.5 += 1;
            }
        }
        let mut entries = match coverage.to_json() {
            Json::Object(entries) => entries,
            _ => Vec::new(),
        };
        entries.push(("verification".to_string(), verification.to_json()));
        models.push(Json::Object(entries));
    }

    let brands: Vec<Json> = brand_stats
        .into_iter()
        .map(|(brand, models, tier_a, tier_b, linked, verified)| {
            Json::Object(vec![
                ("brand".to_string(), Json::String(brand.to_string())),
                ("models".to_string(), Json::Number(models as f64)),
                ("tier_a".to_string(), Json::Number(tier_a as f64)),
                ("tier_b".to_string(), Json::Number(tier_b as f64)),
                ("linked".to_string(), Json::Number(linked as f64)),
                ("verified".to_string(), Json::Number(verified as f64)),
            ])
        })
        .collect();

    let mut fields: Vec<(String, Json)> = vec![
        (
            "models_total".to_string(),
            Json::Number(total as f64),
        ),
        (
            "tier_a_total".to_string(),
            Json::Number(tier_a_total as f64),
        ),
        (
            "tier_b_total".to_string(),
            Json::Number(tier_b_total as f64),
        ),
        (
            "linked_models".to_string(),
            Json::Number(linked_models as f64),
        ),
        (
            "verified_models".to_string(),
            Json::Number(verified_models as f64),
        ),
        ("brands".to_string(), Json::Array(brands)),
        ("models".to_string(), Json::Array(models)),
    ];
    if let Some(sources) = sources {
        fields.push(("sources".to_string(), sources.to_json()));
    }
    Json::Object(fields)
}

/// Look up a Lada / VAZ DTC through the `lada` and `vaz` brand chains
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `brand_manufacturers` has no mapping for either
/// brand id and `data/automotive9/` (10 manufacturers: AlfaRomeo, BMW,
/// Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen) has no
/// Lada / VAZ dictionary, so the result is always empty; the iteration is
/// already wired for a future mapping or dictionary file.
pub fn lada_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    const BRANDS: [&str; 2] = ["lada", "vaz"];
    let mut out: Vec<(String, String)> = Vec::new();
    for brand in BRANDS {
        for manufacturer in crate::automotive9::brand_manufacturers(brand) {
            if let Some((name, description)) = auto9.lookup_named(manufacturer, code) {
                let pair = (name.to_string(), description.to_string());
                if !out.contains(&pair) {
                    out.push(pair);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    use crate::oem::OemCatalog;
    use std::path::PathBuf;

    const PROJECTS_JSON: &str = r#"{
      "projects": {
        "All": {
          "code": "ALL",
          "addressing": {},
          "snat": {}, "dnat": {}, "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[XGF] - Lada Vesta": {
          "code": "XGF",
          "addressing": {
            "02": ["Injection", "Engine management"],
            "83": ["UCH", "Body control"]
          },
          "snat": {"02": "7E0", "83": "720"},
          "dnat": {"02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[XGA] - Dacia BM Lada": {
          "code": "XGA",
          "addressing": {
            "02": ["Injection", "Engine"],
            "83": ["UCH", "Body control"]
          },
          "snat": {"02": "7E0", "83": "720"},
          "dnat": {"02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {},
          "DoIP": {"Injection": 119}
        },
        "[XJN] - Lada XJN": {
          "code": "XJN",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        }
      }
    }"#;

    const XGF_EMS: &str = r#"{
      "endian": "Big",
      "ecuname": "EMS_XGF",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8", "baudrate": 500000},
      "autoidents": [{"diagversion": "68", "supplier": "S300", "soft": "SW01", "version": "1000"}],
      "devices": [],
      "requests": [
        {"name": "ReadEngineSpeed", "sentbytes": "22 20 01",
         "receivebyte_dataitems": {"EngineSpeed": {"firstbyte": 4}}},
        {"name": "DpfRegeneration", "sentbytes": "31 01 02 01",
         "receivebyte_dataitems": {"RegenStatus": {"firstbyte": 5}}}
      ],
      "data": {
        "EngineSpeed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                        "step": 1, "offset": 0, "divideby": 4, "unit": "rpm",
                        "description": "Engine speed"},
        "RegenStatus": {"bitscount": 8, "bytescount": 1,
                        "lists": {"0": "idle", "1": "active"}}
      }
    }"#;

    const LIVE_ONLY: &str = r#"{
      "endian": "Big",
      "ecuname": "LIVE_ONLY_ECU",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
      "requests": [
        {"name": "ReadEngineSpeed", "sentbytes": "22 20 01",
         "receivebyte_dataitems": {"EngineSpeed": {"firstbyte": 4}}}
      ],
      "data": {
        "EngineSpeed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                        "step": 1, "offset": 0, "divideby": 4, "unit": "rpm"}
      }
    }"#;

    const XGA_LIVE: &str = r#"{
      "endian": "Big",
      "ecuname": "LIVE_ONLY_XGA",
      "obd": {"protocol": "CAN", "send_id": "7E1", "recv_id": "7E9"},
      "requests": [
        {"name": "ReadSupplyVoltage", "sentbytes": "22 01 2F",
         "receivebyte_dataitems": {"Supply": {"firstbyte": 4}}}
      ],
      "data": {
        "Supply": {"bitscount": 8, "bytescount": 1, "unit": "V"}
      }
    }"#;

    const XGA_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "ABS_XGA",
      "obd": {"protocol": "CAN", "send_id": "7E1", "recv_id": "7E9"},
      "requests": [
        {"name": "ReadSupplyVoltage", "sentbytes": "22 01 2F",
         "receivebyte_dataitems": {"Supply": {"firstbyte": 4}}},
        {"name": "CalibrateSensor", "sentbytes": "31 01 02 02",
         "receivebyte_dataitems": {"CalStatus": {"firstbyte": 5}}}
      ],
      "data": {
        "Supply": {"bitscount": 8, "bytescount": 1, "unit": "V"},
        "CalStatus": {"bitscount": 8, "bytescount": 1}
      }
    }"#;

    const EMPTY_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "EMPTY_XGF",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
      "requests": [],
      "data": {}
    }"#;

    const DBC_FIXTURE: &str = r#"
VERSION ""

NS_ :
    CM_
    BA_
    BO_TX_BU_
    SG_MUL_VAL_

BS_:

BU_: ECM ECU

BO_ 256 EngineData: 8 ECM
 SG_ EngineSpeed : 7|16@1+ (0.25,0) [0|16383.75] "rpm" ECM
 SG_ EngineTemp m0 : 23|8@1- (1,-40) [-40|215] "degC" ECM
 SG_ Throttle : 24|8@0+ (0.1,0) [0|25.5] "%" ECU

BO_ 257 BodyData: 4 ECU
 SG_ DoorOpen : 0|1@0+ (1,0) [0|1] "" ECU

CM_ SG_ 256 EngineSpeed "Engine speed";
"#;

    /// Trimmed OBDb v3-shaped fixture: 2 commands, 3 signals.
    const OBDB_FIXTURE: &str = r#"{
  "notice": "test file",
  "commands": [
    {"hdr": "7E0", "rax": "7E8", "cmd": {"22": "2001"}, "signals": [
      {"id": "RPM", "path": "Engine", "name": "Engine speed",
       "fmt": {"len": 16, "div": 4, "unit": "rpm"}},
      {"id": "COOLANT", "path": "Engine", "name": "Coolant temp",
       "fmt": {"len": 8, "add": -40, "unit": "degC", "sign": true}}
    ]},
    {"hdr": "7E4", "rax": "7EC", "cmd": {"22": "4423"}, "signals": [
      {"id": "POS", "fmt": {"len": 8, "mul": 2, "unit": "volts", "max": 510}}
    ]}
  ]
}"#;

    const OBDB_SMALL: &str = r#"{"commands":[
      {"hdr":"7E0","cmd":{"22":"2001"},"signals":[
        {"id":"COOLANT","fmt":{"len":8,"add":-40,"unit":"degC"}}]}]}"#;

    struct TempTree(PathBuf);

    impl TempTree {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "openlaunch-oem-lada-{tag}-{}-{nanos}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempTree(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn str_path(&self) -> String {
            self.0.to_string_lossy().to_string()
        }

        fn write(&self, rel: &str, data: &[u8]) {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&path, data).unwrap();
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-lada-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn fixture(tag: &str, files: &[(&str, &str)]) -> (PathBuf, OemCatalog) {
        let root = temp_root(tag);
        let ecu_dir = root.join("ecu-json");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::write(root.join("projects.json"), PROJECTS_JSON).unwrap();
        let mut manifest_entries = Vec::new();
        for (name, content) in files {
            std::fs::write(ecu_dir.join(name), content).unwrap();
            let stem = name.split('_').next().unwrap_or("").to_ascii_uppercase();
            let projects = match stem.as_str() {
                "XGF" => "[\"xgf\"]",
                "XGA" => "[\"xga\"]",
                "XJN" => "[\"xjn\"]",
                "XJO" => "[\"xjo\"]",
                _ => "[]",
            };
            manifest_entries.push(format!(
                "\"{name}\":{{\"projects\":{projects},\"ecuname\":\"ECU\"}}"
            ));
        }
        std::fs::write(
            ecu_dir.join("db.json"),
            format!("{{{}}}", manifest_entries.join(",")),
        )
        .unwrap();
        let r = root.to_string_lossy().into_owned();
        let cache = root.join("cache.json").to_string_lossy().into_owned();
        let catalog = OemCatalog::load_readonly(&r, Some(&cache)).unwrap();
        (root, catalog)
    }

    #[test]
    fn static_catalog_invariants() {
        assert_eq!(LADA_MODELS.len(), 19);
        let tier_a = tier_a_models();
        let tier_b = tier_b_models();
        assert_eq!(tier_a.len(), 10);
        assert_eq!(tier_b.len(), 9);
        assert!(tier_a.len() >= 5, "at least 5 Tier A models required");
        assert!(LADA_MODELS.len() >= 12);

        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        let mut brands = BTreeSet::new();
        for model in LADA_MODELS {
            assert!(
                ids.insert(model.id.to_ascii_lowercase()),
                "duplicate id {}",
                model.id
            );
            assert_eq!(model.brand, "lada", "bad brand {} for {}", model.brand, model.id);
            brands.insert(model.brand);
            assert!(
                model
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "id must be lowercase-kebab: {}",
                model.id
            );
            assert!(!model.id.starts_with('-') && !model.id.ends_with('-'));
            assert!(!model.id.contains("--"));
            assert!(
                model.id.starts_with("lada-"),
                "id {} should be prefixed with lada-",
                model.id
            );
            assert!(!model.model.trim().is_empty(), "empty model {}", model.id);
            assert!(!model.years.trim().is_empty(), "empty years {}", model.id);
            assert!(!model.platform.trim().is_empty(), "empty platform {}", model.id);
            for code in model.project_codes {
                assert!(
                    !code.is_empty()
                        && code
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                    "code must be uppercase alnum: {code} ({})",
                    model.id
                );
                assert!(
                    codes.insert((*code).to_string()),
                    "duplicate project code {code}"
                );
            }
        }
        assert_eq!(brands.into_iter().collect::<Vec<_>>(), vec!["lada"]);
        assert_eq!(
            codes,
            ["RF90", "XGA", "XGF", "XJN", "XJO"]
                .into_iter()
                .map(String::from)
                .collect::<BTreeSet<_>>(),
            "all five real Lada-related ddt4all codes covered exactly once"
        );
        assert!(tier_a_models().iter().all(|m| m.tier == LadaTier::A));
        assert!(tier_b_models().iter().all(|m| m.tier == LadaTier::B));

        // Evidence-backed mappings from project names.
        assert_eq!(model_for_query("XGF").unwrap().id, "lada-vesta");
        assert_eq!(model_for_query("RF90").unwrap().id, "lada-largus");
        // Ambiguous / codename projects stay in Tier B.
        let xga = model_for_query("XGA").unwrap();
        assert_eq!(xga.id, "lada-bm-lada-xga");
        assert_eq!(xga.tier, LadaTier::B);
        let xjn = model_for_query("XJN").unwrap();
        assert_eq!(xjn.id, "lada-xjn");
        assert_eq!(xjn.tier, LadaTier::B);
        assert_eq!(xjn.model, "Lada XJN");
        let xjo = model_for_query("XJO").unwrap();
        assert_eq!(xjo.id, "lada-xjo");
        assert_eq!(xjo.tier, LadaTier::B);
        assert_eq!(xjo.model, "Lada XJO");
        // Families without a local ddt4all project carry an empty code list.
        for id in [
            "lada-granta",
            "lada-niva-legend",
            "lada-xray",
            "lada-kalina",
            "lada-priora",
            "lada-4x4-urban",
            "lada-largus-cross",
            "lada-samara",
            "lada-e-largus",
            "lada-e-niva",
            "lada-aura-azimut",
            "lada-iskra",
            "lada-granta-fl",
            "lada-niva-travel",
        ] {
            assert!(
                model_by_id(id).unwrap().project_codes.is_empty(),
                "{id} should have no ddt4all project code"
            );
        }
    }

    #[test]
    fn lookup_helpers_and_tier_filters() {
        assert_eq!(
            model_by_id("lada-vesta").unwrap().platform,
            "Lada B/C (2180, incl. SW/Cross)"
        );
        assert_eq!(model_by_id("LADA-VESTA").unwrap().id, "lada-vesta");
        assert!(model_by_id("  ").is_none());
        assert!(model_by_id("nope").is_none());

        assert_eq!(model_for_query("xgf").unwrap().id, "lada-vesta");
        assert_eq!(model_for_query("  XGF ").unwrap().brand, "lada");
        assert_eq!(model_for_query("rf90").unwrap().id, "lada-largus");
        assert_eq!(model_for_query("XGA").unwrap().id, "lada-bm-lada-xga");
        assert_eq!(model_for_query("xjn").unwrap().id, "lada-xjn");
        assert_eq!(model_for_query("XJO").unwrap().id, "lada-xjo");
        assert_eq!(model_for_query("lada-niva-legend").unwrap().model, "Niva Legend / 4x4");
        assert!(model_for_query("").is_none());
        assert!(model_for_query("nope").is_none());

        assert_eq!(models_by_brand("lada").len(), 19);
        assert_eq!(models_by_brand("LADA").len(), 19);
        assert_eq!(models_by_brand("  lada ").len(), 19);
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("vaz").is_empty());
        assert!(models_by_brand("nope").is_empty());
        assert!(models_by_brand("lada")
            .iter()
            .all(|m| m.brand == "lada"));

        let a = tier_a_models();
        let b = tier_b_models();
        assert_eq!(a.len() + b.len(), LADA_MODELS.len());
        assert_eq!(a.iter().filter(|m| !m.project_codes.is_empty()).count(), 2);
        assert_eq!(b.iter().filter(|m| !m.project_codes.is_empty()).count(), 3);
        assert_eq!(LadaTier::A.as_str(), "A");
        assert_eq!(LadaTier::B.as_str(), "B");
    }

    #[test]
    fn synthetic_coverage_verification_and_report() {
        let (root, catalog) = fixture(
            "main",
            &[
                ("XGF_EMS.json", XGF_EMS),
                ("XGA_00_LIVE.json", XGA_LIVE),
                ("XGA_01_ECU.json", XGA_ECU),
                ("XJN_ONLY.json", LIVE_ONLY),
            ],
        );

        // Vesta: XGF present + linked, canonical live 0x22 + routine 0x31.
        let vesta = model_by_id("lada-vesta").unwrap();
        let coverage = model_coverage(&catalog, vesta);
        assert_eq!(coverage.model_id, "lada-vesta");
        assert_eq!(coverage.brand, "lada");
        assert_eq!(coverage.tier, LadaTier::A);
        assert_eq!(coverage.project_codes, vec!["XGF"]);
        assert_eq!(coverage.linked_projects, 1);
        assert_eq!(coverage.linked_files, 1);
        assert_eq!(coverage.can_slots, 2);
        assert_eq!(coverage.doip_slots, 0);
        assert!(coverage.missing_codes.is_empty());
        let cov_text = json::stringify(&coverage.to_json());
        assert!(!cov_text.contains("missing_codes"), "{cov_text}");
        assert!(cov_text.contains("\"tier\":\"A\""), "{cov_text}");
        assert!(cov_text.contains("\"linked_files\":1"), "{cov_text}");

        // BM Lada (XGA): present + linked, one DoIP slot, two linked files.
        let xga = model_by_id("lada-bm-lada-xga").unwrap();
        let cov_xga = model_coverage(&catalog, xga);
        assert_eq!(cov_xga.tier, LadaTier::B);
        assert_eq!(cov_xga.project_codes, vec!["XGA"]);
        assert_eq!(cov_xga.linked_projects, 1);
        assert_eq!(cov_xga.linked_files, 2);
        assert_eq!(cov_xga.can_slots, 2);
        assert_eq!(cov_xga.doip_slots, 1);
        assert!(cov_xga.missing_codes.is_empty());

        // XJO: absent from fixture → missing code, no linked files.
        let xjo = model_for_query("XJO").unwrap();
        let cov_xjo = model_coverage(&catalog, xjo);
        assert_eq!(cov_xjo.linked_projects, 0);
        assert_eq!(cov_xjo.linked_files, 0);
        assert_eq!(cov_xjo.can_slots, 0);
        assert_eq!(cov_xjo.missing_codes, vec!["XJO"]);
        let cov_xjo_text = json::stringify(&cov_xjo.to_json());
        assert!(
            cov_xjo_text.contains("\"missing_codes\":[\"XJO\"]"),
            "{cov_xjo_text}"
        );

        // Granta has no project code at all: zero coverage, no missing codes.
        let granta = model_by_id("lada-granta").unwrap();
        let cov_g = model_coverage(&catalog, granta);
        assert_eq!(cov_g.linked_projects, 0);
        assert_eq!(cov_g.linked_files, 0);
        assert!(cov_g.missing_codes.is_empty());
        assert_eq!(cov_g.can_slots, 0);
        assert_eq!(cov_g.doip_slots, 0);

        // Vesta verification: one file accepted for both probes.
        let verification = verify_model(&catalog, vesta, 8);
        assert_eq!(verification.linked_files, 1);
        assert_eq!(verification.probes, 1);
        assert!(verification.ok, "{:?}", verification.error);
        assert!(verification.error.is_none());
        let live = verification.live.as_ref().unwrap();
        assert_eq!(live.file, "XGF_EMS.json");
        assert_eq!(live.ecu_name, "EMS_XGF");
        assert_eq!(live.request_name, "ReadEngineSpeed");
        assert_eq!(live.did, Some(0x2001));
        assert_eq!(live.routine_id, None);
        assert!(live.items >= 1);
        assert!(live.response_len >= 5);
        let routine = verification.routine.as_ref().unwrap();
        assert_eq!(routine.file, "XGF_EMS.json");
        assert_eq!(routine.ecu_name, "EMS_XGF");
        assert_eq!(routine.request_name, "DpfRegeneration");
        assert_eq!(routine.did, None);
        assert_eq!(routine.routine_id, Some(0x0201));
        assert!(routine.response_len >= 5);
        let v_text = json::stringify(&verification.to_json());
        assert!(v_text.contains("\"did\":\"0x2001\""), "{v_text}");
        assert!(v_text.contains("\"routine_id\":\"0x0201\""), "{v_text}");
        assert!(v_text.contains("\"ok\":true"), "{v_text}");
        assert!(v_text.contains("\"tier\":\"A\""), "{v_text}");

        // max_probe_files = 0 behaves like 1.
        let zero_cap = verify_model(&catalog, vesta, 0);
        assert!(zero_cap.ok);
        assert_eq!(zero_cap.probes, 1);

        // BM Lada crosses two files: live from XGA_00_LIVE, routine from
        // XGA_01_ECU; routine uses the ECU's declared send id 7E1.
        let ver_xga = verify_model(&catalog, xga, 8);
        assert!(ver_xga.ok, "{:?}", ver_xga.error);
        assert_eq!(ver_xga.linked_files, 2);
        assert_eq!(ver_xga.probes, 2);
        assert_eq!(ver_xga.live.as_ref().unwrap().file, "XGA_00_LIVE.json");
        assert_eq!(ver_xga.live.as_ref().unwrap().ecu_name, "LIVE_ONLY_XGA");
        assert_eq!(ver_xga.live.as_ref().unwrap().request_name, "ReadSupplyVoltage");
        assert_eq!(ver_xga.live.as_ref().unwrap().did, Some(0x012F));
        assert_eq!(ver_xga.routine.as_ref().unwrap().file, "XGA_01_ECU.json");
        assert_eq!(ver_xga.routine.as_ref().unwrap().ecu_name, "ABS_XGA");
        assert_eq!(ver_xga.routine.as_ref().unwrap().request_name, "CalibrateSensor");
        assert_eq!(ver_xga.routine.as_ref().unwrap().routine_id, Some(0x0202));

        // Probe cap 1 on BM Lada: live only, routine error reported.
        let capped_xga = verify_model(&catalog, xga, 1);
        assert!(!capped_xga.ok);
        assert_eq!(capped_xga.linked_files, 2);
        assert_eq!(capped_xga.probes, 1);
        assert!(capped_xga.live.is_some());
        assert!(capped_xga.routine.is_none());
        let err = capped_xga.error.as_deref().unwrap_or("");
        assert!(err.contains("no routine 0x31"), "{err}");
        assert!(err.contains("1 probed file(s) of 2 linked"), "{err}");

        // XJN: live-only file → live accepted, routine error reported.
        let xjn = model_by_id("lada-xjn").unwrap();
        let ver_xjn = verify_model(&catalog, xjn, 8);
        assert!(!ver_xjn.ok);
        assert_eq!(ver_xjn.linked_files, 1);
        assert_eq!(ver_xjn.probes, 1);
        assert!(ver_xjn.live.is_some());
        assert!(ver_xjn.routine.is_none());
        let err = ver_xjn.error.as_deref().unwrap_or("");
        assert!(err.contains("no routine 0x31"), "{err}");
        assert!(err.contains("1 probed file(s) of 1 linked"), "{err}");

        // Missing project code / no codes → clean failure without probing.
        let ver_xjo = verify_model(&catalog, xjo, 4);
        assert!(!ver_xjo.ok);
        assert_eq!(ver_xjo.linked_files, 0);
        assert_eq!(ver_xjo.probes, 0);
        assert!(ver_xjo.live.is_none());
        assert!(ver_xjo.routine.is_none());
        assert!(ver_xjo
            .error
            .as_deref()
            .unwrap_or("")
            .contains("no linked ECU files"));
        let ver_g = verify_model(&catalog, granta, 4);
        assert!(!ver_g.ok);
        assert_eq!(ver_g.error.as_deref(), Some("no linked ECU files for model"));

        // verify_tier_a: 10 results in Tier A order, one verified in fixture.
        let all = verify_tier_a(&catalog, 8);
        assert_eq!(all.len(), 10);
        for (ver, model) in all.iter().zip(tier_a_models()) {
            assert_eq!(ver.model_id, model.id);
            assert_eq!(ver.tier, LadaTier::A);
        }
        let ok_ids: Vec<&str> = all
            .iter()
            .filter(|v| v.ok)
            .map(|v| v.model_id.as_str())
            .collect();
        assert_eq!(ok_ids, vec!["lada-vesta"]);
        assert!(all.iter().filter(|v| !v.ok).all(|v| v.error.is_some()));

        // Combined JSON report: deterministic, brand order and counts.
        let report = lada_report_json(&catalog, 8, None);
        assert!(report.get("sources").is_none());
        assert_eq!(report.get("models_total").and_then(Json::as_f64), Some(19.0));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_f64), Some(10.0));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_f64), Some(9.0));
        assert_eq!(report.get("linked_models").and_then(Json::as_f64), Some(3.0));
        assert_eq!(report.get("verified_models").and_then(Json::as_f64), Some(2.0));
        let models = report.get("models").and_then(Json::as_array).unwrap();
        assert_eq!(models.len(), 19);
        for (entry, model) in models.iter().zip(LADA_MODELS) {
            assert_eq!(
                entry.get("model_id").and_then(Json::as_str),
                Some(model.id)
            );
            assert_eq!(entry.get("brand").and_then(Json::as_str), Some(model.brand));
            assert_eq!(entry.get("tier").and_then(Json::as_str), Some(model.tier.as_str()));
            let verification = entry.get("verification").unwrap();
            assert_eq!(
                verification.get("model_id").and_then(Json::as_str),
                Some(model.id)
            );
            assert!(verification.get("ok").is_some());
        }
        let brands = report.get("brands").and_then(Json::as_array).unwrap();
        assert_eq!(brands.len(), 1);
        let lada = &brands[0];
        assert_eq!(lada.get("brand").and_then(Json::as_str), Some("lada"));
        assert_eq!(lada.get("models").and_then(Json::as_f64), Some(19.0));
        assert_eq!(lada.get("tier_a").and_then(Json::as_f64), Some(10.0));
        assert_eq!(lada.get("tier_b").and_then(Json::as_f64), Some(9.0));
        assert_eq!(lada.get("linked").and_then(Json::as_f64), Some(3.0));
        assert_eq!(lada.get("verified").and_then(Json::as_f64), Some(2.0));

        let report_text = json::stringify(&report);
        assert_eq!(report_text, json::stringify(&lada_report_json(&catalog, 8, None)));
        assert!(report_text.contains("\"linked_models\":3"), "{report_text}");
        assert!(report_text.contains("\"verified_models\":2"), "{report_text}");

        // Optional sources field is carried verbatim in the report.
        let sources = LadaSources {
            root: "data/lada".to_string(),
            dbc_files: 1,
            dbc_messages: 50,
            dbc_signals: 400,
            caruspex_files: 3,
            obdb_repos: 2,
            obdb_commands: 100,
            obdb_signals: 900,
            dtc_files: 4,
            other_files: 20,
        };
        let with_sources = lada_report_json(&catalog, 8, Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&lada_report_json(&catalog, 8, Some(&sources)))
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/lada\",\"dbc_files\":1,\"dbc_messages\":50,\"dbc_signals\":400,\"caruspex_files\":3,\"obdb_repos\":2,\"obdb_commands\":100,\"obdb_signals\":900,\"dtc_files\":4,\"other_files\":20}"
        ));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_cap_and_partial_failure() {
        // Alphabetically XGF_00_EMPTY.json comes before XGF_EMS.json.
        let (root, catalog) = fixture(
            "cap",
            &[
                ("XGF_00_EMPTY.json", EMPTY_ECU),
                ("XGF_EMS.json", XGF_EMS),
            ],
        );
        let vesta = model_by_id("lada-vesta").unwrap();
        let coverage = model_coverage(&catalog, vesta);
        assert_eq!(coverage.linked_files, 2);

        // Cap 1 probes only the empty first file → failure with partial error.
        let capped = verify_model(&catalog, vesta, 1);
        assert_eq!(capped.probes, 1);
        assert_eq!(capped.linked_files, 2);
        assert!(!capped.ok);
        assert!(capped.live.is_none());
        assert!(capped.routine.is_none());
        assert!(capped
            .error
            .as_deref()
            .unwrap_or("")
            .contains("no live 0x22 or routine 0x31"));

        // Cap 2 probes the second file and accepts both.
        let full = verify_model(&catalog, vesta, 2);
        assert_eq!(full.probes, 2);
        assert!(full.ok, "{:?}", full.error);
        assert_eq!(full.live.as_ref().unwrap().file, "XGF_EMS.json");
        assert_eq!(full.routine.as_ref().unwrap().file, "XGF_EMS.json");

        // Routines present without any live request → only routine accepted.
        let routine_only = r#"{
          "endian": "Big",
          "ecuname": "ROUTINE_ONLY",
          "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
          "requests": [
            {"name": "CalibrateSensor", "sentbytes": "31 01 02 02",
             "receivebyte_dataitems": {"CalStatus": {"firstbyte": 5}}}
          ],
          "data": {
            "CalStatus": {"bitscount": 8, "bytescount": 1}
          }
        }"#;
        let (root2, catalog2) = fixture("routineonly", &[("XGF_ROUTINE.json", routine_only)]);
        let partial = verify_model(&catalog2, vesta, 4);
        assert!(!partial.ok);
        assert_eq!(partial.probes, 1);
        assert!(partial.live.is_none());
        assert!(partial.routine.is_some());
        let err = partial.error.as_deref().unwrap_or("");
        assert!(err.contains("no live 0x22"), "{err}");

        // Malformed ECU JSON is dropped while loading the catalog (recorded in
        // skipped_files), so it is neither linked nor probed; the valid file
        // still supplies both probes.
        let (root3, catalog3) = fixture(
            "broken",
            &[
                ("XGF_00_BROKEN.json", "{not valid json"),
                ("XGF_EMS.json", XGF_EMS),
            ],
        );
        assert_eq!(catalog3.skipped_files, vec!["XGF_00_BROKEN.json"]);
        let recovered = verify_model(&catalog3, vesta, 4);
        assert_eq!(recovered.linked_files, 1);
        assert_eq!(recovered.probes, 1);
        assert!(recovered.ok, "{:?}", recovered.error);
        assert_eq!(recovered.live.as_ref().unwrap().file, "XGF_EMS.json");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
        let _ = std::fs::remove_dir_all(&root3);
    }

    #[test]
    fn large_non_ascii_fields_are_skipped_without_panicking() {
        // Shared ImportedTransport::synth_field cannot synthesize non-ASCII
        // fields longer than 8 bytes (u64 shift overflow). verify_model must
        // skip such requests instead of crashing the report.
        const UNSAFE: &str = r#"{
          "endian": "Big",
          "ecuname": "UNSAFE_XGF",
          "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
          "requests": [
            {"name": "ReadBigRecord", "sentbytes": "22 20 01",
             "receivebyte_dataitems": {"BigRecord": {"firstbyte": 4}}},
            {"name": "RoutineBigRecord", "sentbytes": "31 01 02 03",
             "receivebyte_dataitems": {"BigRoutine": {"firstbyte": 5}}}
          ],
          "data": {
            "BigRecord": {"bitscount": 96, "bytescount": 12},
            "BigRoutine": {"bitscount": 96, "bytescount": 12}
          }
        }"#;
        let (root, catalog) = fixture("unsafeonly", &[("XGF_UNSAFE.json", UNSAFE)]);
        let vesta = model_by_id("lada-vesta").unwrap();
        let ver = verify_model(&catalog, vesta, 4);
        assert!(!ver.ok);
        assert_eq!(ver.probes, 1);
        assert!(ver.live.is_none());
        assert!(ver.routine.is_none());
        assert!(ver
            .error
            .as_deref()
            .unwrap_or("")
            .contains("no live 0x22 or routine 0x31"));

        // With a safe file first, the unsafe file is skipped and the safe file
        // supplies both probes.
        let (root2, catalog2) = fixture(
            "unsafesafe",
            &[
                ("XGF_00_UNSAFE.json", UNSAFE),
                ("XGF_EMS.json", XGF_EMS),
            ],
        );
        let ver2 = verify_model(&catalog2, vesta, 4);
        assert!(ver2.ok, "{:?}", ver2.error);
        assert_eq!(ver2.probes, 2);
        assert_eq!(ver2.live.as_ref().unwrap().file, "XGF_EMS.json");
        assert_eq!(ver2.routine.as_ref().unwrap().file, "XGF_EMS.json");

        // Large fields explicitly marked `bytesascii` remain allowed (VIN):
        // the live request pairs a 17-byte ASCII VIN with a 2-byte numeric
        // signal (so `first_live_request` still sees a resolved signal), and
        // the routine returns a 12-byte ASCII code.
        const ASCII_SAFE: &str = r#"{
          "endian": "Big",
          "ecuname": "ASCII_SAFE_XGF",
          "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
          "requests": [
            {"name": "ReadVinAndSpeed", "sentbytes": "22 F1 90",
             "receivebyte_dataitems": {"Vin": {"firstbyte": 4},
                                       "Speed": {"firstbyte": 21}}},
            {"name": "RoutineAscii", "sentbytes": "31 01 02 04",
             "receivebyte_dataitems": {"LongCode": {"firstbyte": 5}}}
          ],
          "data": {
            "Vin": {"bitscount": 136, "bytescount": 17, "bytesascii": true},
            "Speed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                      "step": 1, "offset": 0, "divideby": 4, "unit": "rpm"},
            "LongCode": {"bitscount": 96, "bytescount": 12, "bytesascii": true}
          }
        }"#;
        let (root3, catalog3) = fixture("asciisafe", &[("XGF_ASCII.json", ASCII_SAFE)]);
        let ver3 = verify_model(&catalog3, vesta, 4);
        assert!(ver3.ok, "{:?}", ver3.error);
        assert_eq!(ver3.probes, 1);
        let live = ver3.live.as_ref().unwrap();
        assert_eq!(live.did, Some(0xF190));
        assert_eq!(live.request_name, "ReadVinAndSpeed");
        assert_eq!(live.items, 2);
        assert_eq!(live.response_len, 3 + 17 + 2);
        let routine = ver3.routine.as_ref().unwrap();
        assert_eq!(routine.routine_id, Some(0x0204));
        assert_eq!(routine.request_name, "RoutineAscii");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
        let _ = std::fs::remove_dir_all(&root3);
    }

    #[test]
    fn scan_lada_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/data/ecus/lada.csv", b"family,kind,request\n");
        tree.write("caruspex/data/pids/lada-vesta.csv", b"pid,name\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Lada-Vesta/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write(
            "obdb/Lada-Vesta/generations.yaml",
            b"generations: []\n",
        );
        tree.write("obdb/Lada-Vesta/README.md", b"notes");
        tree.write("obdb/Lada-Vesta/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Lada-XRAY/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Lada-XRAY/signalsets/v3/extra.json", b"{}");
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/kierandrewett/lada.json", br#"{"P0300":"Misfire"}"#);
        tree.write("dtc/parhipov/lada.json", br#"{"codes":{}}"#);
        tree.write("dtc/parhipov/LICENSE", b"MIT");
        // Remaining files.
        tree.write("carlab/README.md", b"notes");
        tree.write("SOURCES.md", b"notes");

        let root = tree.str_path();
        let sources = scan_lada_dir(&root).unwrap();
        assert_eq!(
            sources,
            LadaSources {
                root: root.clone(),
                dbc_files: 3,
                dbc_messages: 4,
                dbc_signals: 8,
                caruspex_files: 2,
                obdb_repos: 3,
                obdb_commands: 3,
                obdb_signals: 4,
                dtc_files: 2,
                other_files: 8,
            }
        );

        let json_value = sources.to_json();
        let object = json_value.as_object().expect("to_json returns an object");
        assert_eq!(object.len(), 10);
        assert_eq!(json_value.get("root").and_then(Json::as_str), Some(root.as_str()));
        assert_eq!(json_value.get("dbc_files").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("dbc_messages").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dbc_signals").and_then(Json::as_u32), Some(8));
        assert_eq!(json_value.get("caruspex_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("obdb_repos").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_commands").and_then(Json::as_u32), Some(3));
        assert_eq!(json_value.get("obdb_signals").and_then(Json::as_u32), Some(4));
        assert_eq!(json_value.get("dtc_files").and_then(Json::as_u32), Some(2));
        assert_eq!(json_value.get("other_files").and_then(Json::as_u32), Some(8));

        // Empty directory is a valid all-zero scan.
        let empty = TempTree::new("empty");
        let empty_sources = scan_lada_dir(&empty.str_path()).unwrap();
        assert_eq!(empty_sources.root, empty.str_path());
        assert_eq!(empty_sources.dbc_files, 0);
        assert_eq!(empty_sources.dbc_messages, 0);
        assert_eq!(empty_sources.dbc_signals, 0);
        assert_eq!(empty_sources.caruspex_files, 0);
        assert_eq!(empty_sources.obdb_repos, 0);
        assert_eq!(empty_sources.obdb_commands, 0);
        assert_eq!(empty_sources.obdb_signals, 0);
        assert_eq!(empty_sources.dtc_files, 0);
        assert_eq!(empty_sources.other_files, 0);

        // Missing path and regular-file path are Io errors.
        let missing = tree.path().join("does-not-exist");
        match scan_lada_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("SOURCES.md");
        match scan_lada_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn lada_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries for the two brand ids plus already-mapped
        // manufacturers (BMW, GM) that must never leak into the result.
        let mut db =
            Auto9Db::parse_json("Lada", r#"{"P0300":"Lada misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("VAZ", r#"{"P0300":"VAZ misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap());

        // Current Automotive-9 mapping: `brand_manufacturers` has no entry
        // for lada/vaz yet (gap tracked in docs/gaps_lada.md), so the lookup
        // must return empty even though fixture dictionaries exist. Once a
        // mapping is added this branch flips to the mapped result without
        // changing the function.
        let brands = ["lada", "vaz"];
        let mapped: Vec<&str> = brands
            .into_iter()
            .filter(|brand| !crate::automotive9::brand_manufacturers(brand).is_empty())
            .collect();
        if mapped.is_empty() {
            assert!(lada_dtc_lookup(&db, "P0300").is_empty());
            assert!(lada_dtc_lookup(&db, " p0300 ").is_empty());
            assert!(lada_dtc_lookup(&db, "P9999").is_empty());
        } else {
            let expected: Vec<(String, String)> = [
                ("Lada", "Lada misfire"),
                ("VAZ", "VAZ misfire"),
            ]
            .iter()
            .filter(|(mfr, _)| {
                brands.iter().any(|brand| {
                    crate::automotive9::brand_manufacturers(brand)
                        .iter()
                        .any(|mapped_mfr| mapped_mfr.eq_ignore_ascii_case(mfr))
                })
            })
            .map(|(mfr, desc)| (mfr.to_string(), desc.to_string()))
            .collect();
            assert_eq!(lada_dtc_lookup(&db, "P0300"), expected);
            assert_eq!(lada_dtc_lookup(&db, " p0300 "), expected);
            assert!(lada_dtc_lookup(&db, "P9999").is_empty());
        }

        // Mapped non-Lada manufacturers are never returned for this chain.
        let bmw_only = Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap();
        assert!(lada_dtc_lookup(&bmw_only, "P0300").is_empty());
        let gm_only = Auto9Db::parse_json("GM", r#"{"P0300":"GM misfire"}"#).unwrap();
        assert!(lada_dtc_lookup(&gm_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Lada", "{}").unwrap();
        assert!(lada_dtc_lookup(&empty, "P0300").is_empty());

        // Local flexible DTC dirs merge under the canonical Lada entry.
        for brand in brands {
            assert_eq!(
                crate::automotive9::brand_manufacturers(brand),
                vec!["Lada"],
                "unexpected mapping for {brand}"
            );
        }
    }

    #[test]
    fn real_data_lada_smoke() {
        // Cargo runs unit tests with the crate directory as cwd, so resolve
        // the workspace-root `data/` both ways; CI without data skips.
        let data_dir = if Path::new("data/ddt4all/projects.json").is_file() {
            PathBuf::from("data")
        } else if Path::new("../../data/ddt4all/projects.json").is_file() {
            PathBuf::from("../../data")
        } else {
            eprintln!("skipping real_data_lada_smoke: data/ddt4all/projects.json not present");
            return;
        };
        let ddt4all_root = data_dir.join("ddt4all").to_string_lossy().into_owned();
        let cache = data_dir
            .join("ddt4all/.oem-index.cache.json")
            .to_string_lossy()
            .into_owned();
        let catalog =
            OemCatalog::load_readonly(&ddt4all_root, Some(&cache)).expect("load ddt4all catalog");
        eprintln!(
            "catalog: cache_hit={} cache_written={} manifest_present={} manifest_entries={} ecus={} projects_total={}",
            catalog.cache_hit,
            catalog.cache_written,
            catalog.manifest_present,
            catalog.manifest_entries,
            catalog.ecus.len(),
            catalog.projects_total
        );

        let lada_codes: BTreeSet<String> = ["RF90", "XGA", "XGF", "XJN", "XJO"]
            .into_iter()
            .map(String::from)
            .collect();
        let real_projects: Vec<&crate::oem::OemProject> = catalog
            .real_projects()
            .into_iter()
            .filter(|p| lada_codes.contains(&p.code.to_ascii_uppercase()))
            .collect();
        assert_eq!(real_projects.len(), 5, "five Lada-related ddt4all projects");
        let linked_projects = real_projects
            .iter()
            .filter(|p| !p.ecu_files.is_empty())
            .count();
        assert_eq!(linked_projects, 5, "all five projects have linked ECU files");
        let mut union: BTreeSet<String> = BTreeSet::new();
        for project in &real_projects {
            eprintln!(
                "real project: {} code={} name={} group={} can={} doip={} linked_files={}",
                project.key,
                project.code,
                project.name,
                project.group.id(),
                project.can,
                project.doip,
                project.ecu_files.len()
            );
            for file in &project.ecu_files {
                union.insert(file.clone());
            }
        }
        eprintln!("distinct linked ECU files across 5 Lada-related projects: {}", union.len());
        let group_lada = catalog
            .real_projects()
            .into_iter()
            .filter(|p| p.group == crate::oem::OemGroup::Lada)
            .count();
        eprintln!("OemGroup::Lada projects={group_lada} (XGA is classified OemGroup::Dacia by oem.rs)");

        // Every real Lada-related project code is in the static catalog
        // exactly once, and every static code exists in the real catalog.
        let mut static_codes = BTreeSet::new();
        for model in LADA_MODELS {
            for code in model.project_codes {
                assert!(static_codes.insert((*code).to_string()), "duplicate {code}");
            }
        }
        assert_eq!(static_codes, lada_codes);
        for code in &static_codes {
            assert!(catalog.project_by_code(code).is_some(), "catalog missing {code}");
        }

        // Coverage of the code-owning models against real data. RF90 only has
        // the two 500 kbps CAN network files (0 requests); its coverage is
        // linked (2 files) but simulator verification cannot succeed.
        let expected_files: [(&str, usize, usize, usize); 5] = [
            ("lada-bm-lada-xga", 115, 1, 143),
            ("lada-largus", 2, 1, 143),
            ("lada-vesta", 13, 1, 143),
            ("lada-xjn", 79, 1, 143),
            ("lada-xjo", 90, 1, 141),
        ];
        for (model_id, files, projects, can) in expected_files {
            let model = model_by_id(model_id).unwrap();
            let coverage = model_coverage(&catalog, model);
            assert_eq!(coverage.linked_files, files, "{model_id} linked_files");
            assert_eq!(coverage.linked_projects, projects, "{model_id} linked_projects");
            assert_eq!(coverage.can_slots, can, "{model_id} can_slots");
            assert_eq!(coverage.doip_slots, 0, "{model_id} doip_slots");
            assert!(
                coverage.missing_codes.is_empty(),
                "{model_id}: {:?}",
                coverage.missing_codes
            );
            eprintln!(
                "coverage: {} tier={} linked_projects={} linked_files={} can_slots={} doip_slots={}",
                model_id,
                coverage.tier.as_str(),
                coverage.linked_projects,
                coverage.linked_files,
                coverage.can_slots,
                coverage.doip_slots
            );
        }
        // Models without a local ddt4all project are known gaps (empty code
        // list, zero linked files).
        for model in LADA_MODELS {
            if model.project_codes.is_empty() {
                let coverage = model_coverage(&catalog, model);
                assert_eq!(coverage.linked_projects, 0);
                assert_eq!(coverage.linked_files, 0);
                assert_eq!(coverage.can_slots, 0);
                assert_eq!(coverage.doip_slots, 0);
                assert!(coverage.missing_codes.is_empty());
            }
        }

        // Simulator verification of all code-owning models with probe cap 48.
        let mut verified_ok = 0usize;
        for model in LADA_MODELS {
            if model.project_codes.is_empty() {
                continue;
            }
            let v = verify_model(&catalog, model, 48);
            if v.ok {
                verified_ok += 1;
            }
            eprintln!(
                "real verify: {} tier={} ok={} linked_files={} probes={} live={} routine={} error={:?}",
                v.model_id,
                v.tier.as_str(),
                v.ok,
                v.linked_files,
                v.probes,
                match &v.live {
                    Some(s) => format!(
                        "{}|{}|{}|did=0x{:04X}|items={}|len={}",
                        s.file,
                        s.request_name,
                        s.ecu_name,
                        s.did.unwrap_or(0),
                        s.items,
                        s.response_len
                    ),
                    None => "none".into(),
                },
                match &v.routine {
                    Some(s) => format!(
                        "{}|{}|{}|rid=0x{:04X}|len={}",
                        s.file,
                        s.request_name,
                        s.ecu_name,
                        s.routine_id.unwrap_or(0),
                        s.response_len
                    ),
                    None => "none".into(),
                },
                v.error
            );
        }
        eprintln!("real verify ok models={} of 5 code-owning models", verified_ok);
        assert!(verified_ok > 0, "at least one linked model should verify");

        let tier_a_verifications = verify_tier_a(&catalog, 48);
        assert_eq!(tier_a_verifications.len(), 10);
        let tier_a_linked: Vec<&ModelVerification> = tier_a_verifications
            .iter()
            .filter(|v| v.linked_files > 0)
            .collect();
        assert_eq!(tier_a_linked.len(), 2, "Tier A linked models: Largus + Vesta");
        let tier_a_ok = tier_a_verifications.iter().filter(|v| v.ok).count();
        eprintln!(
            "tier_a: total={} linked={} verified={}",
            tier_a_verifications.len(),
            tier_a_linked.len(),
            tier_a_ok
        );

        let report = lada_report_json(&catalog, 48, None);
        eprintln!(
            "report: models_total={} tier_a_total={} tier_b_total={} linked_models={} verified_models={}",
            report.get("models_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_a_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_b_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("linked_models").and_then(Json::as_u32).unwrap_or(0),
            report.get("verified_models").and_then(Json::as_u32).unwrap_or(0)
        );
        assert_eq!(report.get("models_total").and_then(Json::as_u32), Some(19));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_u32), Some(10));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_u32), Some(9));
        assert_eq!(report.get("linked_models").and_then(Json::as_u32), Some(5));
        assert_eq!(
            report.get("verified_models").and_then(Json::as_u32),
            Some(verified_ok as u32)
        );

        let lada_dir = data_dir.join("lada");
        if lada_dir.is_dir() {
            let sources = scan_lada_dir(&lada_dir.to_string_lossy()).expect("scan data/lada");
            assert_eq!(sources.dbc_files, 0);
            assert_eq!(sources.dbc_messages, 0);
            assert_eq!(sources.dbc_signals, 0);
            assert_eq!(sources.caruspex_files, 0);
            assert_eq!(sources.obdb_repos, 0);
            assert_eq!(sources.obdb_commands, 0);
            assert_eq!(sources.obdb_signals, 0);
            assert_eq!(sources.dtc_files, 2);
            assert_eq!(sources.other_files, 6);
            eprintln!("sources: {}", json::stringify(&sources.to_json()));
            let report_with = lada_report_json(&catalog, 48, Some(&sources));
            assert_eq!(report_with.get("sources"), Some(&sources.to_json()));
        } else {
            eprintln!("skipping data/lada scan: {} not present", lada_dir.display());
        }
    }
}
