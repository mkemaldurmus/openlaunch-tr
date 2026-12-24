//! Mercedes-Benz / Smart / Maybach OEM depth module (WP4 brand #8).
//!
//! Provides a descriptive model-family catalog for Mercedes-Benz, Smart and
//! Maybach (PLAN.md §10.3 priority #8), model coverage joined against a loaded
//! ddt4all [`OemCatalog`], simulator-based verification of the locally linked
//! ECU definition files (`ImportedTransport` + `UdsClient`: one live `0x22`
//! read response and one `0x31` routine response per verified model), a
//! deterministic JSON report, a scanner for the local-only external source
//! corpus under `data/mercedes/` and a forward-compatible Automotive-9 DTC
//! lookup helper.
//!
//! The catalog contains metadata only (id, brand, model, years, platform,
//! project codes, tier); no CAN ids, DIDs, DTCs, routines or seed-key tables
//! are invented here. Every probe is read at runtime from local ddt4all ECU
//! JSON files. The six local Daimler ddt4all project codes are covered once
//! each: `W176` (A-Class), `W205` (C-Class), `VS10` / `VS11` (Citan / Citan
//! II), `EDISON` (Smart 453 / ForFour) and `X60B` (uncertain Daimler "Andrew"
//! project, kept in Tier B). Models without a local ddt4all project keep an
//! empty `project_codes` list and are reported as gaps.
//!
//! The external sources scanned by [`scan_mercedes_dir`] live in local
//! `data/mercedes/` (gitignored): opendbc DBC, Caruspex CSV exports, OBDb
//! signalsets, openStar reference notes and DTC JSON dictionaries. DTC lookup
//! delegates to the existing Automotive-9 dictionaries through
//! [`mercedes_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the brand ids
//! `mercedes`, `mercedes-benz`, `smart` and `maybach` via
//! `automotive9::brand_manufacturers`. Today that mapping has no Mercedes /
//! Smart / Maybach manufacturer entry and `data/automotive9/` has no such
//! dictionary, so the lookup returns an empty list; the iteration is already
//! wired so a future mapping or dictionary file is picked up without touching
//! this module.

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

/// Priority tier: A = mainstream Turkey-market families (brand-gate
/// required), B = niche / EV / MPV / uncertain-codename families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MercedesTier {
    A,
    B,
}

impl MercedesTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            MercedesTier::A => "A",
            MercedesTier::B => "B",
        }
    }
}

/// One Mercedes-Benz / Smart / Maybach model family and the local ddt4all
/// project codes it owns (metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MercedesModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub project_codes: &'static [&'static str],
    pub tier: MercedesTier,
}

/// All Mercedes-Benz / Smart / Maybach model families: 11 Tier A entries
/// (PLAN §10.3 target families) followed by 11 Tier B entries (EVs, MPV/G-Class,
/// Maybach and the uncertain `X60B` Daimler project).
///
/// Brands use the canonical ids `mercedes-benz`, `smart`, `maybach`; ids are
/// unique lowercase-kebab. All six real local ddt4all Mercedes/Daimler
/// project codes (`EDISON`, `VS10`, `VS11`, `W176`, `W205`, `X60B`) appear in
/// exactly one entry each. Families without a local ddt4all project keep an
/// empty `project_codes` slice. Platform and year strings are descriptive
/// only and grounded in PLAN §10.3 / public model designations.
pub static MERCEDES_MODELS: &[MercedesModel] = &[
    // Mercedes-Benz — Tier A
    MercedesModel {
        id: "mercedes-benz-a-class",
        brand: "mercedes-benz",
        model: "A-Class (W176/W177)",
        years: "2012-2025",
        platform: "W176 / W177",
        project_codes: &["W176"],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-b-class",
        brand: "mercedes-benz",
        model: "B-Class (W246/W247)",
        years: "2011-2025",
        platform: "W246 / W247",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-c-class",
        brand: "mercedes-benz",
        model: "C-Class (W204/W205/W206)",
        years: "2007-2025",
        platform: "W204 / W205 / W206",
        project_codes: &["W205"],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-e-class",
        brand: "mercedes-benz",
        model: "E-Class (W212/W213)",
        years: "2009-2025",
        platform: "W212 / W213",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-cla",
        brand: "mercedes-benz",
        model: "CLA (C117/C118)",
        years: "2013-2025",
        platform: "C117 / C118",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-gla",
        brand: "mercedes-benz",
        model: "GLA (X156/H247)",
        years: "2013-2025",
        platform: "X156 / H247",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-glb",
        brand: "mercedes-benz",
        model: "GLB (X247)",
        years: "2019-2025",
        platform: "X247",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-glc",
        brand: "mercedes-benz",
        model: "GLC (X253/X254)",
        years: "2015-2025",
        platform: "X253 / X254",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-vito-sprinter",
        brand: "mercedes-benz",
        model: "Vito / Sprinter",
        years: "2010-2025",
        platform: "W639 / W447 / W906 / W907",
        project_codes: &[],
        tier: MercedesTier::A,
    },
    MercedesModel {
        id: "mercedes-benz-citan",
        brand: "mercedes-benz",
        model: "Citan / Citan II",
        years: "2012-2025",
        platform: "W415 / W420 (VS10 / VS11)",
        project_codes: &["VS10", "VS11"],
        tier: MercedesTier::A,
    },
    // Smart — Tier A
    MercedesModel {
        id: "smart-453",
        brand: "smart",
        model: "Smart 453 / ForFour",
        years: "2014-2024",
        platform: "C453 / A453 (EDISON)",
        project_codes: &["EDISON"],
        tier: MercedesTier::A,
    },
    // Mercedes-Benz — Tier B
    MercedesModel {
        id: "mercedes-benz-eqa",
        brand: "mercedes-benz",
        model: "EQA",
        years: "2021-2025",
        platform: "H243",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-eqb",
        brand: "mercedes-benz",
        model: "EQB",
        years: "2021-2025",
        platform: "X243",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-eqc",
        brand: "mercedes-benz",
        model: "EQC",
        years: "2019-2024",
        platform: "N293",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-eqe",
        brand: "mercedes-benz",
        model: "EQE",
        years: "2022-2025",
        platform: "V295 / X294",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-eqs",
        brand: "mercedes-benz",
        model: "EQS",
        years: "2021-2025",
        platform: "V297 / X296",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-eqv",
        brand: "mercedes-benz",
        model: "EQV",
        years: "2020-2025",
        platform: "W447 EV",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-g-class",
        brand: "mercedes-benz",
        model: "G-Class",
        years: "2018-2025",
        platform: "W463 / W465",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-v-class",
        brand: "mercedes-benz",
        model: "V-Class",
        years: "2014-2025",
        platform: "W447",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "mercedes-benz-x60b-andrew",
        brand: "mercedes-benz",
        model: "Daimler X60B / Andrew",
        years: "Bilinmiyor",
        platform: "X60B",
        project_codes: &["X60B"],
        tier: MercedesTier::B,
    },
    // Maybach — Tier B
    MercedesModel {
        id: "maybach-s-class",
        brand: "maybach",
        model: "Maybach S-Class",
        years: "2015-2025",
        platform: "X222 / Z223",
        project_codes: &[],
        tier: MercedesTier::B,
    },
    MercedesModel {
        id: "maybach-gls",
        brand: "maybach",
        model: "Maybach GLS",
        years: "2019-2025",
        platform: "X167",
        project_codes: &[],
        tier: MercedesTier::B,
    },
];

