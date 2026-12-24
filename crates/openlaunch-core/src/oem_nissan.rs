//! Nissan / Infiniti / Datsun OEM depth module (WP4 brand #10).
//!
//! Provides a descriptive model-family catalog for Nissan, Infiniti and
//! Datsun (PLAN.md §10.3 priority #10), model coverage joined against a
//! loaded ddt4all [`OemCatalog`], simulator-based verification of the locally
//! linked ECU definition files (`ImportedTransport` + `UdsClient`: one live
//! `0x22` read response and one `0x31` routine response per verified model), a
//! deterministic JSON report, a scanner for the local-only external source
//! corpus under `data/nissan/` and a forward-compatible Automotive-9 DTC
//! lookup helper.
//!
//! The catalog contains metadata only (id, brand, model, years, platform,
//! project codes, tier); no CAN ids, DIDs, DTCs, routines or seed-key tables
//! are invented here. Every probe is read at runtime from local ddt4all ECU
//! JSON files. The static catalog owns all 22 Nissan/Infiniti/Datsun-related
//! local ddt4all project codes exactly once: 20 projects classified in the
//! `nissan` OEM group plus two Renault-group alliance projects that name
//! Nissan in their project title (`U60` Renault Alaskan Nissan, `X1322`
//! Renault Compact EV for Nissan). Project codes without a confirming model
//! identity stay in grounded Tier B entries (`nissan-ddt4all-<code>` /
//! project-name entries); models without a local ddt4all project keep an
//! empty `project_codes` list and are reported as gaps.
//!
//! The external sources scanned by [`scan_nissan_dir`] live in local
//! `data/nissan/` (gitignored): opendbc DBCs, Caruspex CSV exports, OBDb
//! signalsets, community Consult reference notes and DTC JSON dictionaries.
//! DTC lookup delegates to the existing Automotive-9 dictionaries through
//! [`nissan_dtc_lookup`] (`Auto9Db::lookup_named`), iterating the brand ids
//! `nissan`, `infiniti` and `datsun` via `automotive9::brand_manufacturers`
//! (all three map to the `Nissan` manufacturer dictionary in
//! `data/automotive9/Nissan.json`, 3,409 codes).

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
/// required), B = niche / EV / regional / uncertain-codename families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NissanTier {
    A,
    B,
}

impl NissanTier {
    /// `"A"` or `"B"` (JSON representation).
    pub fn as_str(self) -> &'static str {
        match self {
            NissanTier::A => "A",
            NissanTier::B => "B",
        }
    }
}

/// One Nissan / Infiniti / Datsun model family and the local ddt4all project
/// codes it owns (metadata only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NissanModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub project_codes: &'static [&'static str],
    pub tier: NissanTier,
}