/// Tier A models in catalog order.
pub fn tier_a_models() -> Vec<&'static MercedesModel> {
    MERCEDES_MODELS
        .iter()
        .filter(|model| model.tier == MercedesTier::A)
        .collect()
}

/// Tier B models in catalog order.
pub fn tier_b_models() -> Vec<&'static MercedesModel> {
    MERCEDES_MODELS
        .iter()
        .filter(|model| model.tier == MercedesTier::B)
        .collect()
}

/// Models belonging to `brand` (case-insensitive, trimmed), catalog order.
pub fn models_by_brand(brand: &str) -> Vec<&'static MercedesModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    MERCEDES_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Lookup by model id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static MercedesModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    MERCEDES_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Resolve an exact model id or exact ddt4all project code (case-insensitive,
/// trimmed).
pub fn model_for_query(query: &str) -> Option<&'static MercedesModel> {
    let wanted = query.trim();
    if wanted.is_empty() {
        return None;
    }
    model_by_id(wanted).or_else(|| {
        MERCEDES_MODELS.iter().find(|model| {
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
pub struct MercedesCoverage {
    pub model_id: String,
    pub brand: String,
    pub model: String,
    pub years: String,
    pub platform: String,
    pub tier: MercedesTier,
    pub project_codes: Vec<String>,
    pub linked_projects: usize,
    pub linked_files: usize,
    pub can_slots: usize,
    pub doip_slots: usize,
    pub missing_codes: Vec<String>,
}

impl MercedesCoverage {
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
pub fn model_coverage(catalog: &OemCatalog, model: &MercedesModel) -> MercedesCoverage {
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
    MercedesCoverage {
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
    pub tier: MercedesTier,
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
/// report; the limitation is documented in `docs/gaps_mercedes.md`.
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
    model: &MercedesModel,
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

/// Aggregated counts for a local Mercedes-Benz / Smart / Maybach source tree.
#[derive(Clone, Debug, PartialEq)]
pub struct MercedesSources {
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

impl MercedesSources {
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

/// Recursively scan `dir` and aggregate Mercedes-Benz / Smart / Maybach source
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
pub fn scan_mercedes_dir(dir: &str) -> Result<MercedesSources> {
    let root = Path::new(dir);
    let mut out = MercedesSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut MercedesSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut MercedesSources) {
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

/// Deterministic JSON report for the Mercedes-Benz / Smart / Maybach catalog:
/// coverage joined against `catalog`, simulator verification for every model
/// (probing at most `max_probe_files.max(1)` linked files per model), brand
/// aggregates and optional external source counts.
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`,
/// `linked_models` (coverage `linked_files > 0`), `verified_models`
/// (verification `ok`), `brands` (`[{brand, models, tier_a, tier_b, linked,
/// verified}]`, first-appearance order: `mercedes-benz`, `smart`, `maybach`),
/// `models` (coverage fields plus `verification`, catalog order) and `sources`
/// when `sources` is `Some`.
pub fn mercedes_report_json(
    catalog: &OemCatalog,
    max_probe_files: usize,
    sources: Option<&MercedesSources>,
) -> Json {
    let total = MERCEDES_MODELS.len();
    let tier_a_total = tier_a_models().len();
    let tier_b_total = total - tier_a_total;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in MERCEDES_MODELS {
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

    for model in MERCEDES_MODELS {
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
            if model.tier == MercedesTier::A {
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

/// Look up a Mercedes-Benz / Smart / Maybach DTC through the `mercedes`,
/// `mercedes-benz`, `smart` and `maybach` brand chains
/// (`automotive9::brand_manufacturers` → `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today `brand_manufacturers` has no mapping for any of
/// these brand ids and `data/automotive9/` has no Mercedes-Benz / Smart /
/// Maybach dictionary, so the result is always empty; the iteration is already
/// wired for a future mapping or dictionary file.
pub fn mercedes_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    const BRANDS: [&str; 4] = ["mercedes", "mercedes-benz", "smart", "maybach"];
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
    use crate::oem::{OemCatalog, OemGroup};
    use std::path::PathBuf;

    const PROJECTS_JSON: &str = r#"{
      "projects": {
        "All": {
          "code": "ALL",
          "addressing": {},
          "snat": {}, "dnat": {}, "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[W176] - Daimler w176": {
          "code": "W176",
          "addressing": {
            "02": ["Injection", "Engine management"],
            "83": ["UCH", "Body control"]
          },
          "snat": {"02": "7E0", "83": "720"},
          "dnat": {"02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[VS10] - Daimler Citan": {
          "code": "VS10",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[VS11] - Daimler Citan II": {
          "code": "VS11",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {},
          "DoIP": {"Injection": 119}
        },
        "[EDISON] - Daimler Smart": {
          "code": "EDISON",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        }
      }
    }"#;

    const W176_EMS: &str = r#"{
      "endian": "Big",
      "ecuname": "EMS_W176",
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

    const VS11_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "ABS_VS11",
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
      "ecuname": "EMPTY_W176",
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
                "openlaunch-oem-mercedes-{tag}-{}-{nanos}",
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
            "openlaunch-mercedes-{}-{tag}",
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
                "W176" => "[\"w176\"]",
                "VS10" => "[\"vs10\"]",
                "VS11" => "[\"vs11\"]",
                "EDISON" => "[\"edison\"]",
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
        let catalog = OemCatalog::load(&r, Some(&cache)).unwrap();
        (root, catalog)
    }

    #[test]
    fn static_catalog_invariants() {
        assert_eq!(MERCEDES_MODELS.len(), 22);
        let tier_a = tier_a_models();
        let tier_b = tier_b_models();
        assert_eq!(tier_a.len(), 11);
        assert_eq!(tier_b.len(), 11);
        assert!(tier_a.len() >= 10, "PLAN §10.3 requires at least 10 Tier A families");
        assert!(MERCEDES_MODELS.len() >= 18);

        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        let mut brands = BTreeSet::new();
        for model in MERCEDES_MODELS {
            assert!(
                ids.insert(model.id.to_ascii_lowercase()),
                "duplicate id {}",
                model.id
            );
            assert!(
                matches!(model.brand, "mercedes-benz" | "smart" | "maybach"),
                "bad brand {} for {}",
                model.brand,
                model.id
            );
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
                model.id.starts_with(&format!("{}-", model.brand)),
                "id {} should be prefixed with brand {}",
                model.id,
                model.brand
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
        assert_eq!(
            brands.into_iter().collect::<Vec<_>>(),
            vec!["maybach", "mercedes-benz", "smart"]
        );
        assert_eq!(
            codes,
            ["EDISON", "VS10", "VS11", "W176", "W205", "X60B"]
                .into_iter()
                .map(String::from)
                .collect::<BTreeSet<_>>(),
            "all six real Daimler ddt4all codes covered exactly once"
        );
        assert!(tier_a_models().iter().all(|m| m.tier == MercedesTier::A));
        assert!(tier_b_models().iter().all(|m| m.tier == MercedesTier::B));
        assert!(
            MERCEDES_MODELS
                .iter()
                .filter(|m| m.brand == "smart")
                .all(|m| m.tier == MercedesTier::A)
        );
        assert!(MERCEDES_MODELS
            .iter()
            .filter(|m| m.brand == "maybach")
            .all(|m| m.tier == MercedesTier::B));
        // X60B is deliberately Tier B because the "Andrew" project name does
        // not identify a confirmed production model family.
        let x60b = model_for_query("X60B").unwrap();
        assert_eq!(x60b.id, "mercedes-benz-x60b-andrew");
        assert_eq!(x60b.tier, MercedesTier::B);
        // Families without a local ddt4all project carry an empty code list.
        assert!(model_by_id("mercedes-benz-b-class").unwrap().project_codes.is_empty());
        assert!(model_by_id("mercedes-benz-e-class").unwrap().project_codes.is_empty());
        assert!(model_by_id("mercedes-benz-glc").unwrap().project_codes.is_empty());
        assert!(model_by_id("mercedes-benz-eqs").unwrap().project_codes.is_empty());
    }

    #[test]
    fn lookup_helpers_and_tier_filters() {
        assert_eq!(model_by_id("mercedes-benz-a-class").unwrap().platform, "W176 / W177");
        assert_eq!(model_by_id("MERCEDES-BENZ-A-CLASS").unwrap().id, "mercedes-benz-a-class");
        assert!(model_by_id("  ").is_none());
        assert!(model_by_id("nope").is_none());

        assert_eq!(model_for_query("W176").unwrap().id, "mercedes-benz-a-class");
        assert_eq!(model_for_query("  w176 ").unwrap().brand, "mercedes-benz");
        assert_eq!(model_for_query("W205").unwrap().id, "mercedes-benz-c-class");
        assert_eq!(model_for_query("VS10").unwrap().id, "mercedes-benz-citan");
        assert_eq!(model_for_query("vs11").unwrap().id, "mercedes-benz-citan");
        assert_eq!(model_for_query("edison").unwrap().id, "smart-453");
        assert_eq!(model_for_query("x60b").unwrap().id, "mercedes-benz-x60b-andrew");
        assert_eq!(model_for_query("smart-453").unwrap().model, "Smart 453 / ForFour");
        assert!(model_for_query("").is_none());
        assert!(model_for_query("nope").is_none());

        assert_eq!(models_by_brand("mercedes-benz").len(), 19);
        assert_eq!(models_by_brand("MERCEDES-BENZ").len(), 19);
        assert_eq!(models_by_brand("smart").len(), 1);
        assert_eq!(models_by_brand("maybach").len(), 2);
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("nope").is_empty());
        assert!(models_by_brand("smart")
            .iter()
            .all(|m| m.brand == "smart"));

        let a = tier_a_models();
        let b = tier_b_models();
        assert_eq!(a.len() + b.len(), MERCEDES_MODELS.len());
        assert_eq!(a.iter().filter(|m| m.brand == "mercedes-benz").count(), 10);
        assert_eq!(a.iter().filter(|m| m.brand == "smart").count(), 1);
        assert_eq!(b.iter().filter(|m| m.brand == "mercedes-benz").count(), 9);
        assert_eq!(b.iter().filter(|m| m.brand == "maybach").count(), 2);
    }

    #[test]
    fn synthetic_coverage_verification_and_report() {
        let (root, catalog) = fixture(
            "main",
            &[
                ("W176_EMS.json", W176_EMS),
                ("VS10_ONLY.json", LIVE_ONLY),
                ("VS11_ECU.json", VS11_ECU),
                ("EDISON_HU.json", LIVE_ONLY),
            ],
        );

        // A-Class: W176 present + linked, canonical live 0x22 + routine 0x31.
        let a_class = model_by_id("mercedes-benz-a-class").unwrap();
        let coverage = model_coverage(&catalog, a_class);
        assert_eq!(coverage.model_id, "mercedes-benz-a-class");
        assert_eq!(coverage.brand, "mercedes-benz");
        assert_eq!(coverage.tier, MercedesTier::A);
        assert_eq!(coverage.project_codes, vec!["W176"]);
        assert_eq!(coverage.linked_projects, 1);
        assert_eq!(coverage.linked_files, 1);
        assert_eq!(coverage.can_slots, 2);
        assert_eq!(coverage.doip_slots, 0);
        assert!(coverage.missing_codes.is_empty());
        let cov_text = json::stringify(&coverage.to_json());
        assert!(!cov_text.contains("missing_codes"), "{cov_text}");
        assert!(cov_text.contains("\"tier\":\"A\""), "{cov_text}");
        assert!(cov_text.contains("\"linked_files\":1"), "{cov_text}");

        // C-Class: W205 absent from fixture → missing code, no linked files.
        let c_class = model_by_id("mercedes-benz-c-class").unwrap();
        let cov_c = model_coverage(&catalog, c_class);
        assert_eq!(cov_c.linked_projects, 0);
        assert_eq!(cov_c.linked_files, 0);
        assert_eq!(cov_c.can_slots, 0);
        assert_eq!(cov_c.missing_codes, vec!["W205"]);
        let cov_c_text = json::stringify(&cov_c.to_json());
        assert!(cov_c_text.contains("\"missing_codes\":[\"W205\"]"), "{cov_c_text}");

        // Citan: VS10 + VS11 both present; VS11 carries one DoIP slot.
        let citan = model_by_id("mercedes-benz-citan").unwrap();
        let cov_citan = model_coverage(&catalog, citan);
        assert_eq!(cov_citan.project_codes, vec!["VS10", "VS11"]);
        assert_eq!(cov_citan.linked_projects, 2);
        assert_eq!(cov_citan.linked_files, 2);
        assert_eq!(cov_citan.can_slots, 2);
        assert_eq!(cov_citan.doip_slots, 1);
        assert!(cov_citan.missing_codes.is_empty());

        // X60B Tier B: absent from fixture, reported via missing_codes.
        let x60b = model_for_query("X60B").unwrap();
        let cov_x = model_coverage(&catalog, x60b);
        assert_eq!(cov_x.tier, MercedesTier::B);
        assert_eq!(cov_x.missing_codes, vec!["X60B"]);

        // B-Class has no project code at all: zero coverage, no missing codes.
        let b_class = model_by_id("mercedes-benz-b-class").unwrap();
        let cov_b = model_coverage(&catalog, b_class);
        assert_eq!(cov_b.linked_projects, 0);
        assert_eq!(cov_b.linked_files, 0);
        assert!(cov_b.missing_codes.is_empty());
        assert_eq!(cov_b.can_slots, 0);
        assert_eq!(cov_b.doip_slots, 0);

        // A-Class verification: one file accepted for both probes.
        let verification = verify_model(&catalog, a_class, 8);
        assert_eq!(verification.linked_files, 1);
        assert_eq!(verification.probes, 1);
        assert!(verification.ok, "{:?}", verification.error);
        assert!(verification.error.is_none());
        let live = verification.live.as_ref().unwrap();
        assert_eq!(live.file, "W176_EMS.json");
        assert_eq!(live.ecu_name, "EMS_W176");
        assert_eq!(live.request_name, "ReadEngineSpeed");
        assert_eq!(live.did, Some(0x2001));
        assert_eq!(live.routine_id, None);
        assert!(live.items >= 1);
        assert!(live.response_len >= 5);
        let routine = verification.routine.as_ref().unwrap();
        assert_eq!(routine.file, "W176_EMS.json");
        assert_eq!(routine.ecu_name, "EMS_W176");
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
        let zero_cap = verify_model(&catalog, a_class, 0);
        assert!(zero_cap.ok);
        assert_eq!(zero_cap.probes, 1);

        // Citan crosses two files: live from VS10_ONLY, routine from VS11_ECU.
        let ver_citan = verify_model(&catalog, citan, 8);
        assert!(ver_citan.ok, "{:?}", ver_citan.error);
        assert_eq!(ver_citan.linked_files, 2);
        assert_eq!(ver_citan.probes, 2);
        assert_eq!(ver_citan.live.as_ref().unwrap().file, "VS10_ONLY.json");
        assert_eq!(ver_citan.live.as_ref().unwrap().did, Some(0x2001));
        assert_eq!(ver_citan.routine.as_ref().unwrap().file, "VS11_ECU.json");
        assert_eq!(ver_citan.routine.as_ref().unwrap().routine_id, Some(0x0202));
        // Routine request uses the ECU's declared send id 7E1, not 7E0.
        assert_eq!(ver_citan.routine.as_ref().unwrap().request_name, "CalibrateSensor");

        // Smart 453: live-only file → live accepted, routine error reported.
        let smart = model_by_id("smart-453").unwrap();
        let ver_smart = verify_model(&catalog, smart, 8);
        assert!(!ver_smart.ok);
        assert_eq!(ver_smart.linked_files, 1);
        assert_eq!(ver_smart.probes, 1);
        assert!(ver_smart.live.is_some());
        assert!(ver_smart.routine.is_none());
        let err = ver_smart.error.as_deref().unwrap_or("");
        assert!(err.contains("no routine 0x31"), "{err}");
        assert!(err.contains("1 probed file(s) of 1 linked"), "{err}");

        // Missing project code → clean failure without probing.
        let ver_c = verify_model(&catalog, c_class, 4);
        assert!(!ver_c.ok);
        assert_eq!(ver_c.linked_files, 0);
        assert_eq!(ver_c.probes, 0);
        assert!(ver_c.live.is_none());
        assert!(ver_c.routine.is_none());
        assert!(ver_c.error.as_deref().unwrap_or("").contains("no linked ECU files"));
        let ver_b = verify_model(&catalog, b_class, 4);
        assert!(!ver_b.ok);
        assert_eq!(ver_b.error.as_deref(), Some("no linked ECU files for model"));

        // verify_tier_a: 11 results in Tier A order, two verified in fixture.
        let all = verify_tier_a(&catalog, 8);
        assert_eq!(all.len(), 11);
        for (ver, model) in all.iter().zip(tier_a_models()) {
            assert_eq!(ver.model_id, model.id);
            assert_eq!(ver.tier, MercedesTier::A);
        }
        let ok_ids: Vec<&str> = all
            .iter()
            .filter(|v| v.ok)
            .map(|v| v.model_id.as_str())
            .collect();
        assert_eq!(ok_ids, vec!["mercedes-benz-a-class", "mercedes-benz-citan"]);
        assert!(all.iter().filter(|v| !v.ok).all(|v| v.error.is_some()));

        // Combined JSON report: deterministic, brand order and counts.
        let report = mercedes_report_json(&catalog, 8, None);
        assert!(report.get("sources").is_none());
        assert_eq!(report.get("models_total").and_then(Json::as_f64), Some(22.0));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_f64), Some(11.0));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_f64), Some(11.0));
        assert_eq!(report.get("linked_models").and_then(Json::as_f64), Some(3.0));
        assert_eq!(report.get("verified_models").and_then(Json::as_f64), Some(2.0));
        let models = report.get("models").and_then(Json::as_array).unwrap();
        assert_eq!(models.len(), 22);
        for (entry, model) in models.iter().zip(MERCEDES_MODELS) {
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
        assert_eq!(brands.len(), 3);
        let brand_names: Vec<&str> = brands
            .iter()
            .map(|b| b.get("brand").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(brand_names, vec!["mercedes-benz", "smart", "maybach"]);
        let mb = &brands[0];
        assert_eq!(mb.get("models").and_then(Json::as_f64), Some(19.0));
        assert_eq!(mb.get("tier_a").and_then(Json::as_f64), Some(10.0));
        assert_eq!(mb.get("tier_b").and_then(Json::as_f64), Some(9.0));
        assert_eq!(mb.get("linked").and_then(Json::as_f64), Some(2.0));
        assert_eq!(mb.get("verified").and_then(Json::as_f64), Some(2.0));
        let smart_brand = &brands[1];
        assert_eq!(smart_brand.get("models").and_then(Json::as_f64), Some(1.0));
        assert_eq!(smart_brand.get("tier_a").and_then(Json::as_f64), Some(1.0));
        assert_eq!(smart_brand.get("tier_b").and_then(Json::as_f64), Some(0.0));
        assert_eq!(smart_brand.get("linked").and_then(Json::as_f64), Some(1.0));
        assert_eq!(smart_brand.get("verified").and_then(Json::as_f64), Some(0.0));
        let maybach = &brands[2];
        assert_eq!(maybach.get("models").and_then(Json::as_f64), Some(2.0));
        assert_eq!(maybach.get("tier_a").and_then(Json::as_f64), Some(0.0));
        assert_eq!(maybach.get("tier_b").and_then(Json::as_f64), Some(2.0));
        assert_eq!(maybach.get("linked").and_then(Json::as_f64), Some(0.0));
        assert_eq!(maybach.get("verified").and_then(Json::as_f64), Some(0.0));

        let report_text = json::stringify(&report);
        assert_eq!(report_text, json::stringify(&mercedes_report_json(&catalog, 8, None)));
        assert!(report_text.contains("\"linked_models\":3"), "{report_text}");
        assert!(report_text.contains("\"verified_models\":2"), "{report_text}");

        // Optional sources field is carried verbatim in the report.
        let sources = MercedesSources {
            root: "data/mercedes".to_string(),
            dbc_files: 1,
            dbc_messages: 50,
            dbc_signals: 400,
            caruspex_files: 3,
            obdb_repos: 48,
            obdb_commands: 100,
            obdb_signals: 900,
            dtc_files: 4,
            other_files: 20,
        };
        let with_sources = mercedes_report_json(&catalog, 8, Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&mercedes_report_json(&catalog, 8, Some(&sources)))
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/mercedes\",\"dbc_files\":1,\"dbc_messages\":50,\"dbc_signals\":400,\"caruspex_files\":3,\"obdb_repos\":48,\"obdb_commands\":100,\"obdb_signals\":900,\"dtc_files\":4,\"other_files\":20}"
        ));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_cap_and_partial_failure() {
        // Alphabetically W176_00_EMPTY.json comes before W176_EMS.json.
        let (root, catalog) = fixture(
            "cap",
            &[
                ("W176_00_EMPTY.json", EMPTY_ECU),
                ("W176_EMS.json", W176_EMS),
            ],
        );
        let a_class = model_by_id("mercedes-benz-a-class").unwrap();
        let coverage = model_coverage(&catalog, a_class);
        assert_eq!(coverage.linked_files, 2);

        // Cap 1 probes only the empty first file → failure with partial error.
        let capped = verify_model(&catalog, a_class, 1);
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
        let full = verify_model(&catalog, a_class, 2);
        assert_eq!(full.probes, 2);
        assert!(full.ok, "{:?}", full.error);
        assert_eq!(full.live.as_ref().unwrap().file, "W176_EMS.json");
        assert_eq!(full.routine.as_ref().unwrap().file, "W176_EMS.json");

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
        let (root2, catalog2) = fixture("routineonly", &[("W176_ROUTINE.json", routine_only)]);
        let partial = verify_model(&catalog2, a_class, 4);
        assert!(!partial.ok);
        assert_eq!(partial.probes, 1);
        assert!(partial.live.is_none());
        assert!(partial.routine.is_some());
        let err = partial.error.as_deref().unwrap_or("");
        assert!(err.contains("no live 0x22"), "{err}");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn large_non_ascii_fields_are_skipped_without_panicking() {
        // Shared ImportedTransport::synth_field cannot synthesize non-ASCII
        // fields longer than 8 bytes (u64 shift overflow). verify_model must
        // skip such requests instead of crashing the report.
        const UNSAFE: &str = r#"{
          "endian": "Big",
          "ecuname": "UNSAFE_W176",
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
        let (root, catalog) = fixture("unsafeonly", &[("W176_UNSAFE.json", UNSAFE)]);
        let a_class = model_by_id("mercedes-benz-a-class").unwrap();
        let ver = verify_model(&catalog, a_class, 4);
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
                ("W176_00_UNSAFE.json", UNSAFE),
                ("W176_EMS.json", W176_EMS),
            ],
        );
        let ver2 = verify_model(&catalog2, a_class, 4);
        assert!(ver2.ok, "{:?}", ver2.error);
        assert_eq!(ver2.probes, 2);
        assert_eq!(ver2.live.as_ref().unwrap().file, "W176_EMS.json");
        assert_eq!(ver2.routine.as_ref().unwrap().file, "W176_EMS.json");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn scan_mercedes_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/data/ecus/mercedes.csv", b"family,kind,request\n");
        tree.write("caruspex/data/pids/mercedes-sprinter-w906.csv", b"pid,name\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Mercedes-Benz-A-Class/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write(
            "obdb/Mercedes-Benz-A-Class/generations.yaml",
            b"generations: []\n",
        );
        tree.write("obdb/Mercedes-Benz-A-Class/README.md", b"notes");
        tree.write("obdb/Mercedes-Benz-A-Class/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Mercedes-Benz-EQS/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write("obdb/Mercedes-Benz-EQS/signalsets/v3/extra.json", b"{}");
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/kierandrewett/mercedes-benz.json", br#"{"P0300":"Misfire"}"#);
        tree.write("dtc/parhipov/mercedes-dtc.json", br#"{"codes":{}}"#);
        tree.write("dtc/parhipov/LICENSE", b"MIT");
        // Remaining files.
        tree.write("openstar/README.md", b"notes");
        tree.write("README.md", b"notes");

        let root = tree.str_path();
        let sources = scan_mercedes_dir(&root).unwrap();
        assert_eq!(
            sources,
            MercedesSources {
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
        let empty_sources = scan_mercedes_dir(&empty.str_path()).unwrap();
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
        match scan_mercedes_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_mercedes_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn mercedes_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers() {
        // Fixture dictionaries for the three brands plus an already-mapped
        // manufacturer (BMW) that must never leak into the result.
        let mut db =
            Auto9Db::parse_json("Mercedes-Benz", r#"{"P0300":"Mercedes misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("Smart", r#"{"P0300":"Smart misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Maybach", r#"{"P0300":"Maybach misfire"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap());

        // Current Automotive-9 mapping: `brand_manufacturers` has no entry
        // for mercedes/mercedes-benz/smart/maybach yet (gap tracked in
        // docs/gaps_mercedes.md), so the lookup must return empty even though
        // fixture dictionaries exist. Once a mapping is added this branch
        // flips to the mapped result without changing the function.
        let brands = ["mercedes", "mercedes-benz", "smart", "maybach"];
        let mapped: Vec<&str> = brands
            .into_iter()
            .filter(|brand| !crate::automotive9::brand_manufacturers(brand).is_empty())
            .collect();
        if mapped.is_empty() {
            assert!(mercedes_dtc_lookup(&db, "P0300").is_empty());
            assert!(mercedes_dtc_lookup(&db, " p0300 ").is_empty());
            assert!(mercedes_dtc_lookup(&db, "P9999").is_empty());
        } else {
            let expected: Vec<(String, String)> = [
                ("Mercedes-Benz", "Mercedes misfire"),
                ("Smart", "Smart misfire"),
                ("Maybach", "Maybach misfire"),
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
            assert_eq!(mercedes_dtc_lookup(&db, "P0300"), expected);
            assert_eq!(mercedes_dtc_lookup(&db, " p0300 "), expected);
            assert!(mercedes_dtc_lookup(&db, "P9999").is_empty());
        }

        // A mapped non-Mercedes manufacturer is never returned for this chain.
        let bmw_only = Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap();
        assert!(mercedes_dtc_lookup(&bmw_only, "P0300").is_empty());

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Mercedes-Benz", "{}").unwrap();
        assert!(mercedes_dtc_lookup(&empty, "P0300").is_empty());

        // Local flexible DTC dirs merge under the canonical Mercedes entry.
        for brand in brands {
            assert_eq!(
                crate::automotive9::brand_manufacturers(brand),
                vec!["Mercedes"],
                "unexpected mapping for {brand}"
            );
        }
    }

    #[test]
    fn real_data_mercedes_smoke() {
        // Cargo runs unit tests with the crate directory as cwd, so resolve
        // the workspace-root `data/` both ways; CI without data skips.
        let data_dir = if Path::new("data/ddt4all/projects.json").is_file() {
            PathBuf::from("data")
        } else if Path::new("../../data/ddt4all/projects.json").is_file() {
            PathBuf::from("../../data")
        } else {
            eprintln!("skipping real_data_mercedes_smoke: data/ddt4all/projects.json not present");
            return;
        };
        let ddt4all_root = data_dir.join("ddt4all").to_string_lossy().into_owned();
        let cache = data_dir
            .join("ddt4all/.oem-index.cache.json")
            .to_string_lossy()
            .into_owned();
        let catalog =
            OemCatalog::load(&ddt4all_root, Some(&cache)).expect("load ddt4all catalog");
        eprintln!(
            "catalog: cache_hit={} manifest_present={} manifest_entries={} ecus={} projects_total={}",
            catalog.cache_hit,
            catalog.manifest_present,
            catalog.manifest_entries,
            catalog.ecus.len(),
            catalog.projects_total
        );

        let real_projects: Vec<&crate::oem::OemProject> = catalog
            .real_projects()
            .into_iter()
            .filter(|p| p.group == OemGroup::Mercedes)
            .collect();
        assert_eq!(real_projects.len(), 6);
        let linked_projects = real_projects
            .iter()
            .filter(|p| !p.ecu_files.is_empty())
            .count();
        assert_eq!(linked_projects, 6);
        let mut union: BTreeSet<String> = BTreeSet::new();
        for project in &real_projects {
            eprintln!(
                "real project: {} code={} name={} can={} doip={} linked_files={}",
                project.key,
                project.code,
                project.name,
                project.can,
                project.doip,
                project.ecu_files.len()
            );
            for file in &project.ecu_files {
                union.insert(file.clone());
            }
        }
        assert_eq!(union.len(), 724, "distinct linked ECU files across 6 projects");

        // Every real Mercedes/Daimler project code is in the static catalog
        // exactly once, and every static code exists in the real catalog.
        let mut static_codes = BTreeSet::new();
        for model in MERCEDES_MODELS {
            for code in model.project_codes {
                assert!(static_codes.insert((*code).to_string()), "duplicate {code}");
            }
        }
        let real_codes: BTreeSet<String> = real_projects
            .iter()
            .map(|p| p.code.to_ascii_uppercase())
            .collect();
        assert_eq!(static_codes, real_codes);
        for code in &static_codes {
            assert!(catalog.project_by_code(code).is_some(), "catalog missing {code}");
        }

        // Coverage of the code-owning models against real data.
        let expected_files: [(&str, usize, usize, usize); 5] = [
            ("mercedes-benz-a-class", 16, 1, 143),
            ("mercedes-benz-c-class", 4, 1, 143),
            ("mercedes-benz-citan", 548, 2, 277),
            ("smart-453", 28, 1, 143),
            ("mercedes-benz-x60b-andrew", 141, 1, 144),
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
            assert!(coverage.linked_files > 0, "{model_id} has no linked files");
        }
        // Models without a local ddt4all project are known gaps (empty code
        // list, zero linked files).
        for model in MERCEDES_MODELS {
            if model.project_codes.is_empty() {
                let coverage = model_coverage(&catalog, model);
                assert_eq!(coverage.linked_projects, 0);
                assert_eq!(coverage.linked_files, 0);
                assert_eq!(coverage.can_slots, 0);
                assert_eq!(coverage.doip_slots, 0);
                assert!(coverage.missing_codes.is_empty());
            }
        }

        // Simulator verification of the linked models with probe cap 48.
        let mut verified_ok = 0usize;
        for model in MERCEDES_MODELS {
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
        assert_eq!(tier_a_verifications.len(), 11);
        let tier_a_linked: Vec<&ModelVerification> = tier_a_verifications
            .iter()
            .filter(|v| v.linked_files > 0)
            .collect();
        assert_eq!(tier_a_linked.len(), 4);
        let tier_a_ok = tier_a_verifications.iter().filter(|v| v.ok).count();
        eprintln!(
            "tier_a: total={} linked={} verified={}",
            tier_a_verifications.len(),
            tier_a_linked.len(),
            tier_a_ok
        );

        let report = mercedes_report_json(&catalog, 48, None);
        eprintln!(
            "report: models_total={} tier_a_total={} tier_b_total={} linked_models={} verified_models={}",
            report.get("models_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_a_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_b_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("linked_models").and_then(Json::as_u32).unwrap_or(0),
            report.get("verified_models").and_then(Json::as_u32).unwrap_or(0)
        );
        assert_eq!(report.get("models_total").and_then(Json::as_u32), Some(22));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_u32), Some(11));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_u32), Some(11));
        assert_eq!(report.get("linked_models").and_then(Json::as_u32), Some(5));
        assert_eq!(
            report.get("verified_models").and_then(Json::as_u32),
            Some(verified_ok as u32)
        );

        let mercedes_dir = data_dir.join("mercedes");
        if mercedes_dir.is_dir() {
            let sources =
                scan_mercedes_dir(&mercedes_dir.to_string_lossy()).expect("scan data/mercedes");
            assert_eq!(sources.dbc_files, 1);
            assert!(sources.dbc_messages > 0);
            assert!(sources.dbc_signals > 0);
            assert_eq!(sources.caruspex_files, 3);
            assert_eq!(sources.obdb_repos, 48);
            assert!(sources.obdb_commands > 0);
            assert!(sources.obdb_signals > 0);
            assert_eq!(sources.dtc_files, 4);
            // Local data may grow with extra reference downloads (WP8/…).
            assert!(sources.other_files >= 165);
            eprintln!("sources: {}", json::stringify(&sources.to_json()));
            let report_with = mercedes_report_json(&catalog, 48, Some(&sources));
            assert_eq!(report_with.get("sources"), Some(&sources.to_json()));
        }
    }
}