/// All Nissan / Infiniti / Datsun model families: 15 Tier A entries
/// (PLAN §10.3 target families, with Qashqai and X-Trail split per
/// generation) followed by 32 Tier B entries (EVs, sports/niche, regional,
/// Infiniti, Datsun and the uncertain ddt4all project codes).
///
/// Brands use the canonical ids `nissan`, `infiniti`, `datsun`; ids are
/// unique lowercase-kebab and prefixed with the brand. All 22 real local
/// Nissan/Infiniti/Datsun-related ddt4all project codes (`ALMERA`, `J32V`,
/// `L21B`, `LZ2A`, `MARCH`, `P13C`, `P32`, `P33A`, `P33B`, `P42Q`, `P42R`,
/// `PRIMERA`, `PY1B`, `PZ1A`, `PZ1C`, `U60`, `X02E`, `X1322`, `X13A`, `X21B`,
/// `X60A`, `XNN`) appear in exactly one entry each. Families without a local
/// ddt4all project keep an empty `project_codes` slice. Platform and year
/// strings are descriptive only and grounded in PLAN §10.3 / public model
/// designations; unknown years stay `"Bilinmiyor"`.
pub static NISSAN_MODELS: &[NissanModel] = &[
    // Nissan — Tier A
    NissanModel {
        id: "nissan-qashqai-j10",
        brand: "nissan",
        model: "Qashqai (J10)",
        years: "2007-2013",
        platform: "J10",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-qashqai-j11",
        brand: "nissan",
        model: "Qashqai (J11)",
        years: "2013-2021",
        platform: "J11",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-qashqai-j12",
        brand: "nissan",
        model: "Qashqai (J12)",
        years: "2021-2025",
        platform: "J12",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-juke-f15-f16",
        brand: "nissan",
        model: "Juke (F15/F16)",
        years: "2010-2025",
        platform: "F15 / F16",
        project_codes: &["X13A"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-x-trail-t31",
        brand: "nissan",
        model: "X-Trail (T31)",
        years: "2007-2013",
        platform: "T31",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-x-trail-t32",
        brand: "nissan",
        model: "X-Trail (T32)",
        years: "2013-2022",
        platform: "T32",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-x-trail-t33",
        brand: "nissan",
        model: "X-Trail (T33)",
        years: "2022-2025",
        platform: "T33",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-micra-k12-k14",
        brand: "nissan",
        model: "Micra / March (K12/K13/K14)",
        years: "2003-2023",
        platform: "K12 / K13 / K14",
        project_codes: &["MARCH", "X02E"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-note",
        brand: "nissan",
        model: "Note (E11/E12)",
        years: "2006-2021",
        platform: "E11 / E12",
        project_codes: &["L21B", "X21B"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-leaf-ze0-ze1",
        brand: "nissan",
        model: "Leaf (ZE0/ZE1)",
        years: "2010-2024",
        platform: "ZE0 / ZE1",
        project_codes: &["PZ1A"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-navara-d40-d23",
        brand: "nissan",
        model: "Navara / NP300 (D40/D23)",
        years: "2005-2023",
        platform: "D40 / D23",
        project_codes: &["X60A"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-almera",
        brand: "nissan",
        model: "Almera",
        years: "2000-2018",
        platform: "N16 / N17 / G11",
        project_codes: &["ALMERA"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-primera",
        brand: "nissan",
        model: "Primera",
        years: "1996-2008",
        platform: "P11 / P12",
        project_codes: &["PRIMERA"],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-pulsar-tiida",
        brand: "nissan",
        model: "Pulsar / Tiida",
        years: "2004-2018",
        platform: "C11 / C13",
        project_codes: &[],
        tier: NissanTier::A,
    },
    NissanModel {
        id: "nissan-pathfinder-terrano",
        brand: "nissan",
        model: "Pathfinder / Terrano",
        years: "2005-2022",
        platform: "R51 / R52 / D10",
        project_codes: &[],
        tier: NissanTier::A,
    },
    // Nissan — Tier B (ddt4all projects grounded in project names)
    NissanModel {
        id: "nissan-ddt4all-j32v",
        brand: "nissan",
        model: "Nissan J32V",
        years: "Bilinmiyor",
        platform: "J32V",
        project_codes: &["J32V"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-new-ev-sweet400",
        brand: "nissan",
        model: "Nissan New EV (SWEET400)",
        years: "Bilinmiyor",
        platform: "SWEET400",
        project_codes: &["LZ2A"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-captur-ii-p13c",
        brand: "nissan",
        model: "Nissan Captur II",
        years: "Bilinmiyor",
        platform: "P13C",
        project_codes: &["P13C"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-p32",
        brand: "nissan",
        model: "Nissan P32",
        years: "Bilinmiyor",
        platform: "P32",
        project_codes: &["P32"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-p33a",
        brand: "nissan",
        model: "Nissan P33A",
        years: "Bilinmiyor",
        platform: "P33A",
        project_codes: &["P33A"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-p33b",
        brand: "nissan",
        model: "Nissan P33B",
        years: "Bilinmiyor",
        platform: "P33B",
        project_codes: &["P33B"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-p42q",
        brand: "nissan",
        model: "Nissan P42Q",
        years: "Bilinmiyor",
        platform: "P42Q",
        project_codes: &["P42Q"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-p42r",
        brand: "nissan",
        model: "Nissan P42R",
        years: "Bilinmiyor",
        platform: "P42R",
        project_codes: &["P42R"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-py1b",
        brand: "nissan",
        model: "Nissan PY1B",
        years: "Bilinmiyor",
        platform: "PY1B",
        project_codes: &["PY1B"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ddt4all-pz1c",
        brand: "nissan",
        model: "Nissan PZ1C",
        years: "Bilinmiyor",
        platform: "PZ1C",
        project_codes: &["PZ1C"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-renault-alaskan",
        brand: "nissan",
        model: "Renault Alaskan (Nissan)",
        years: "Bilinmiyor",
        platform: "U60",
        project_codes: &["U60"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-renault-compact-ev-x1322",
        brand: "nissan",
        model: "Renault Compact EV for Nissan",
        years: "Bilinmiyor",
        platform: "X1322",
        project_codes: &["X1322"],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-pb1d",
        brand: "nissan",
        model: "Nissan PB1D",
        years: "Bilinmiyor",
        platform: "XNN",
        project_codes: &["XNN"],
        tier: NissanTier::B,
    },
    // Nissan — Tier B (EV / sports / niche, no local ddt4all project)
    NissanModel {
        id: "nissan-gt-r",
        brand: "nissan",
        model: "GT-R (R35)",
        years: "2007-2025",
        platform: "R35",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-370z",
        brand: "nissan",
        model: "370Z",
        years: "2009-2020",
        platform: "Z34",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-murano",
        brand: "nissan",
        model: "Murano",
        years: "2008-2024",
        platform: "Z51 / Z52",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-patrol",
        brand: "nissan",
        model: "Patrol",
        years: "2010-2025",
        platform: "Y62",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-kicks",
        brand: "nissan",
        model: "Kicks",
        years: "2016-2025",
        platform: "P15 / D15",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-ariya",
        brand: "nissan",
        model: "Ariya",
        years: "2022-2025",
        platform: "CMF-EV",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-townstar",
        brand: "nissan",
        model: "Townstar",
        years: "2022-2025",
        platform: "XFK",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-sakura",
        brand: "nissan",
        model: "Sakura",
        years: "2022-2025",
        platform: "Kei EV",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "nissan-teana",
        brand: "nissan",
        model: "Teana",
        years: "2008-2018",
        platform: "J32 / L33",
        project_codes: &[],
        tier: NissanTier::B,
    },
    // Infiniti — Tier B
    NissanModel {
        id: "infiniti-q30",
        brand: "infiniti",
        model: "Q30",
        years: "2015-2019",
        platform: "Q30",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-q50",
        brand: "infiniti",
        model: "Q50",
        years: "2013-2024",
        platform: "V37",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-qx30",
        brand: "infiniti",
        model: "QX30",
        years: "2016-2019",
        platform: "QX30",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-qx50",
        brand: "infiniti",
        model: "QX50",
        years: "2013-2025",
        platform: "J50 / J55",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-qx60",
        brand: "infiniti",
        model: "QX60",
        years: "2013-2025",
        platform: "L50",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-qx55",
        brand: "infiniti",
        model: "QX55",
        years: "2022-2025",
        platform: "J55",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "infiniti-qx80",
        brand: "infiniti",
        model: "QX80",
        years: "2022-2025",
        platform: "Z62",
        project_codes: &[],
        tier: NissanTier::B,
    },
    // Datsun — Tier B
    NissanModel {
        id: "datsun-on-do",
        brand: "datsun",
        model: "on-DO",
        years: "2014-2020",
        platform: "on-DO",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "datsun-go",
        brand: "datsun",
        model: "GO",
        years: "2014-2020",
        platform: "GO",
        project_codes: &[],
        tier: NissanTier::B,
    },
    NissanModel {
        id: "datsun-mi-do",
        brand: "datsun",
        model: "mi-DO",
        years: "2014-2020",
        platform: "mi-DO",
        project_codes: &[],
        tier: NissanTier::B,
    },
];

/// Tier A models in catalog order.
pub fn tier_a_models() -> Vec<&'static NissanModel> {
    NISSAN_MODELS
        .iter()
        .filter(|model| model.tier == NissanTier::A)
        .collect()
}

/// Tier B models in catalog order.
pub fn tier_b_models() -> Vec<&'static NissanModel> {
    NISSAN_MODELS
        .iter()
        .filter(|model| model.tier == NissanTier::B)
        .collect()
}

/// Models belonging to `brand` (case-insensitive, trimmed), catalog order.
pub fn models_by_brand(brand: &str) -> Vec<&'static NissanModel> {
    let wanted = brand.trim();
    if wanted.is_empty() {
        return Vec::new();
    }
    NISSAN_MODELS
        .iter()
        .filter(|model| model.brand.eq_ignore_ascii_case(wanted))
        .collect()
}

/// Lookup by model id (case-insensitive, trimmed).
pub fn model_by_id(id: &str) -> Option<&'static NissanModel> {
    let wanted = id.trim();
    if wanted.is_empty() {
        return None;
    }
    NISSAN_MODELS
        .iter()
        .find(|model| model.id.eq_ignore_ascii_case(wanted))
}

/// Resolve an exact model id or exact ddt4all project code (case-insensitive,
/// trimmed).
pub fn model_for_query(query: &str) -> Option<&'static NissanModel> {
    let wanted = query.trim();
    if wanted.is_empty() {
        return None;
    }
    model_by_id(wanted).or_else(|| {
        NISSAN_MODELS.iter().find(|model| {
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
pub struct NissanCoverage {
    pub model_id: String,
    pub brand: String,
    pub model: String,
    pub years: String,
    pub platform: String,
    pub tier: NissanTier,
    pub project_codes: Vec<String>,
    pub linked_projects: usize,
    pub linked_files: usize,
    pub can_slots: usize,
    pub doip_slots: usize,
    pub missing_codes: Vec<String>,
}

impl NissanCoverage {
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
pub fn model_coverage(catalog: &OemCatalog, model: &NissanModel) -> NissanCoverage {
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
    NissanCoverage {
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
    pub tier: NissanTier,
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

/// True when every received field of `request` itself can be synthesized by
/// the shared `ImportedTransport` without hitting its large non-ASCII field
/// shift overflow (`synth_field` builds raw values in a `u64`; fields longer
/// than 8 bytes that are not marked `bytesascii` panic in the simulator).
/// Such requests are skipped as a probe target instead of crashing the
/// report; the limitation is documented in `docs/gaps_nissan.md`.
fn request_fields_sim_safe(db: &EcuDatabase, request: &EcuRequestDef) -> bool {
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

fn routine_key(request: &EcuRequestDef) -> Option<u16> {
    if request.sent_bytes.len() >= 4 && request.sent_bytes[0] == 0x31 {
        Some(u16::from_be_bytes([
            request.sent_bytes[2],
            request.sent_bytes[3],
        ]))
    } else {
        None
    }
}

/// Live `0x22` reads are resolved by the simulator as the first request with
/// the same DID, so both the chosen request and that resolved request must be
/// safe to synthesize.
fn live_request_sim_safe(db: &EcuDatabase, request: &EcuRequestDef) -> bool {
    if !request_fields_sim_safe(db, request) {
        return false;
    }
    match request.read_did() {
        Some(did) => db
            .requests
            .iter()
            .find(|candidate| candidate.read_did() == Some(did))
            .is_some_and(|resolved| request_fields_sim_safe(db, resolved)),
        None => false,
    }
}

/// RoutineControl requests are resolved by the simulator as the first
/// request sharing the routine id (`sent_bytes[2..4]`). Two requests may
/// share an id with different received fields (e.g. a `_Status` variant and
/// the base request); check both the selected request and the first request
/// with that id so a safe-looking alias cannot route into an unsafe field.
fn routine_request_sim_safe(
    db: &EcuDatabase,
    request: &EcuRequestDef,
    routine_id: Option<u16>,
) -> bool {
    if !request_fields_sim_safe(db, request) {
        return false;
    }
    match routine_id {
        Some(rid) => db
            .requests
            .iter()
            .find(|candidate| routine_key(candidate) == Some(rid) && candidate.sent_bytes[0] == 0x31)
            .is_some_and(|resolved| request_fields_sim_safe(db, resolved)),
        None => true,
    }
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
    model: &NissanModel,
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
                if live_request_sim_safe(&db, request) {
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
            let routine_choice = service_requests
                .iter()
                .find(|entry| {
                    entry.routine_id.is_some()
                        && routine_request_sim_safe(&db, entry.request, entry.routine_id)
                })
                .or_else(|| {
                    service_requests.iter().find(|entry| {
                        routine_request_sim_safe(&db, entry.request, entry.routine_id)
                    })
                });
            if let Some(choice) = routine_choice {
                let request = choice.request;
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

/// Aggregated counts for a local Nissan / Infiniti / Datsun source tree.
#[derive(Clone, Debug, PartialEq)]
pub struct NissanSources {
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

impl NissanSources {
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

/// Recursively scan `dir` and aggregate Nissan / Infiniti / Datsun source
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
pub fn scan_nissan_dir(dir: &str) -> Result<NissanSources> {
    let root = Path::new(dir);
    let mut out = NissanSources {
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

fn scan_dir_recursive(dir: &Path, out: &mut NissanSources) -> Result<()> {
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

fn scan_file(path: &Path, out: &mut NissanSources) {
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

/// Deterministic JSON report for the Nissan / Infiniti / Datsun catalog:
/// coverage joined against `catalog`, simulator verification for every model
/// (probing at most `max_probe_files.max(1)` linked files per model), brand
/// aggregates and optional external source counts.
///
/// Top-level keys: `models_total`, `tier_a_total`, `tier_b_total`,
/// `linked_models` (coverage `linked_files > 0`), `verified_models`
/// (verification `ok`), `brands` (`[{brand, models, tier_a, tier_b, linked,
/// verified}]`, first-appearance order: `nissan`, `infiniti`, `datsun`),
/// `models` (coverage fields plus `verification`, catalog order) and `sources`
/// when `sources` is `Some`.
pub fn nissan_report_json(
    catalog: &OemCatalog,
    max_probe_files: usize,
    sources: Option<&NissanSources>,
) -> Json {
    let total = NISSAN_MODELS.len();
    let tier_a_total = tier_a_models().len();
    let tier_b_total = total - tier_a_total;

    let mut brand_names: Vec<&'static str> = Vec::new();
    for model in NISSAN_MODELS {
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

    for model in NISSAN_MODELS {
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
            if model.tier == NissanTier::A {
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

/// Look up a Nissan / Infiniti / Datsun DTC through the `nissan`, `infiniti`
/// and `datsun` brand chains (`automotive9::brand_manufacturers` →
/// `Auto9Db::lookup_named`).
///
/// Returns unique `(manufacturer, description)` pairs in brand/manufacturer
/// order (deduped by pair), empty when the code is unknown or only present for
/// other manufacturers. Today all three brand ids map to the Automotive-9
/// `Nissan` dictionary (`data/automotive9/Nissan.json`, 3,409 codes), so the
/// first brand yields the result and the other two are deduped.
pub fn nissan_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)> {
    const BRANDS: [&str; 3] = ["nissan", "infiniti", "datsun"];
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
        "[ALMERA] - Nissan Almera": {
          "code": "ALMERA",
          "addressing": {
            "02": ["Injection", "Engine management"],
            "83": ["UCH", "Body control"]
          },
          "snat": {"02": "7E0", "83": "720"},
          "dnat": {"02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[X60A] - Nissan Navarra": {
          "code": "X60A",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[PZ1A] - Nissan Leaf": {
          "code": "PZ1A",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0", "03": "7E1"},
          "dnat": {"02": "7E8", "03": "7E9"},
          "snat_ext": {}, "dnat_ext": {},
          "DoIP": {"Injection": 119}
        },
        "[X13A] - Nissan Juke": {
          "code": "X13A",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[P13C] - Nissan Captur II": {
          "code": "P13C",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {},
          "DoIP": {"Injection": 119}
        },
        "[P33B] - Nissan P33B": {
          "code": "P33B",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        }
      }
    }"#;

    const ALMERA_EMS: &str = r#"{
      "endian": "Big",
      "ecuname": "EMS_ALMERA",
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

    const ROUTINE_ONLY: &str = r#"{
      "endian": "Big",
      "ecuname": "ROUTINE_ONLY_ECU",
      "obd": {"protocol": "CAN", "send_id": "7E1", "recv_id": "7E9"},
      "requests": [
        {"name": "CalibrateSensor", "sentbytes": "31 01 02 02",
         "receivebyte_dataitems": {"CalStatus": {"firstbyte": 5}}}
      ],
      "data": {
        "CalStatus": {"bitscount": 8, "bytescount": 1}
      }
    }"#;

    const LEAF_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "LBC_LEAF",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
      "requests": [
        {"name": "ReadBatteryVoltage", "sentbytes": "22 20 02",
         "receivebyte_dataitems": {"PackVoltage": {"firstbyte": 4}}},
        {"name": "BatteryReset", "sentbytes": "31 01 02 03",
         "receivebyte_dataitems": {"ResetStatus": {"firstbyte": 5}}}
      ],
      "data": {
        "PackVoltage": {"bitscount": 16, "bytescount": 2, "scaled": true,
                        "step": 1, "offset": 0, "divideby": 10, "unit": "V"},
        "ResetStatus": {"bitscount": 8, "bytescount": 1}
      }
    }"#;

    const EMPTY_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "EMPTY_ALMERA",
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
                "openlaunch-oem-nissan-{tag}-{}-{nanos}",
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
            "openlaunch-nissan-{}-{tag}",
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
                "ALMERA" => "[\"almera\"]",
                "X60A" => "[\"x60a\"]",
                "PZ1A" => "[\"pz1a\"]",
                "X13A" => "[\"x13a\"]",
                "P33B" => "[\"p33b\"]",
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
        assert_eq!(NISSAN_MODELS.len(), 47);
        let tier_a = tier_a_models();
        let tier_b = tier_b_models();
        assert_eq!(tier_a.len(), 15);
        assert_eq!(tier_b.len(), 32);
        assert!(tier_a.len() >= 10, "PLAN §10.3 requires at least 10 Tier A families");
        assert!(NISSAN_MODELS.len() >= 25);

        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        let mut brands = BTreeSet::new();
        for model in NISSAN_MODELS {
            assert!(
                ids.insert(model.id.to_ascii_lowercase()),
                "duplicate id {}",
                model.id
            );
            assert!(
                matches!(model.brand, "nissan" | "infiniti" | "datsun"),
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
            vec!["datsun", "infiniti", "nissan"]
        );
        assert_eq!(
            codes,
            [
                "ALMERA", "J32V", "L21B", "LZ2A", "MARCH", "P13C", "P32", "P33A", "P33B",
                "P42Q", "P42R", "PRIMERA", "PY1B", "PZ1A", "PZ1C", "U60", "X02E", "X1322",
                "X13A", "X21B", "X60A", "XNN"
            ]
            .into_iter()
            .map(String::from)
            .collect::<BTreeSet<_>>(),
            "all 22 real Nissan/Infiniti/Datsun-related ddt4all codes covered exactly once"
        );
        assert!(tier_a_models().iter().all(|m| m.tier == NissanTier::A));
        assert!(tier_b_models().iter().all(|m| m.tier == NissanTier::B));
        assert!(NISSAN_MODELS
            .iter()
            .filter(|m| m.brand == "infiniti" || m.brand == "datsun")
            .all(|m| m.tier == NissanTier::B));

        // Grounded ddt4all code → model mapping.
        assert_eq!(model_for_query("X13A").unwrap().id, "nissan-juke-f15-f16");
        assert_eq!(model_for_query("MARCH").unwrap().id, "nissan-micra-k12-k14");
        assert_eq!(model_for_query("x02e").unwrap().id, "nissan-micra-k12-k14");
        assert_eq!(model_for_query("L21B").unwrap().id, "nissan-note");
        assert_eq!(model_for_query("X21B").unwrap().id, "nissan-note");
        assert_eq!(model_for_query("PZ1A").unwrap().id, "nissan-leaf-ze0-ze1");
        assert_eq!(model_for_query("X60A").unwrap().id, "nissan-navara-d40-d23");
        assert_eq!(model_for_query("ALMERA").unwrap().id, "nissan-almera");
        assert_eq!(model_for_query("PRIMERA").unwrap().id, "nissan-primera");
        let xnn = model_for_query("XNN").unwrap();
        assert_eq!(xnn.id, "nissan-pb1d");
        assert_eq!(xnn.tier, NissanTier::B);
        let u60 = model_for_query("U60").unwrap();
        assert_eq!(u60.id, "nissan-renault-alaskan");
        assert_eq!(u60.brand, "nissan");
        assert_eq!(model_for_query("X1322").unwrap().id, "nissan-renault-compact-ev-x1322");
        assert_eq!(model_for_query("P32").unwrap().id, "nissan-ddt4all-p32");
        assert_eq!(model_for_query("J32V").unwrap().id, "nissan-ddt4all-j32v");

        // Families without a local ddt4all project carry an empty code list.
        for id in [
            "nissan-qashqai-j10",
            "nissan-qashqai-j11",
            "nissan-qashqai-j12",
            "nissan-x-trail-t31",
            "nissan-x-trail-t32",
            "nissan-x-trail-t33",
            "nissan-pulsar-tiida",
            "nissan-pathfinder-terrano",
            "nissan-ariya",
            "infiniti-q50",
            "datsun-on-do",
        ] {
            assert!(
                model_by_id(id).unwrap().project_codes.is_empty(),
                "{id} should have no local ddt4all project code"
            );
        }
    }

    #[test]
    fn lookup_helpers_and_tier_filters() {
        assert_eq!(
            model_by_id("nissan-qashqai-j11").unwrap().platform,
            "J11"
        );
        assert_eq!(
            model_by_id("NISSAN-LEAF-ZE0-ZE1").unwrap().id,
            "nissan-leaf-ze0-ze1"
        );
        assert!(model_by_id("  ").is_none());
        assert!(model_by_id("nope").is_none());

        assert_eq!(model_for_query("PZ1A").unwrap().id, "nissan-leaf-ze0-ze1");
        assert_eq!(model_for_query("  x60a ").unwrap().brand, "nissan");
        assert_eq!(model_for_query("P13C").unwrap().id, "nissan-captur-ii-p13c");
        assert_eq!(model_for_query("LZ2A").unwrap().id, "nissan-new-ev-sweet400");
        assert_eq!(model_for_query("P33A").unwrap().id, "nissan-ddt4all-p33a");
        assert_eq!(model_for_query("P42R").unwrap().id, "nissan-ddt4all-p42r");
        assert_eq!(model_for_query("PY1B").unwrap().id, "nissan-ddt4all-py1b");
        assert_eq!(model_for_query("PZ1C").unwrap().id, "nissan-ddt4all-pz1c");
        assert_eq!(model_for_query("nissan-gt-r").unwrap().model, "GT-R (R35)");
        assert!(model_for_query("").is_none());
        assert!(model_for_query("nope").is_none());

        assert_eq!(models_by_brand("nissan").len(), 37);
        assert_eq!(models_by_brand("NISSAN").len(), 37);
        assert_eq!(models_by_brand("infiniti").len(), 7);
        assert_eq!(models_by_brand("datsun").len(), 3);
        assert!(models_by_brand("").is_empty());
        assert!(models_by_brand("nope").is_empty());
        assert!(models_by_brand("infiniti")
            .iter()
            .all(|m| m.brand == "infiniti"));

        let a = tier_a_models();
        let b = tier_b_models();
        assert_eq!(a.len() + b.len(), NISSAN_MODELS.len());
        assert_eq!(a.iter().filter(|m| m.brand == "nissan").count(), 15);
        assert_eq!(b.iter().filter(|m| m.brand == "nissan").count(), 22);
        assert_eq!(b.iter().filter(|m| m.brand == "infiniti").count(), 7);
        assert_eq!(b.iter().filter(|m| m.brand == "datsun").count(), 3);
    }

    #[test]
    fn synthetic_coverage_verification_and_report() {
        let (root, catalog) = fixture(
            "main",
            &[
                ("ALMERA_EMS.json", ALMERA_EMS),
                ("X60A_A_LIVE.json", LIVE_ONLY),
                ("X60A_B_ROUTINE.json", ROUTINE_ONLY),
                ("X13A_ONLY.json", LIVE_ONLY),
                ("PZ1A_LEAF.json", LEAF_ECU),
            ],
        );

        // Almera: ALMERA present + linked, canonical live 0x22 + routine 0x31.
        let almera = model_by_id("nissan-almera").unwrap();
        let coverage = model_coverage(&catalog, almera);
        assert_eq!(coverage.model_id, "nissan-almera");
        assert_eq!(coverage.brand, "nissan");
        assert_eq!(coverage.tier, NissanTier::A);
        assert_eq!(coverage.project_codes, vec!["ALMERA"]);
        assert_eq!(coverage.linked_projects, 1);
        assert_eq!(coverage.linked_files, 1);
        assert_eq!(coverage.can_slots, 2);
        assert_eq!(coverage.doip_slots, 0);
        assert!(coverage.missing_codes.is_empty());
        let cov_text = json::stringify(&coverage.to_json());
        assert!(!cov_text.contains("missing_codes"), "{cov_text}");
        assert!(cov_text.contains("\"tier\":\"A\""), "{cov_text}");
        assert!(cov_text.contains("\"linked_files\":1"), "{cov_text}");

        // Navara: X60A links two files (live-only + routine-only) and verifies
        // across both; routine uses declared send id 7E1.
        let navara = model_by_id("nissan-navara-d40-d23").unwrap();
        let cov_nav = model_coverage(&catalog, navara);
        assert_eq!(cov_nav.linked_projects, 1);
        assert_eq!(cov_nav.linked_files, 2);
        assert_eq!(cov_nav.can_slots, 1);
        let ver_nav = verify_model(&catalog, navara, 8);
        assert!(ver_nav.ok, "{:?}", ver_nav.error);
        assert_eq!(ver_nav.linked_files, 2);
        assert_eq!(ver_nav.probes, 2);
        assert_eq!(ver_nav.live.as_ref().unwrap().file, "X60A_A_LIVE.json");
        assert_eq!(ver_nav.live.as_ref().unwrap().did, Some(0x2001));
        assert_eq!(ver_nav.routine.as_ref().unwrap().file, "X60A_B_ROUTINE.json");
        assert_eq!(ver_nav.routine.as_ref().unwrap().request_name, "CalibrateSensor");
        assert_eq!(ver_nav.routine.as_ref().unwrap().routine_id, Some(0x0202));

        // Leaf: PZ1A carries 2 CAN slots + 1 DoIP slot; DID 0x2002 / routine
        // 0x0203 come from the synthetic ECU JSON.
        let leaf = model_by_id("nissan-leaf-ze0-ze1").unwrap();
        let cov_leaf = model_coverage(&catalog, leaf);
        assert_eq!(cov_leaf.linked_projects, 1);
        assert_eq!(cov_leaf.linked_files, 1);
        assert_eq!(cov_leaf.can_slots, 2);
        assert_eq!(cov_leaf.doip_slots, 1);
        assert!(cov_leaf.missing_codes.is_empty());
        let ver_leaf = verify_model(&catalog, leaf, 8);
        assert!(ver_leaf.ok, "{:?}", ver_leaf.error);
        assert_eq!(ver_leaf.live.as_ref().unwrap().did, Some(0x2002));
        assert_eq!(ver_leaf.live.as_ref().unwrap().request_name, "ReadBatteryVoltage");
        assert_eq!(ver_leaf.routine.as_ref().unwrap().routine_id, Some(0x0203));
        assert_eq!(ver_leaf.routine.as_ref().unwrap().ecu_name, "LBC_LEAF");

        // Juke: X13A live-only file → live accepted, routine error reported.
        let juke = model_by_id("nissan-juke-f15-f16").unwrap();
        let ver_juke = verify_model(&catalog, juke, 8);
        assert!(!ver_juke.ok);
        assert_eq!(ver_juke.linked_files, 1);
        assert_eq!(ver_juke.probes, 1);
        assert!(ver_juke.live.is_some());
        assert!(ver_juke.routine.is_none());
        let err = ver_juke.error.as_deref().unwrap_or("");
        assert!(err.contains("no routine 0x31"), "{err}");
        assert!(err.contains("1 probed file(s) of 1 linked"), "{err}");

        // Micra owns MARCH + X02E, both absent from the fixture.
        let micra = model_by_id("nissan-micra-k12-k14").unwrap();
        let cov_micra = model_coverage(&catalog, micra);
        assert_eq!(cov_micra.linked_projects, 0);
        assert_eq!(cov_micra.linked_files, 0);
        assert_eq!(cov_micra.can_slots, 0);
        assert_eq!(cov_micra.missing_codes, vec!["MARCH", "X02E"]);
        let micra_text = json::stringify(&cov_micra.to_json());
        assert!(
            micra_text.contains("\"missing_codes\":[\"MARCH\",\"X02E\"]"),
            "{micra_text}"
        );

        // Captur II: project P13C exists (CAN + DoIP slots) but has no files.
        let captur = model_by_id("nissan-captur-ii-p13c").unwrap();
        let cov_cap = model_coverage(&catalog, captur);
        assert_eq!(cov_cap.tier, NissanTier::B);
        assert_eq!(cov_cap.linked_projects, 0);
        assert_eq!(cov_cap.linked_files, 0);
        assert_eq!(cov_cap.can_slots, 1);
        assert_eq!(cov_cap.doip_slots, 1);
        assert!(cov_cap.missing_codes.is_empty());
        let ver_cap = verify_model(&catalog, captur, 4);
        assert!(!ver_cap.ok);
        assert_eq!(ver_cap.linked_files, 0);
        assert_eq!(ver_cap.probes, 0);
        assert!(ver_cap.live.is_none());
        assert!(ver_cap.routine.is_none());
        assert_eq!(ver_cap.error.as_deref(), Some("no linked ECU files for model"));

        // P33A: absent from projects.json → missing code.
        let p33a = model_for_query("P33A").unwrap();
        let cov_p33a = model_coverage(&catalog, p33a);
        assert_eq!(cov_p33a.tier, NissanTier::B);
        assert_eq!(cov_p33a.missing_codes, vec!["P33A"]);
        assert_eq!(cov_p33a.linked_files, 0);

        // A no-code Tier A model has zero coverage and no missing codes.
        let qashqai = model_by_id("nissan-qashqai-j12").unwrap();
        let cov_qq = model_coverage(&catalog, qashqai);
        assert_eq!(cov_qq.linked_projects, 0);
        assert_eq!(cov_qq.linked_files, 0);
        assert!(cov_qq.missing_codes.is_empty());
        assert_eq!(cov_qq.can_slots, 0);
        assert_eq!(cov_qq.doip_slots, 0);

        // Almera verification JSON: DID/routine hex strings and booleans.
        let verification = verify_model(&catalog, almera, 8);
        assert_eq!(verification.linked_files, 1);
        assert_eq!(verification.probes, 1);
        assert!(verification.ok, "{:?}", verification.error);
        assert!(verification.error.is_none());
        let live = verification.live.as_ref().unwrap();
        assert_eq!(live.file, "ALMERA_EMS.json");
        assert_eq!(live.ecu_name, "EMS_ALMERA");
        assert_eq!(live.request_name, "ReadEngineSpeed");
        assert_eq!(live.did, Some(0x2001));
        assert_eq!(live.routine_id, None);
        assert!(live.items >= 1);
        assert!(live.response_len >= 5);
        let routine = verification.routine.as_ref().unwrap();
        assert_eq!(routine.file, "ALMERA_EMS.json");
        assert_eq!(routine.ecu_name, "EMS_ALMERA");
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
        let zero_cap = verify_model(&catalog, almera, 0);
        assert!(zero_cap.ok);
        assert_eq!(zero_cap.probes, 1);

        // verify_tier_a: 15 results in Tier A order, 3 verified in fixture.
        let all = verify_tier_a(&catalog, 8);
        assert_eq!(all.len(), 15);
        for (ver, model) in all.iter().zip(tier_a_models()) {
            assert_eq!(ver.model_id, model.id);
            assert_eq!(ver.tier, NissanTier::A);
        }
        let ok_ids: Vec<&str> = all
            .iter()
            .filter(|v| v.ok)
            .map(|v| v.model_id.as_str())
            .collect();
        assert_eq!(
            ok_ids,
            vec![
                "nissan-leaf-ze0-ze1",
                "nissan-navara-d40-d23",
                "nissan-almera"
            ]
        );
        assert!(all.iter().filter(|v| !v.ok).all(|v| v.error.is_some()));

        // Combined JSON report: deterministic, brand order and counts.
        let report = nissan_report_json(&catalog, 8, None);
        assert!(report.get("sources").is_none());
        assert_eq!(report.get("models_total").and_then(Json::as_f64), Some(47.0));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_f64), Some(15.0));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_f64), Some(32.0));
        assert_eq!(report.get("linked_models").and_then(Json::as_f64), Some(4.0));
        assert_eq!(report.get("verified_models").and_then(Json::as_f64), Some(3.0));
        let models = report.get("models").and_then(Json::as_array).unwrap();
        assert_eq!(models.len(), 47);
        for (entry, model) in models.iter().zip(NISSAN_MODELS) {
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
        assert_eq!(brand_names, vec!["nissan", "infiniti", "datsun"]);
        let nissan = &brands[0];
        assert_eq!(nissan.get("models").and_then(Json::as_f64), Some(37.0));
        assert_eq!(nissan.get("tier_a").and_then(Json::as_f64), Some(15.0));
        assert_eq!(nissan.get("tier_b").and_then(Json::as_f64), Some(22.0));
        assert_eq!(nissan.get("linked").and_then(Json::as_f64), Some(4.0));
        assert_eq!(nissan.get("verified").and_then(Json::as_f64), Some(3.0));
        let inf = &brands[1];
        assert_eq!(inf.get("models").and_then(Json::as_f64), Some(7.0));
        assert_eq!(inf.get("tier_a").and_then(Json::as_f64), Some(0.0));
        assert_eq!(inf.get("tier_b").and_then(Json::as_f64), Some(7.0));
        assert_eq!(inf.get("linked").and_then(Json::as_f64), Some(0.0));
        assert_eq!(inf.get("verified").and_then(Json::as_f64), Some(0.0));
        let datsun = &brands[2];
        assert_eq!(datsun.get("models").and_then(Json::as_f64), Some(3.0));
        assert_eq!(datsun.get("tier_a").and_then(Json::as_f64), Some(0.0));
        assert_eq!(datsun.get("tier_b").and_then(Json::as_f64), Some(3.0));
        assert_eq!(datsun.get("linked").and_then(Json::as_f64), Some(0.0));
        assert_eq!(datsun.get("verified").and_then(Json::as_f64), Some(0.0));

        let report_text = json::stringify(&report);
        assert_eq!(report_text, json::stringify(&nissan_report_json(&catalog, 8, None)));
        assert!(report_text.contains("\"linked_models\":4"), "{report_text}");
        assert!(report_text.contains("\"verified_models\":3"), "{report_text}");

        // Optional sources field is carried verbatim in the report.
        let sources = NissanSources {
            root: "data/nissan".to_string(),
            dbc_files: 4,
            dbc_messages: 50,
            dbc_signals: 400,
            caruspex_files: 5,
            obdb_repos: 45,
            obdb_commands: 100,
            obdb_signals: 900,
            dtc_files: 7,
            other_files: 20,
        };
        let with_sources = nissan_report_json(&catalog, 8, Some(&sources));
        assert_eq!(with_sources.get("sources"), Some(&sources.to_json()));
        assert_eq!(
            json::stringify(&with_sources),
            json::stringify(&nissan_report_json(&catalog, 8, Some(&sources)))
        );
        assert!(json::stringify(&with_sources).contains(
            "\"sources\":{\"root\":\"data/nissan\",\"dbc_files\":4,\"dbc_messages\":50,\"dbc_signals\":400,\"caruspex_files\":5,\"obdb_repos\":45,\"obdb_commands\":100,\"obdb_signals\":900,\"dtc_files\":7,\"other_files\":20}"
        ));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_cap_and_partial_failure() {
        // Alphabetically ALMERA_00_EMPTY.json comes before ALMERA_EMS.json.
        let (root, catalog) = fixture(
            "cap",
            &[
                ("ALMERA_00_EMPTY.json", EMPTY_ECU),
                ("ALMERA_EMS.json", ALMERA_EMS),
            ],
        );
        let almera = model_by_id("nissan-almera").unwrap();
        let coverage = model_coverage(&catalog, almera);
        assert_eq!(coverage.linked_files, 2);

        // Cap 1 probes only the empty first file → failure with partial error.
        let capped = verify_model(&catalog, almera, 1);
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
        let full = verify_model(&catalog, almera, 2);
        assert_eq!(full.probes, 2);
        assert!(full.ok, "{:?}", full.error);
        assert_eq!(full.live.as_ref().unwrap().file, "ALMERA_EMS.json");
        assert_eq!(full.routine.as_ref().unwrap().file, "ALMERA_EMS.json");

        // Routine-only file → routine accepted, live error reported.
        let (root2, catalog2) =
            fixture("routineonly", &[("P33B_ROUTINE.json", ROUTINE_ONLY)]);
        let p33b = model_by_id("nissan-ddt4all-p33b").unwrap();
        let partial = verify_model(&catalog2, p33b, 4);
        assert!(!partial.ok);
        assert_eq!(partial.probes, 1);
        assert!(partial.live.is_none());
        assert!(partial.routine.is_some());
        assert_eq!(partial.routine.as_ref().unwrap().routine_id, Some(0x0202));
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
          "ecuname": "UNSAFE_ALMERA",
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
        let (root, catalog) = fixture("unsafeonly", &[("ALMERA_UNSAFE.json", UNSAFE)]);
        let almera = model_by_id("nissan-almera").unwrap();
        let ver = verify_model(&catalog, almera, 4);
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
                ("ALMERA_00_UNSAFE.json", UNSAFE),
                ("ALMERA_EMS.json", ALMERA_EMS),
            ],
        );
        let ver2 = verify_model(&catalog2, almera, 4);
        assert!(ver2.ok, "{:?}", ver2.error);
        assert_eq!(ver2.probes, 2);
        assert_eq!(ver2.live.as_ref().unwrap().file, "ALMERA_EMS.json");
        assert_eq!(ver2.routine.as_ref().unwrap().file, "ALMERA_EMS.json");

        // Duplicate routine id: the first request with rid 0x0303 has a
        // 12-byte non-ASCII received field; a later "_Status" alias with the
        // same rid only receives a safe 1-byte field. The simulator resolves
        // by rid to the first request, so the alias must be skipped as unsafe
        // too (no panic).
        const DUP_ROUTINE: &str = r#"{
          "endian": "Big",
          "ecuname": "DUP_ALMERA",
          "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
          "requests": [
            {"name": "RoutineBase", "sentbytes": "31 01 03 03",
             "receivebyte_dataitems": {"BigRoutine": {"firstbyte": 5}}},
            {"name": "RoutineAlias_Status", "sentbytes": "31 03 03 03",
             "receivebyte_dataitems": {"Status": {"firstbyte": 5}}}
          ],
          "data": {
            "BigRoutine": {"bitscount": 96, "bytescount": 12},
            "Status": {"bitscount": 8, "bytescount": 1}
          }
        }"#;
        let (root3, catalog3) = fixture("duprid", &[("ALMERA_DUP.json", DUP_ROUTINE)]);
        let ver3 = verify_model(&catalog3, almera, 4);
        assert!(!ver3.ok);
        assert_eq!(ver3.probes, 1);
        assert!(ver3.live.is_none());
        assert!(ver3.routine.is_none());
        assert!(ver3
            .error
            .as_deref()
            .unwrap_or("")
            .contains("no live 0x22 or routine 0x31"));

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
        let _ = std::fs::remove_dir_all(&root3);
    }

    #[test]
    fn scan_nissan_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files() {
        let tree = TempTree::new("scan");
        // DBC: one valid lowercase, one valid uppercase extension, one
        // malformed (counted as file, no messages/signals).
        tree.write("opendbc/fixture.dbc", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/upper.DBC", DBC_FIXTURE.as_bytes());
        tree.write("opendbc/broken.dbc", b"BO_ notanid Broken: 8 ECU\n");
        tree.write("opendbc/LICENSE", b"MIT");
        // Caruspex files at any depth under a `caruspex` directory.
        tree.write("caruspex/data/ecus/nissan.csv", b"family,kind,request\n");
        tree.write("caruspex/data/pids/nissan-leaf-ze0-aze0.csv", b"pid,name\n");
        // OBDb repos: two valid signalsets and one malformed default.json
        // (counted as a repo, adds no commands/signals).
        tree.write(
            "obdb/Nissan-Leaf/signalsets/v3/default.json",
            OBDB_FIXTURE.as_bytes(),
        );
        tree.write("obdb/Nissan-Leaf/generations.yaml", b"generations: []\n");
        tree.write("obdb/Nissan-Leaf/README.md", b"notes");
        tree.write("obdb/Nissan-Leaf/LICENSE", b"CC-BY-SA-4.0");
        tree.write(
            "obdb/Nissan-Juke/signalsets/v3/default.json",
            OBDB_SMALL.as_bytes(),
        );
        tree.write(
            "obdb/Nissan-Juke/signalsets/v3/extra.json",
            b"{}",
        );
        tree.write("obdb/Broken/signalsets/v3/default.json", b"{not json");
        // DTC JSON files under a `dtc` component; non-JSON stays other.
        tree.write("dtc/kierandrewett/nissan.json", br#"{"P0300":"Misfire"}"#);
        tree.write("dtc/parhipov/nissan-dtc.json", br#"{"codes":{}}"#);
        tree.write("dtc/parhipov/LICENSE", b"MIT");
        // Remaining files.
        tree.write("community/shindan/README.en.md", b"notes");
        tree.write("README.md", b"notes");

        let root = tree.str_path();
        let sources = scan_nissan_dir(&root).unwrap();
        assert_eq!(
            sources,
            NissanSources {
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
        let empty_sources = scan_nissan_dir(&empty.str_path()).unwrap();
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
        match scan_nissan_dir(&missing.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for missing dir, got {other:?}"),
        }
        let file_path = tree.path().join("README.md");
        match scan_nissan_dir(&file_path.to_string_lossy()) {
            Err(Error::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected Error::Io for file path, got {other:?}"),
        }
    }

    #[test]
    fn nissan_dtc_lookup_maps_brands_dedupes_and_ignores_other_manufacturers() {
        // `nissan`, `infiniti` and `datsun` all map to the Automotive-9
        // `Nissan` manufacturer; dedupe must keep one pair.
        assert_eq!(crate::automotive9::brand_manufacturers("nissan"), vec!["Nissan"]);
        assert_eq!(crate::automotive9::brand_manufacturers("infiniti"), vec!["Nissan"]);
        assert_eq!(crate::automotive9::brand_manufacturers("datsun"), vec!["Nissan"]);

        let mut db =
            Auto9Db::parse_json("Nissan", r#"{"B1200":"Climate Control Pushbutton Circuit Failure","P0301":"Cylinder 1 misfire"}"#).unwrap();
        db.merge(&Auto9Db::parse_json("BMW", r#"{"B1200":"BMW artifact"}"#).unwrap());
        db.merge(&Auto9Db::parse_json("Honda", r#"{"P0301":"Honda misfire"}"#).unwrap());

        let expected = vec![(
            "Nissan".to_string(),
            "Climate Control Pushbutton Circuit Failure".to_string(),
        )];
        assert_eq!(nissan_dtc_lookup(&db, "B1200"), expected);
        assert_eq!(nissan_dtc_lookup(&db, " b1200 "), expected);
        assert_eq!(
            nissan_dtc_lookup(&db, "p0301"),
            vec![("Nissan".to_string(), "Cylinder 1 misfire".to_string())]
        );
        assert!(nissan_dtc_lookup(&db, "P9999").is_empty());

        // A non-Nissan manufacturer is never returned for this brand chain.
        let bmw_only = Auto9Db::parse_json("BMW", r#"{"P0300":"BMW misfire"}"#).unwrap();
        assert!(nissan_dtc_lookup(&bmw_only, "P0300").is_empty());

        // Unrelated brand ids have their own canonical mappings (not Nissan).
        assert_eq!(crate::automotive9::brand_manufacturers("renault"), vec!["Renault"]);
        assert_eq!(crate::automotive9::brand_manufacturers("mercedes"), vec!["Mercedes"]);

        // Empty database returns empty for any code.
        let empty = Auto9Db::parse_json("Nissan", "{}").unwrap();
        assert!(nissan_dtc_lookup(&empty, "P0300").is_empty());
    }

    #[test]
    fn real_data_nissan_smoke() {
        // Cargo runs unit tests with the crate directory as cwd, so resolve
        // the workspace-root `data/` both ways; CI without data skips.
        let data_dir = if Path::new("data/ddt4all/projects.json").is_file() {
            PathBuf::from("data")
        } else if Path::new("../../data/ddt4all/projects.json").is_file() {
            PathBuf::from("../../data")
        } else {
            eprintln!("skipping real_data_nissan_smoke: data/ddt4all/projects.json not present");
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

        let nissan_projects: Vec<&crate::oem::OemProject> = catalog
            .real_projects()
            .into_iter()
            .filter(|p| p.group == OemGroup::Nissan)
            .collect();
        assert_eq!(nissan_projects.len(), 20, "20 OemGroup::Nissan projects");
        let linked_nissan = nissan_projects
            .iter()
            .filter(|p| !p.ecu_files.is_empty())
            .count();
        assert_eq!(linked_nissan, 20, "20/20 Nissan projects linked");

        // Two extra Renault-group alliance projects name Nissan in their
        // project title and are owned by the static catalog as well.
        for code in ["U60", "X1322"] {
            let project = catalog
                .project_by_code(code)
                .unwrap_or_else(|| panic!("missing alliance project {code}"));
            assert_eq!(project.group, OemGroup::Renault);
            assert!(project.name.to_ascii_lowercase().contains("nissan"), "{}", project.name);
            assert!(
                !project.ecu_files.is_empty(),
                "alliance project {code} should be linked"
            );
        }

        let mut union: BTreeSet<String> = BTreeSet::new();
        for project in &nissan_projects {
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
        eprintln!("distinct linked files across 20 Nissan-group projects: {}", union.len());

        // Every real Nissan/Infiniti/Datsun-related project code is in the
        // static catalog exactly once, and every static code exists in the
        // real catalog (including the two Renault-group alliance codes).
        let mut static_codes = BTreeSet::new();
        for model in NISSAN_MODELS {
            for code in model.project_codes {
                assert!(static_codes.insert((*code).to_string()), "duplicate {code}");
            }
        }
        assert_eq!(static_codes.len(), 22);
        let mut real_codes: BTreeSet<String> = nissan_projects
            .iter()
            .map(|p| p.code.to_ascii_uppercase())
            .collect();
        for code in ["U60", "X1322"] {
            assert!(real_codes.insert(code.to_string()));
        }
        assert_eq!(static_codes, real_codes);
        for code in &static_codes {
            let project = catalog
                .project_by_code(code)
                .unwrap_or_else(|| panic!("catalog missing {code}"));
            assert!(
                !project.ecu_files.is_empty(),
                "project {code} has no linked files"
            );
        }

        // Coverage of code-owning models against real data.
        let mut linked_models = 0usize;
        for model in NISSAN_MODELS {
            let coverage = model_coverage(&catalog, model);
            assert!(
                coverage.missing_codes.is_empty(),
                "{}: missing {:?}",
                model.id,
                coverage.missing_codes
            );
            if coverage.linked_files > 0 {
                linked_models += 1;
                eprintln!(
                    "real coverage: {} tier={} codes={:?} linked_projects={} linked_files={} can={} doip={}",
                    model.id,
                    model.tier.as_str(),
                    coverage.project_codes,
                    coverage.linked_projects,
                    coverage.linked_files,
                    coverage.can_slots,
                    coverage.doip_slots
                );
            } else {
                assert!(
                    model.project_codes.is_empty(),
                    "{} has codes {:?} but no linked files",
                    model.id,
                    model.project_codes
                );
                assert_eq!(coverage.linked_projects, 0);
                assert_eq!(coverage.linked_files, 0);
                assert_eq!(coverage.can_slots, 0);
                assert_eq!(coverage.doip_slots, 0);
            }
        }
        assert_eq!(linked_models, 20, "20 code-owning models linked");
        for model in NISSAN_MODELS {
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
        for model in NISSAN_MODELS {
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
        eprintln!(
            "real verify ok models={} of 20 code-owning models",
            verified_ok
        );
        assert!(verified_ok > 0, "at least one linked model should verify");
        assert_eq!(
            verified_ok, 18,
            "18/20 linked models verify; Primera (3-byte 0x31 templates) and PZ1C (no 0x31) lack routine"
        );

        let tier_a_verifications = verify_tier_a(&catalog, 48);
        assert_eq!(tier_a_verifications.len(), 15);
        let tier_a_linked: Vec<&ModelVerification> = tier_a_verifications
            .iter()
            .filter(|v| v.linked_files > 0)
            .collect();
        assert_eq!(tier_a_linked.len(), 7);
        let tier_a_ok = tier_a_verifications.iter().filter(|v| v.ok).count();
        eprintln!(
            "tier_a: total={} linked={} verified={}",
            tier_a_verifications.len(),
            tier_a_linked.len(),
            tier_a_ok
        );
        assert_eq!(tier_a_ok, 6);

        let report = nissan_report_json(&catalog, 48, None);
        eprintln!(
            "report: models_total={} tier_a_total={} tier_b_total={} linked_models={} verified_models={}",
            report.get("models_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_a_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("tier_b_total").and_then(Json::as_u32).unwrap_or(0),
            report.get("linked_models").and_then(Json::as_u32).unwrap_or(0),
            report.get("verified_models").and_then(Json::as_u32).unwrap_or(0)
        );
        assert_eq!(report.get("models_total").and_then(Json::as_u32), Some(47));
        assert_eq!(report.get("tier_a_total").and_then(Json::as_u32), Some(15));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_u32), Some(32));
        assert_eq!(report.get("linked_models").and_then(Json::as_u32), Some(20));
        assert_eq!(
            report.get("verified_models").and_then(Json::as_u32),
            Some(verified_ok as u32)
        );

        // Automotive-9 `Nissan` dictionary real lookup (if data present).
        let auto9_file = data_dir.join("automotive9/Nissan.json");
        if auto9_file.is_file() {
            let auto9 = Auto9Db::parse_file(&auto9_file.to_string_lossy())
                .expect("parse data/automotive9/Nissan.json");
            let hits = nissan_dtc_lookup(&auto9, "B1200");
            eprintln!(
                "auto9: entries={} lookup B1200={:?}",
                auto9.len(),
                hits
            );
            assert!(!hits.is_empty(), "real Nissan B1200 lookup should be non-empty");
            assert_eq!(hits[0].0, "Nissan");
            assert!(nissan_dtc_lookup(&auto9, "ZZZZZ999").is_empty());
        }

        let nissan_dir = data_dir.join("nissan");
        if nissan_dir.is_dir() {
            let sources =
                scan_nissan_dir(&nissan_dir.to_string_lossy()).expect("scan data/nissan");
            assert!(sources.dbc_files >= 4);
            assert!(sources.dbc_messages > 0);
            assert!(sources.dbc_signals > 0);
            assert!(sources.caruspex_files >= 5);
            assert!(sources.obdb_repos >= 45);
            assert!(sources.obdb_commands > 0);
            assert!(sources.obdb_signals > 0);
            assert!(sources.dtc_files >= 7);
            // Local data may grow with extra reference downloads (WP8/…).
            assert!(sources.other_files >= 139);
            eprintln!("sources: {}", json::stringify(&sources.to_json()));
            let report_with = nissan_report_json(&catalog, 48, Some(&sources));
            assert_eq!(report_with.get("sources"), Some(&sources.to_json()));
        }
    }
}
