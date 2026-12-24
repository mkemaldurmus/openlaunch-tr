//! Renault / Dacia OEM depth module (WP4 brand #1).
//!
//! Provides the static Tier A / Tier B model catalog for all 149 Renault
//! Group + Dacia ddt4all projects (23 Tier A families, 55 Tier B families,
//! 78 model entries, every project code covered exactly once), model
//! coverage joined against [`OemCatalog`] metadata, and simulator-based
//! verification (`ImportedTransport` + `UdsClient`): one live `0x22` read
//! response and one `0x31` routine response per Tier A model. It also parses
//! the local CanZE CSV exports (`_Ecus.csv`, `_Fields.csv`, `_Frames.csv`,
//! `*_Dtcs.csv`) and looks up CanZE DTCs.
//!
//! Years for Tier A come from PLAN.md §10.6; Tier B years stay `"Bilinmiyor"`
//! unless the plan states them (`X1316` R5 EV 2024+). No CAN ids, DIDs, DTCs
//! or routines are invented here: every probe is read from local ddt4all
//! ECU JSON files at runtime.

use crate::ddt4all_ecu::{
    run_service_request, EcuDatabase, EcuRequestDef, ImportedRun, ImportedTransport, ServiceAction,
};
use crate::json::Json;
use crate::obdb::ObdbFile;
use crate::oem::OemCatalog;
use crate::transport::{Error, Result, SafetyMode};
use crate::uds::UdsClient;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Tier A = Türkiye'de yaygın/öncelikli modeller; Tier B = niş, yeni EV,
/// bölgesel (Çin/LATAM/Hindistan) veya kod adı belirsiz projeler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    A,
    B,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::A => "A",
            Tier::B => "B",
        }
    }
}

/// One Renault / Dacia model family and the ddt4all project codes it owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenaultModel {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub years: &'static str,
    pub platform: &'static str,
    pub project_codes: &'static [&'static str],
    pub tier: Tier,
}

/// All Renault Group + Dacia models: 23 Tier A entries first, then 55 Tier B
/// entries covering the remaining project codes (149 codes total).
pub static RENAULT_MODELS: &[RenaultModel] = &[
    RenaultModel { id: "renault-clio-ii", brand: "renault", model: "Clio II", years: "1998-2012", platform: "X65", project_codes: &["X65"], tier: Tier::A },
    RenaultModel { id: "renault-clio-iii", brand: "renault", model: "Clio III", years: "2005-2014", platform: "X85", project_codes: &["X85"], tier: Tier::A },
    RenaultModel { id: "renault-clio-iv", brand: "renault", model: "Clio IV", years: "2012-2019", platform: "X98", project_codes: &["X98", "X98PH2"], tier: Tier::A },
    RenaultModel { id: "renault-clio-v", brand: "renault", model: "Clio V", years: "2019-2025", platform: "XJA", project_codes: &["XJA", "XJAPH2"], tier: Tier::A },
    RenaultModel { id: "renault-megane-ii", brand: "renault", model: "Megane II", years: "2002-2009", platform: "X84", project_codes: &["X84", "X84PH2", "X84ABSONLY", "X84BUGABS"], tier: Tier::A },
    RenaultModel { id: "renault-megane-iii", brand: "renault", model: "Megane III", years: "2008-2016", platform: "X95", project_codes: &["X95", "X95PH2"], tier: Tier::A },
    RenaultModel { id: "renault-megane-iv", brand: "renault", model: "Megane IV", years: "2016-2024", platform: "XFB/XFF", project_codes: &["XFB", "XFBPH2", "XFF", "XFFPH2"], tier: Tier::A },
    RenaultModel { id: "renault-fluence", brand: "renault", model: "Fluence", years: "2009-2016", platform: "X38/XFJ", project_codes: &["X38", "XFJ"], tier: Tier::A },
    RenaultModel { id: "renault-symbol-taliant", brand: "renault", model: "Symbol / Taliant", years: "2008-2025", platform: "X35/XJF", project_codes: &["X35", "XJF"], tier: Tier::A },
    RenaultModel { id: "renault-captur", brand: "renault", model: "Captur I/II", years: "2013-2025", platform: "X87/XJB", project_codes: &["X87", "X87PH2", "XJB", "XJBPH2"], tier: Tier::A },
    RenaultModel { id: "renault-kadjar", brand: "renault", model: "Kadjar", years: "2015-2022", platform: "HFE", project_codes: &["HFE", "HFEPH2"], tier: Tier::A },
    RenaultModel { id: "renault-austral", brand: "renault", model: "Austral", years: "2022-2025", platform: "XHN", project_codes: &["XHN", "XHNPH2"], tier: Tier::A },
    RenaultModel { id: "renault-talisman", brand: "renault", model: "Talisman", years: "2015-2022", platform: "XFD", project_codes: &["XFD", "XFDPH2"], tier: Tier::A },
    RenaultModel { id: "renault-kangoo", brand: "renault", model: "Kangoo II/III", years: "2008-2025", platform: "X61/XFK", project_codes: &["X61", "X61PH2", "XFK"], tier: Tier::A },
    RenaultModel { id: "renault-master", brand: "renault", model: "Master II-IV", years: "1998-2025", platform: "X70/X62/XDD/XDE", project_codes: &["X70", "X70PH3", "X62", "X62PH2", "XDD", "XDE"], tier: Tier::A },
    RenaultModel { id: "renault-trafic", brand: "renault", model: "Trafic II-III", years: "2001-2025", platform: "X83/X82", project_codes: &["X83", "X83PH2", "X83PH3", "X82", "X82PH2", "X82PH3"], tier: Tier::A },
    RenaultModel { id: "renault-zoe", brand: "renault", model: "Zoe", years: "2012-2024", platform: "X10", project_codes: &["X10", "X10PH2"], tier: Tier::A },
    RenaultModel { id: "dacia-duster-i", brand: "dacia", model: "Duster I", years: "2010-2017", platform: "X79", project_codes: &["X79"], tier: Tier::A },
    RenaultModel { id: "dacia-duster-ii", brand: "dacia", model: "Duster II", years: "2018-2024", platform: "X1310", project_codes: &["X1310"], tier: Tier::A },
    RenaultModel { id: "dacia-duster-iii", brand: "dacia", model: "Duster III", years: "2024-2025", platform: "XJD", project_codes: &["XJD"], tier: Tier::A },
    RenaultModel { id: "dacia-sandero-logan", brand: "dacia", model: "Sandero / Logan I-III", years: "2004-2025", platform: "X90/X52/XJI", project_codes: &["X90", "X52", "XJI"], tier: Tier::A },
    RenaultModel { id: "dacia-lodgy", brand: "dacia", model: "Lodgy", years: "2012-2022", platform: "X92", project_codes: &["X92"], tier: Tier::A },
    RenaultModel { id: "dacia-dokker", brand: "dacia", model: "Dokker", years: "2012-2021", platform: "X67", project_codes: &["X67"], tier: Tier::A },
    RenaultModel { id: "alpine-a110", brand: "renault", model: "Alpine A110", years: "Bilinmiyor", platform: "AS1/XEF", project_codes: &["AS1", "XEF"], tier: Tier::B },
    RenaultModel { id: "alpine-ev", brand: "renault", model: "Alpine EV (DZ110 / ECHO)", years: "Bilinmiyor", platform: "DZ110/X1316A", project_codes: &["DZ110", "X1316A"], tier: Tier::B },
    RenaultModel { id: "mobilize-twizy-ii", brand: "renault", model: "Twizy II EZ1 (Mobilize)", years: "Bilinmiyor", platform: "XR210", project_codes: &["XR210"], tier: Tier::B },
    RenaultModel { id: "renault-c-ev", brand: "renault", model: "C-EV B1/H1/L1", years: "Bilinmiyor", platform: "RM2B1/RM2H1/RM2L1", project_codes: &["RM2B1", "RM2H1", "RM2L1"], tier: Tier::B },
    RenaultModel { id: "renault-r5-ev", brand: "renault", model: "R5 (EV)", years: "2024-2025", platform: "X1316", project_codes: &["X1316"], tier: Tier::B },
    RenaultModel { id: "renault-4ever", brand: "renault", model: "4Ever (EV)", years: "Bilinmiyor", platform: "X1317", project_codes: &["X1317"], tier: Tier::B },
    RenaultModel { id: "renault-new-clio", brand: "renault", model: "New Clio", years: "Bilinmiyor", platform: "X1318", project_codes: &["X1318"], tier: Tier::B },
    RenaultModel { id: "renault-compact-ev", brand: "renault", model: "Compact EV for Nissan", years: "Bilinmiyor", platform: "X1322", project_codes: &["X1322"], tier: Tier::B },
    RenaultModel { id: "renault-kaptur-iii", brand: "renault", model: "Kaptur III / Duster III India", years: "Bilinmiyor", platform: "X1324", project_codes: &["X1324"], tier: Tier::B },
    RenaultModel { id: "renault-twingo-iv", brand: "renault", model: "Twingo IV", years: "Bilinmiyor", platform: "X1325/X1326", project_codes: &["X1325", "X1326"], tier: Tier::B },
    RenaultModel { id: "renault-flexevan", brand: "renault", model: "FlexEVan Sweet500", years: "Bilinmiyor", platform: "X8310/X8311", project_codes: &["X8310", "X8311"], tier: Tier::B },
    RenaultModel { id: "renault-megane-e-tech", brand: "renault", model: "Megane E-Tech (EV)", years: "Bilinmiyor", platform: "XCB", project_codes: &["XCB", "XCBPH2"], tier: Tier::B },
    RenaultModel { id: "renault-new-ev", brand: "renault", model: "New EV Sweet400 / China", years: "Bilinmiyor", platform: "XCC/XCD", project_codes: &["XCC", "XCD"], tier: Tier::B },
    RenaultModel { id: "renault-kwid-ev", brand: "renault", model: "Kwid (EV) Sweet400", years: "Bilinmiyor", platform: "XBG", project_codes: &["XBG", "XBGPH2"], tier: Tier::B },
    RenaultModel { id: "renault-kwid", brand: "renault", model: "Kwid / Kwid BR", years: "Bilinmiyor", platform: "XBA/XBB", project_codes: &["XBA", "XBB"], tier: Tier::B },
    RenaultModel { id: "renault-triber-kiger", brand: "renault", model: "Triber / Kiger India", years: "Bilinmiyor", platform: "XBC", project_codes: &["XBC", "XBCPH2"], tier: Tier::B },
    RenaultModel { id: "renault-master-china-latam", brand: "renault", model: "Master China / Master IV LATAM", years: "Bilinmiyor", platform: "XDC/XDF", project_codes: &["XDC", "XDF"], tier: Tier::B },
    RenaultModel { id: "renault-r5-turbo-3e", brand: "renault", model: "R5 Turbo 3E", years: "Bilinmiyor", platform: "XP10A", project_codes: &["XP10A"], tier: Tier::B },
    RenaultModel { id: "renault-x-codes", brand: "renault", model: "X89 / x94 / X96 / xFG / C-Hatch / SUV Chine / xJH / Captur", years: "Bilinmiyor", platform: "X89/X94/X96/XFG/XFI/XHC/XJH/XJP", project_codes: &["X89", "X94", "X96", "XFG", "XFI", "XHC", "XJH", "XJP"], tier: Tier::B },
    RenaultModel { id: "renault-captur-china", brand: "renault", model: "Captur Chine", years: "Bilinmiyor", platform: "XJE", project_codes: &["XJE"], tier: Tier::B },
    RenaultModel { id: "renault-dokker-ii", brand: "renault", model: "Dokker II", years: "Bilinmiyor", platform: "XJK", project_codes: &["XJK"], tier: Tier::B },
    RenaultModel { id: "renault-arkana", brand: "renault", model: "Arkana", years: "Bilinmiyor", platform: "XJL", project_codes: &["XJL", "XJLPH2"], tier: Tier::B },
    RenaultModel { id: "renault-koleos-ii", brand: "renault", model: "Koleos II", years: "Bilinmiyor", platform: "XZG", project_codes: &["XZG", "XZGPH2", "XZGPH3"], tier: Tier::B },
    RenaultModel { id: "renault-koleos-ii-china", brand: "renault", model: "Koleos II Chine", years: "Bilinmiyor", platform: "XZJ", project_codes: &["XZJ", "XZJPH2"], tier: Tier::B },
    RenaultModel { id: "renault-kadjar-cn-rus", brand: "renault", model: "Kadjar CN / Rus", years: "Bilinmiyor", platform: "XZH/XZI", project_codes: &["XZH", "XZHPH2", "XZI"], tier: Tier::B },
    RenaultModel { id: "renault-alaskan", brand: "renault", model: "Alaskan", years: "Bilinmiyor", platform: "U60", project_codes: &["U60"], tier: Tier::B },
    RenaultModel { id: "renault-twingo-i", brand: "renault", model: "Twingo I", years: "Bilinmiyor", platform: "X06", project_codes: &["X06"], tier: Tier::B },
    RenaultModel { id: "renault-twingo-iii", brand: "renault", model: "Twingo III", years: "Bilinmiyor", platform: "X07", project_codes: &["X07", "X07PH2"], tier: Tier::B },
    RenaultModel { id: "renault-twizy", brand: "renault", model: "Twizy", years: "Bilinmiyor", platform: "X09", project_codes: &["X09"], tier: Tier::B },
    RenaultModel { id: "renault-mascott", brand: "renault", model: "Mascott", years: "Bilinmiyor", platform: "X24", project_codes: &["X24"], tier: Tier::B },
    RenaultModel { id: "renault-wind", brand: "renault", model: "Wind", years: "Bilinmiyor", platform: "X33", project_codes: &["X33"], tier: Tier::B },
    RenaultModel { id: "renault-latitude", brand: "renault", model: "Latitude", years: "Bilinmiyor", platform: "X43", project_codes: &["X43"], tier: Tier::B },
    RenaultModel { id: "renault-twingo-ii", brand: "renault", model: "Twingo II", years: "Bilinmiyor", platform: "X44", project_codes: &["X44", "X44PH2"], tier: Tier::B },
    RenaultModel { id: "renault-laguna-iii", brand: "renault", model: "Laguna III", years: "Bilinmiyor", platform: "X47/X91", project_codes: &["X47", "X91", "X91PH2", "X91PH3"], tier: Tier::B },
    RenaultModel { id: "renault-safrane", brand: "renault", model: "Safrane", years: "Bilinmiyor", platform: "X54", project_codes: &["X54"], tier: Tier::B },
    RenaultModel { id: "renault-laguna", brand: "renault", model: "Laguna", years: "Bilinmiyor", platform: "X56", project_codes: &["X56"], tier: Tier::B },
    RenaultModel { id: "renault-scenic-i", brand: "renault", model: "Scenic I", years: "Bilinmiyor", platform: "X64", project_codes: &["X64"], tier: Tier::B },
    RenaultModel { id: "renault-avantime", brand: "renault", model: "Avantime", years: "Bilinmiyor", platform: "X66", project_codes: &["X66"], tier: Tier::B },
    RenaultModel { id: "renault-velsatis", brand: "renault", model: "VelSatis", years: "Bilinmiyor", platform: "X73", project_codes: &["X73", "X73PH2"], tier: Tier::B },
    RenaultModel { id: "renault-laguna-ii", brand: "renault", model: "Laguna II", years: "Bilinmiyor", platform: "X74", project_codes: &["X74", "X74PH2"], tier: Tier::B },
    RenaultModel { id: "renault-kangoo-i", brand: "renault", model: "Kangoo I", years: "Bilinmiyor", platform: "X76", project_codes: &["X76"], tier: Tier::B },
    RenaultModel { id: "renault-modus", brand: "renault", model: "Modus", years: "Bilinmiyor", platform: "X77", project_codes: &["X77", "X77PH2"], tier: Tier::B },
    RenaultModel { id: "renault-espace-iv", brand: "renault", model: "Espace IV", years: "Bilinmiyor", platform: "X81", project_codes: &["X81", "X81PH2", "X81PH3", "X81PH4"], tier: Tier::B },
    RenaultModel { id: "renault-scenic-iv", brand: "renault", model: "Scenic IV", years: "Bilinmiyor", platform: "XFA", project_codes: &["XFA", "XFAPH2"], tier: Tier::B },
    RenaultModel { id: "renault-espace-v", brand: "renault", model: "Espace V", years: "Bilinmiyor", platform: "XFC", project_codes: &["XFC", "XFCPH2"], tier: Tier::B },
    RenaultModel { id: "rsm-koleos", brand: "renault", model: "Koleos (RSM)", years: "Bilinmiyor", platform: "H45", project_codes: &["H45"], tier: Tier::B },
    RenaultModel { id: "rsm-kja", brand: "renault", model: "KJA (RSM)", years: "Bilinmiyor", platform: "KJA", project_codes: &["KJA"], tier: Tier::B },
    RenaultModel { id: "dacia-nova", brand: "dacia", model: "Nova", years: "Bilinmiyor", platform: "NOVA", project_codes: &["NOVA"], tier: Tier::B },
    RenaultModel { id: "dacia-kaptur-ii", brand: "dacia", model: "Kaptur II", years: "Bilinmiyor", platform: "X1312", project_codes: &["X1312"], tier: Tier::B },
    RenaultModel { id: "dacia-c-neo", brand: "dacia", model: "C-NEO", years: "Bilinmiyor", platform: "X1320", project_codes: &["X1320"], tier: Tier::B },
    RenaultModel { id: "dacia-logan-sandero-b", brand: "dacia", model: "Logan / Sandero", years: "Bilinmiyor", platform: "X1327", project_codes: &["X1327"], tier: Tier::B },
    RenaultModel { id: "dacia-duster-ph2", brand: "dacia", model: "Duster Ph2", years: "Bilinmiyor", platform: "X79PH2", project_codes: &["X79PH2"], tier: Tier::B },
    RenaultModel { id: "dacia-kaptur-captur", brand: "dacia", model: "Kaptur / Captur", years: "Bilinmiyor", platform: "XHA/XHAPH2", project_codes: &["XHA", "XHAPH2"], tier: Tier::B },
    RenaultModel { id: "dacia-arkana", brand: "dacia", model: "Arkana", years: "Bilinmiyor", platform: "XJC", project_codes: &["XJC"], tier: Tier::B },
    RenaultModel { id: "dacia-bm-lada", brand: "dacia", model: "BM Lada", years: "Bilinmiyor", platform: "XGA", project_codes: &["XGA"], tier: Tier::B },
];

/// Tier A models in catalog order.
pub fn tier_a_models() -> Vec<&'static RenaultModel> {
    RENAULT_MODELS.iter().filter(|m| m.tier == Tier::A).collect()
}

/// Tier B models in catalog order.
pub fn tier_b_models() -> Vec<&'static RenaultModel> {
    RENAULT_MODELS.iter().filter(|m| m.tier == Tier::B).collect()
}

/// All models owning `code` (case-insensitive; at most one in the static catalog).
pub fn models_for_code(code: &str) -> Vec<&'static RenaultModel> {
    let query = code.trim();
    if query.is_empty() {
        return Vec::new();
    }
    RENAULT_MODELS
        .iter()
        .filter(|m| m.project_codes.iter().any(|c| c.eq_ignore_ascii_case(query)))
        .collect()
}

/// Lookup by model id (case-insensitive).
pub fn model_by_id(id: &str) -> Option<&'static RenaultModel> {
    let query = id.trim();
    if query.is_empty() {
        return None;
    }
    RENAULT_MODELS
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(query))
}

/// Resolve an exact model id or exact ddt4all project code (case-insensitive).
pub fn model_for_query(query: &str) -> Option<&'static RenaultModel> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    model_by_id(query).or_else(|| models_for_code(query).into_iter().next())
}

/// Model-level coverage joined from one loaded [`OemCatalog`].
///
/// `linked_projects` counts model project codes that exist in the catalog and
/// have at least one linked ECU file; `missing_codes` lists project codes
/// absent from the catalog entirely (extension field, serialized only when
/// non-empty).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelCoverage {
    pub model_id: String,
    pub brand: String,
    pub model: String,
    pub years: String,
    pub platform: String,
    pub tier: Tier,
    pub project_codes: Vec<String>,
    pub linked_projects: usize,
    pub linked_files: usize,
    pub can_slots: usize,
    pub doip_slots: usize,
    /// Project codes in `project_codes` not found in the loaded catalog.
    pub missing_codes: Vec<String>,
}

impl ModelCoverage {
    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            ("model_id".into(), Json::String(self.model_id.clone())),
            ("brand".into(), Json::String(self.brand.clone())),
            ("model".into(), Json::String(self.model.clone())),
            ("years".into(), Json::String(self.years.clone())),
            ("platform".into(), Json::String(self.platform.clone())),
            ("tier".into(), Json::String(self.tier.as_str().to_string())),
            (
                "project_codes".into(),
                json_strings(&self.project_codes),
            ),
            (
                "linked_projects".into(),
                Json::Number(self.linked_projects as f64),
            ),
            ("linked_files".into(), Json::Number(self.linked_files as f64)),
            ("can_slots".into(), Json::Number(self.can_slots as f64)),
            ("doip_slots".into(), Json::Number(self.doip_slots as f64)),
        ];
        if !self.missing_codes.is_empty() {
            entries.push(("missing_codes".into(), json_strings(&self.missing_codes)));
        }
        Json::Object(entries)
    }
}

fn json_strings(items: &[String]) -> Json {
    Json::Array(items.iter().map(|s| Json::String(s.clone())).collect())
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
    // Defensive: include linked files that are not present in catalog.ecus
    // (should not happen for catalogs built by OemCatalog::load).
    for file in files {
        if seen.insert(file.clone()) {
            out.push(file);
        }
    }
    out
}

/// Join a static model definition against a loaded ddt4all catalog.
pub fn model_coverage(catalog: &OemCatalog, model: &RenaultModel) -> ModelCoverage {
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
    ModelCoverage {
        model_id: model.id.to_string(),
        brand: model.brand.to_string(),
        model: model.model.to_string(),
        years: model.years.to_string(),
        platform: model.platform.to_string(),
        tier: model.tier,
        project_codes: model
            .project_codes
            .iter()
            .map(|c| (*c).to_string())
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
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("file".into(), Json::String(self.file.clone())),
            ("ecu_name".into(), Json::String(self.ecu_name.clone())),
            ("request_name".into(), Json::String(self.request_name.clone())),
            (
                "did".into(),
                match self.did {
                    Some(v) => Json::String(format!("0x{v:04X}")),
                    None => Json::Null,
                },
            ),
            (
                "routine_id".into(),
                match self.routine_id {
                    Some(v) => Json::String(format!("0x{v:04X}")),
                    None => Json::Null,
                },
            ),
            ("items".into(), Json::Number(self.items as f64)),
            (
                "response_len".into(),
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
    pub tier: Tier,
    pub linked_files: usize,
    pub probes: usize,
    pub live: Option<SimCheck>,
    pub routine: Option<SimCheck>,
    pub error: Option<String>,
    pub ok: bool,
}

impl ModelVerification {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("model_id".into(), Json::String(self.model_id.clone())),
            ("brand".into(), Json::String(self.brand.clone())),
            ("model".into(), Json::String(self.model.clone())),
            ("tier".into(), Json::String(self.tier.as_str().to_string())),
            ("linked_files".into(), Json::Number(self.linked_files as f64)),
            ("probes".into(), Json::Number(self.probes as f64)),
            (
                "live".into(),
                match &self.live {
                    Some(c) => c.to_json(),
                    None => Json::Null,
                },
            ),
            (
                "routine".into(),
                match &self.routine {
                    Some(c) => c.to_json(),
                    None => Json::Null,
                },
            ),
            (
                "error".into(),
                match &self.error {
                    Some(e) => Json::String(e.clone()),
                    None => Json::Null,
                },
            ),
            ("ok".into(), Json::Bool(self.ok)),
        ])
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
    run_service_request(&mut client, db, request, request_id, action)
}

/// Verify one model in the imported-ECU simulator: find one live `0x22` read
/// (response starts `0x62`, at least one decoded item) and one `0x31` routine
/// (response starts `0x71`, `Start` action), probing at most
/// `max_probe_files.max(1)` linked files in catalog order and stopping as soon
/// as both are found.
pub fn verify_model(
    catalog: &OemCatalog,
    model: &RenaultModel,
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

        if verification.routine.is_none() {
            let service_requests = db.service_requests();
            let routine_request = service_requests
                .iter()
                .find(|entry| entry.routine_id.is_some())
                .or_else(|| service_requests.first())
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
        verification.error = Some(match (verification.live.is_none(), verification.routine.is_none()) {
            (true, true) => format!("no live 0x22 or routine 0x31 response verified{suffix}"),
            (true, false) => format!("no live 0x22 response verified{suffix}"),
            (false, true) => format!("no routine 0x31 response verified{suffix}"),
            _ => unreachable!(),
        });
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

/// Deterministic combined Tier A report (coverage + verification + Tier B
/// unmatched codes + by-brand counts).
pub fn tier_a_report_json(catalog: &OemCatalog, max_probe_files: usize) -> Json {
    let tier_a = tier_a_models();
    let tier_b = tier_b_models();
    let mut models = Vec::new();
    let mut tier_a_linked = 0usize;
    let mut tier_a_verified = 0usize;
    // (brand, tier_a, tier_b, linked_tier_a, verified_tier_a)
    let mut brand_stats: Vec<(String, usize, usize, usize, usize)> = Vec::new();

    for model in &tier_a {
        let coverage = model_coverage(catalog, model);
        let verification = verify_model(catalog, model, max_probe_files);
        if coverage.linked_files > 0 {
            tier_a_linked += 1;
        }
        if verification.ok {
            tier_a_verified += 1;
        }
        let idx = ensure_brand(&mut brand_stats, model.brand);
        brand_stats[idx].1 += 1;
        if coverage.linked_files > 0 {
            brand_stats[idx].3 += 1;
        }
        if verification.ok {
            brand_stats[idx].4 += 1;
        }
        let mut entries = match coverage.to_json() {
            Json::Object(entries) => entries,
            _ => Vec::new(),
        };
        entries.push(("verification".into(), verification.to_json()));
        models.push(Json::Object(entries));
    }

    for model in &tier_b {
        let idx = ensure_brand(&mut brand_stats, model.brand);
        brand_stats[idx].2 += 1;
    }

    let mut unmatched: BTreeSet<String> = BTreeSet::new();
    for model in &tier_b {
        for code in model.project_codes {
            let linked = catalog
                .project_by_code(code)
                .map(|project| project.ecu_files.len())
                .unwrap_or(0);
            if linked == 0 {
                unmatched.insert((*code).to_string());
            }
        }
    }

    let by_brand = brand_stats
        .into_iter()
        .map(|(brand, ta, tb, linked, verified)| {
            Json::Object(vec![
                ("brand".into(), Json::String(brand)),
                ("tier_a".into(), Json::Number(ta as f64)),
                ("tier_b".into(), Json::Number(tb as f64)),
                ("linked_tier_a".into(), Json::Number(linked as f64)),
                ("verified_tier_a".into(), Json::Number(verified as f64)),
            ])
        })
        .collect();

    Json::Object(vec![
        ("tier_a_total".into(), Json::Number(tier_a.len() as f64)),
        ("tier_a_linked".into(), Json::Number(tier_a_linked as f64)),
        (
            "tier_a_verified".into(),
            Json::Number(tier_a_verified as f64),
        ),
        ("models".into(), Json::Array(models)),
        ("tier_b_total".into(), Json::Number(tier_b.len() as f64)),
        (
            "tier_b_unmatched".into(),
            Json::Array(unmatched.into_iter().map(Json::String).collect()),
        ),
        ("by_brand".into(), Json::Array(by_brand)),
    ])
}

fn ensure_brand(
    stats: &mut Vec<(String, usize, usize, usize, usize)>,
    brand: &str,
) -> usize {
    if let Some(idx) = stats.iter().position(|entry| entry.0 == brand) {
        return idx;
    }
    stats.push((brand.to_string(), 0, 0, 0, 0));
    stats.len() - 1
}

/// One CanZE vehicle directory summary.
#[derive(Clone, Debug, PartialEq)]
pub struct CanzeVehicle {
    pub name: String,
    pub ecus: usize,
    pub fields: usize,
    pub dtcs: usize,
    pub frames: usize,
}

impl CanzeVehicle {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("ecus".into(), Json::Number(self.ecus as f64)),
            ("fields".into(), Json::Number(self.fields as f64)),
            ("dtcs".into(), Json::Number(self.dtcs as f64)),
            ("frames".into(), Json::Number(self.frames as f64)),
        ])
    }
}

/// Summary over a CanZE data directory (one subdirectory per vehicle).
#[derive(Clone, Debug, PartialEq)]
pub struct CanzeSummary {
    pub root: String,
    pub vehicles: Vec<CanzeVehicle>,
    pub total_ecus: usize,
    pub total_fields: usize,
    pub total_dtcs: usize,
}

impl CanzeSummary {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("root".into(), Json::String(self.root.clone())),
            (
                "vehicles".into(),
                Json::Array(self.vehicles.iter().map(CanzeVehicle::to_json).collect()),
            ),
            ("total_ecus".into(), Json::Number(self.total_ecus as f64)),
            ("total_fields".into(), Json::Number(self.total_fields as f64)),
            ("total_dtcs".into(), Json::Number(self.total_dtcs as f64)),
        ])
    }
}

fn read_sorted_subdirs(dir: &Path, label: &str) -> Result<Vec<(String, PathBuf)>> {
    let entries = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read canze dir {label}: {e}")))?;
    let mut dirs = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read canze dir {label}: {e}")))?;
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            dirs.push((name, path));
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(dirs)
}

fn dtc_file_names(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with("_Dtcs.csv") {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// Simple CSV splitter: comma separated, trims fields, supports quoted
/// fields with `""` escapes and commas inside quotes.
fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' && current.trim().is_empty() {
            current.clear();
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    fields.push(current.trim().to_string());
    fields
}

fn is_comment_or_empty(raw: &str) -> bool {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn clean_line(raw: &str) -> &str {
    raw.trim().trim_start_matches('\u{feff}').trim()
}

fn parse_ecus_file(path: &Path) -> usize {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    text.lines()
        .filter(|line| !is_comment_or_empty(line))
        .filter(|line| split_csv_line(clean_line(line)).len() >= 2)
        .count()
}

fn parse_fields_file(path: &Path) -> usize {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    let mut count = 0usize;
    for raw in text.lines() {
        if is_comment_or_empty(raw) {
            continue;
        }
        let fields = split_csv_line(clean_line(raw));
        if fields.len() < 12 {
            continue;
        }
        let name = fields[11].trim();
        if !name.is_empty() {
            count += 1;
        }
    }
    count
}

fn parse_frames_file(path: &Path) -> usize {
    let Ok(text) = fs::read_to_string(path) else {
        return 0;
    };
    text.lines()
        .filter(|line| !is_comment_or_empty(line))
        .count()
}

fn collect_dtc_codes(path: &Path, codes: &mut BTreeSet<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for raw in text.lines() {
        if is_comment_or_empty(raw) {
            continue;
        }
        let line = clean_line(raw);
        let Some((code_part, _description)) = line.split_once(',') else {
            continue;
        };
        let code = code_part.trim().trim_matches('"').trim().to_ascii_uppercase();
        if !code.is_empty() {
            codes.insert(code);
        }
    }
}

/// Parse a CanZE data directory: immediate vehicle subdirectories sorted by
/// name, each counted from `_Ecus.csv`, `_Fields.csv`, `*_Dtcs.csv` and
/// `_Frames.csv`. Missing optional files count as zero; a missing/unreadable
/// root directory is an `Error::Io`.
pub fn parse_canze_dir(dir: &str) -> Result<CanzeSummary> {
    let root = Path::new(dir);
    let subdirs = read_sorted_subdirs(root, dir)?;
    let mut vehicles = Vec::new();
    let mut total_ecus = 0usize;
    let mut total_fields = 0usize;
    let mut total_dtcs = 0usize;
    for (name, vdir) in subdirs {
        let dtc_files = dtc_file_names(&vdir);
        let fields_path = vdir.join("_Fields.csv");
        if !fields_path.is_file() && dtc_files.is_empty() {
            continue;
        }
        let ecus = parse_ecus_file(&vdir.join("_Ecus.csv"));
        let fields = parse_fields_file(&fields_path);
        let mut dtc_codes = BTreeSet::new();
        for dtc_file in &dtc_files {
            collect_dtc_codes(&vdir.join(dtc_file), &mut dtc_codes);
        }
        let dtcs = dtc_codes.len();
        let frames = parse_frames_file(&vdir.join("_Frames.csv"));
        total_ecus += ecus;
        total_fields += fields;
        total_dtcs += dtcs;
        vehicles.push(CanzeVehicle {
            name,
            ecus,
            fields,
            dtcs,
            frames,
        });
    }
    Ok(CanzeSummary {
        root: dir.to_string(),
        vehicles,
        total_ecus,
        total_fields,
        total_dtcs,
    })
}

/// Normalize a CanZE DTC query/code: uppercase trim; strip `0X` or `P`
/// prefix when the remaining 4 characters are hex (`P33E2` -> `33E2`,
/// `0x0A1F` -> `0A1F`); otherwise keep the uppercase text for exact matches
/// (e.g. 6-digit manufacturer codes such as `C10000`).
fn normalize_canze_query(raw: &str) -> String {
    let up = raw.trim().to_ascii_uppercase();
    if up.len() == 4 && up.chars().all(|c| c.is_ascii_hexdigit()) {
        return up;
    }
    for prefix in ["0X", "P"] {
        if let Some(rest) = up.strip_prefix(prefix) {
            if rest.len() == 4 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                return rest.to_string();
            }
        }
    }
    up
}

/// Look up a CanZE DTC code across all vehicle subdirectories (`*_Dtcs.csv`
/// sorted). Returns `(vehicle, csv_file_name, description)` in deterministic
/// order; matches the code column (normalized) or a bracketed description
/// tag such as `[P33E2]...` (full description kept). Missing/unreadable root
/// is an `Error::Io`.
pub fn canze_dtc_lookup(dir: &str, code: &str) -> Result<Vec<(String, String, String)>> {
    let root = Path::new(dir);
    let subdirs = read_sorted_subdirs(root, dir)?;
    let target = normalize_canze_query(code);
    if target.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut seen: BTreeSet<(String, String, String)> = BTreeSet::new();
    for (vehicle, vdir) in subdirs {
        for file_name in dtc_file_names(&vdir) {
            let Ok(text) = fs::read_to_string(vdir.join(&file_name)) else {
                continue;
            };
            for raw in text.lines() {
                if is_comment_or_empty(raw) {
                    continue;
                }
                let line = clean_line(raw);
                let Some((code_part, desc_part)) = line.split_once(',') else {
                    continue;
                };
                let file_code = code_part
                    .trim()
                    .trim_matches('"')
                    .trim()
                    .to_ascii_uppercase();
                if file_code.is_empty() {
                    continue;
                }
                let desc = desc_part.trim().to_string();
                let code_match =
                    file_code == target || normalize_canze_query(&file_code) == target;
                let desc_upper = desc.to_ascii_uppercase();
                let desc_match = desc_upper.contains(&format!("[P{target}]"))
                    || desc_upper.contains(&format!("[{target}]"));
                if code_match || desc_match {
                    let key = (vehicle.clone(), file_name.clone(), desc);
                    if seen.insert(key.clone()) {
                        out.push(key);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// One Renault/Dacia OBDb model repository (`signalsets/v3/default.json` or
/// legacy top-level `default.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenaultObdbRepo {
    pub repo: String,
    /// Repository-relative path of the parsed signalset file.
    pub file: String,
    pub commands: usize,
    pub signals: usize,
    /// Signals convertible to byte-aligned [`crate::signals::SignalDef`]s.
    pub converted: usize,
    /// Mode-`0x22` commands and their unique DIDs (sorted, first-seen).
    pub mode22: usize,
    pub dids: Vec<String>,
}

impl RenaultObdbRepo {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("repo".into(), Json::String(self.repo.clone())),
            ("file".into(), Json::String(self.file.clone())),
            ("commands".into(), Json::Number(self.commands as f64)),
            ("signals".into(), Json::Number(self.signals as f64)),
            ("converted".into(), Json::Number(self.converted as f64)),
            ("mode22".into(), Json::Number(self.mode22 as f64)),
            ("dids".into(), Json::Number(self.dids.len() as f64)),
        ])
    }
}

/// Recursively locate the lexicographically first `default.json` under one
/// OBDb repo directory (deterministic across `signalsets/v3/` nesting).
fn find_repo_default_json(dir: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_file() {
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("default.json"))
                {
                    found.push(path);
                }
            } else if path.is_dir() {
                walk(&path, found);
            }
        }
    }
    walk(dir, &mut found);
    found.sort();
    found.into_iter().next()
}

/// Load the Renault/Dacia OBDb corpus under `root` (expects an `obdb`
/// component directory, or `root` itself when it is named `obdb`). Each
/// immediate subdirectory is one model repo; its sorted first `default.json`
/// is parsed with [`ObdbFile::parse`]. Malformed files yield zero counts but
/// keep the repo entry. Missing `root` is `Error::Io`.
pub fn load_renault_obdb(root: &str) -> Result<Vec<RenaultObdbRepo>> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let obdb_dir = if base.join("obdb").is_dir() {
        base.join("obdb")
    } else if base
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("obdb"))
    {
        base.to_path_buf()
    } else {
        return Err(Error::Io(format!(
            "obdb directory not found under {root}"
        )));
    };
    let entries = fs::read_dir(&obdb_dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", obdb_dir.display())))?;
    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .map(|p| {
            (
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                p,
            )
        })
        .collect();
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (repo, dir) in dirs {
        let Some(default_json) = find_repo_default_json(&dir) else {
            continue;
        };
        let rel = default_json
            .strip_prefix(&dir)
            .unwrap_or(&default_json)
            .to_string_lossy()
            .replace('\\', "/");
        let parsed = fs::read(&default_json)
            .ok()
            .and_then(|bytes| {
                let text = match String::from_utf8(bytes) {
                    Ok(text) => text,
                    Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
                };
                ObdbFile::parse(&text).ok()
            });
        let mut commands = 0usize;
        let mut signals = 0usize;
        let mut converted = 0usize;
        let mut mode22 = 0usize;
        let mut dids: Vec<String> = Vec::new();
        if let Some(file) = parsed {
            commands = file.commands.len();
            for command in &file.commands {
                signals += command.signals.len();
                converted += command.to_signal_defs().len();
                if command.mode == 0x22 {
                    mode22 += 1;
                    if let Some(did) = command.did() {
                        let hex = format!("0x{did:04X}");
                        if !dids.contains(&hex) {
                            dids.push(hex);
                        }
                    }
                }
            }
        }
        out.push(RenaultObdbRepo {
            repo,
            file: rel,
            commands,
            signals,
            converted,
            mode22,
            dids,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddt4all_ecu::EcuDatabase;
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
        "[X52] - Dacia Logan": {
          "code": "X52",
          "addressing": {
            "02": ["Injection", "Engine management"],
            "83": ["UCH", "Body control"]
          },
          "snat": {"02": "7E0", "83": "720"},
          "dnat": {"02": "7E8", "83": "728"},
          "snat_ext": {}, "dnat_ext": {}, "DoIP": {}
        },
        "[X79PH2] - Dacia Duster Ph2": {
          "code": "X79PH2",
          "addressing": {"02": ["Injection", "Engine"]},
          "snat": {"02": "7E0"},
          "dnat": {"02": "7E8"},
          "snat_ext": {}, "dnat_ext": {},
          "DoIP": {"Injection": 119}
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

    const EMPTY_ECU: &str = r#"{
      "endian": "Big",
      "ecuname": "EMPTY_X52",
      "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8"},
      "requests": [],
      "data": {}
    }"#;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "openlaunch-renault-{}-{tag}",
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
                "X52" => "[\"x52\",\"x79ph2\"]",
                "X79" => "[\"x79ph2\"]",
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
        assert_eq!(RENAULT_MODELS.len(), 78);
        assert_eq!(tier_a_models().len(), 23);
        assert_eq!(tier_b_models().len(), 55);
        assert_eq!(tier_b_models().iter().map(|m| m.project_codes.len()).sum::<usize>(), 94);

        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        let mut tier_a_codes = 0usize;
        for model in RENAULT_MODELS {
            assert!(ids.insert(model.id.to_ascii_lowercase()), "duplicate id {}", model.id);
            assert!(!model.model.trim().is_empty(), "empty model name {}", model.id);
            assert!(!model.years.trim().is_empty(), "empty years {}", model.id);
            assert!(!model.platform.trim().is_empty(), "empty platform {}", model.id);
            assert!(matches!(model.brand, "renault" | "dacia"), "bad brand {}", model.brand);
            assert!(!model.project_codes.is_empty(), "no codes for {}", model.id);
            for code in model.project_codes {
                assert!(
                    !code.is_empty()
                        && code
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                    "code must be uppercase alnum: {code} ({})",
                    model.id
                );
                assert!(codes.insert((*code).to_string()), "duplicate project code {code}");
                if model.tier == Tier::A {
                    tier_a_codes += 1;
                }
            }
        }
        assert_eq!(codes.len(), 149, "all real Renault/Dacia project codes covered once");
        assert_eq!(tier_a_codes, 55);
        assert!(tier_a_models().iter().all(|m| m.tier == Tier::A));
        assert!(tier_b_models().iter().all(|m| m.tier == Tier::B));

        // The 14 unmatched projects from PLAN §10.6 must all exist and be Tier B.
        for code in [
            "NOVA", "RM2B1", "RM2H1", "RM2L1", "X1320", "X1324", "X1325", "X1326",
            "X1327", "X8310", "X8311", "X89", "XDF", "XP10A",
        ] {
            let owners = models_for_code(code);
            assert_eq!(owners.len(), 1, "unmatched code {code} ownership");
            assert_eq!(owners[0].tier, Tier::B, "{code} should be Tier B");
        }
    }

    #[test]
    fn lookup_helpers_and_tier_filters() {
        assert_eq!(model_by_id("renault-zoe").unwrap().platform, "X10");
        assert_eq!(model_by_id("RENAULT-ZOE").unwrap().id, "renault-zoe");
        assert!(model_by_id("nope").is_none());
        assert!(model_by_id("  ").is_none());

        assert_eq!(models_for_code("x52").len(), 1);
        assert_eq!(models_for_code("x52")[0].id, "dacia-sandero-logan");
        assert_eq!(models_for_code("X79PH2")[0].id, "dacia-duster-ph2");
        assert_eq!(models_for_code("x79ph2")[0].tier, Tier::B);
        assert!(models_for_code("").is_empty());
        assert!(models_for_code("NOPE").is_empty());

        assert_eq!(model_for_query("X65").unwrap().id, "renault-clio-ii");
        assert_eq!(model_for_query("renault-megane-iv").unwrap().project_codes[0], "XFB");
        assert_eq!(model_for_query("  x1316 ").unwrap().id, "renault-r5-ev");
        assert!(model_for_query("").is_none());
        assert!(model_for_query("nope").is_none());
    }

    #[test]
    fn synthetic_coverage_verification_and_report() {
        let (root, catalog) = fixture("main", &[("X52_EMS.json", X52_EMS)]);

        let sandero = model_by_id("dacia-sandero-logan").unwrap();
        let coverage = model_coverage(&catalog, sandero);
        assert_eq!(coverage.model_id, "dacia-sandero-logan");
        assert_eq!(coverage.brand, "dacia");
        assert_eq!(coverage.tier, Tier::A);
        assert_eq!(coverage.project_codes, vec!["X90", "X52", "XJI"]);
        assert_eq!(coverage.linked_projects, 1);
        assert_eq!(coverage.linked_files, 1);
        assert_eq!(coverage.can_slots, 2);
        assert_eq!(coverage.doip_slots, 0);
        assert_eq!(coverage.missing_codes, vec!["X90", "XJI"]);
        let cov_json = coverage.to_json();
        assert_eq!(cov_json.get("tier").and_then(Json::as_str), Some("A"));
        assert_eq!(cov_json.get("linked_files").and_then(Json::as_f64), Some(1.0));
        let cov_text = json::stringify(&cov_json);
        assert!(cov_text.contains("\"missing_codes\":[\"X90\",\"XJI\"]"), "{cov_text}");
        // A fully covered model omits missing_codes.
        let duster_ph2 = model_by_id("dacia-duster-ph2").unwrap();
        let cov_b = model_coverage(&catalog, duster_ph2);
        assert_eq!(cov_b.linked_projects, 1);
        assert_eq!(cov_b.linked_files, 1);
        assert_eq!(cov_b.doip_slots, 1);
        assert!(cov_b.missing_codes.is_empty());
        let text_b = json::stringify(&cov_b.to_json());
        assert!(!text_b.contains("missing_codes"), "{text_b}");
        assert!(text_b.contains("\"tier\":\"B\""), "{text_b}");

        // Tier A model with linked ECU: live DID 0x2001 + routine 0x0201.
        let verification = verify_model(&catalog, sandero, 8);
        assert_eq!(verification.linked_files, 1);
        assert_eq!(verification.probes, 1);
        assert!(verification.ok, "{:?}", verification.error);
        assert!(verification.error.is_none());
        let live = verification.live.as_ref().unwrap();
        assert_eq!(live.file, "X52_EMS.json");
        assert_eq!(live.ecu_name, "EMS_X52");
        assert_eq!(live.request_name, "ReadEngineSpeed");
        assert_eq!(live.did, Some(0x2001));
        assert_eq!(live.routine_id, None);
        assert!(live.items >= 1);
        assert!(live.response_len >= 5);
        let routine = verification.routine.as_ref().unwrap();
        assert_eq!(routine.file, "X52_EMS.json");
        assert_eq!(routine.ecu_name, "EMS_X52");
        assert_eq!(routine.request_name, "DpfRegeneration");
        assert_eq!(routine.did, None);
        assert_eq!(routine.routine_id, Some(0x0201));
        assert!(routine.response_len >= 5);
        let v_text = json::stringify(&verification.to_json());
        assert!(v_text.contains("\"did\":\"0x2001\""), "{v_text}");
        assert!(v_text.contains("\"routine_id\":\"0x0201\""), "{v_text}");
        assert!(v_text.contains("\"ok\":true"), "{v_text}");

        // Routine status byte from ImportedTransport is 1 (accepted 0x71).
        let input = catalog.read_ecu_file("X52_EMS.json").unwrap();
        let db = EcuDatabase::parse_json(&input).unwrap();
        let req = db.request_by_name("DpfRegeneration").unwrap();
        let run = probe_request(&db, req, ServiceAction::Start).unwrap();
        assert_eq!(run.response.first(), Some(&0x71));
        assert_eq!(run.status, 1);
        assert_eq!(run.routine_id, Some(0x0201));

        // max_probe_files = 0 behaves like 1.
        let zero_cap = verify_model(&catalog, sandero, 0);
        assert!(zero_cap.ok);
        assert_eq!(zero_cap.probes, 1);

        // Tier B model owning X79PH2 is linked through db.json manifest.
        let ver_b = verify_model(&catalog, duster_ph2, 4);
        assert!(ver_b.ok);
        assert_eq!(ver_b.tier, Tier::B);
        assert_eq!(ver_b.linked_files, 1);
        assert_eq!(ver_b.live.as_ref().unwrap().did, Some(0x2001));

        // Missing model (no catalog project / no linked files) fails cleanly.
        let missing = verify_model(&catalog, model_by_id("renault-clio-ii").unwrap(), 4);
        assert!(!missing.ok);
        assert_eq!(missing.linked_files, 0);
        assert_eq!(missing.probes, 0);
        assert!(missing.live.is_none());
        assert!(missing.routine.is_none());
        assert!(missing.error.as_deref().unwrap_or("").contains("no linked ECU files"));
        let missing_cov = model_coverage(&catalog, model_by_id("renault-clio-ii").unwrap());
        assert_eq!(missing_cov.linked_projects, 0);
        assert_eq!(missing_cov.linked_files, 0);
        assert_eq!(missing_cov.missing_codes, vec!["X65"]);

        // verify_tier_a: 23 results in Tier A order, one verified in fixture.
        let all = verify_tier_a(&catalog, 8);
        assert_eq!(all.len(), 23);
        for (ver, model) in all.iter().zip(tier_a_models()) {
            assert_eq!(ver.model_id, model.id);
            assert_eq!(ver.tier, Tier::A);
        }
        let ok_ids: Vec<&str> = all.iter().filter(|v| v.ok).map(|v| v.model_id.as_str()).collect();
        assert_eq!(ok_ids, vec!["dacia-sandero-logan"]);
        assert!(all.iter().filter(|v| !v.ok).all(|v| v.error.is_some()));

        // Combined JSON report shape.
        let report = tier_a_report_json(&catalog, 8);
        assert_eq!(report.get("tier_a_total").and_then(Json::as_f64), Some(23.0));
        assert_eq!(report.get("tier_a_linked").and_then(Json::as_f64), Some(1.0));
        assert_eq!(report.get("tier_a_verified").and_then(Json::as_f64), Some(1.0));
        assert_eq!(report.get("tier_b_total").and_then(Json::as_f64), Some(55.0));
        let models = report.get("models").and_then(Json::as_array).unwrap();
        assert_eq!(models.len(), 23);
        assert!(models
            .iter()
            .all(|m| m.get("verification").is_some() && m.get("model_id").is_some()));
        let unmatched: Vec<&str> = report
            .get("tier_b_unmatched")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert!(unmatched.contains(&"NOVA"));
        assert!(unmatched.contains(&"XDF"));
        assert!(!unmatched.contains(&"X79PH2"));
        let mut sorted = unmatched.clone();
        sorted.sort();
        assert_eq!(unmatched, sorted);
        assert_eq!(unmatched.len(), 93, "all Tier B codes except linked X79PH2");
        let by_brand = report.get("by_brand").and_then(Json::as_array).unwrap();
        assert_eq!(by_brand.len(), 2);
        assert_eq!(by_brand[0].get("brand").and_then(Json::as_str), Some("renault"));
        assert_eq!(by_brand[0].get("tier_a").and_then(Json::as_f64), Some(17.0));
        assert_eq!(by_brand[0].get("tier_b").and_then(Json::as_f64), Some(47.0));
        assert_eq!(by_brand[0].get("linked_tier_a").and_then(Json::as_f64), Some(0.0));
        assert_eq!(by_brand[0].get("verified_tier_a").and_then(Json::as_f64), Some(0.0));
        assert_eq!(by_brand[1].get("brand").and_then(Json::as_str), Some("dacia"));
        assert_eq!(by_brand[1].get("tier_a").and_then(Json::as_f64), Some(6.0));
        assert_eq!(by_brand[1].get("tier_b").and_then(Json::as_f64), Some(8.0));
        assert_eq!(by_brand[1].get("linked_tier_a").and_then(Json::as_f64), Some(1.0));
        assert_eq!(by_brand[1].get("verified_tier_a").and_then(Json::as_f64), Some(1.0));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_cap_and_partial_failure() {
        // Alphabetically X52_00_EMPTY.json comes before X52_EMS.json.
        let (root, catalog) = fixture(
            "cap",
            &[
                ("X52_00_EMPTY.json", EMPTY_ECU),
                ("X52_EMS.json", X52_EMS),
            ],
        );
        let sandero = model_by_id("dacia-sandero-logan").unwrap();
        let coverage = model_coverage(&catalog, sandero);
        assert_eq!(coverage.linked_files, 2);

        // Cap 1 probes only the empty first file -> failure with partial error.
        let capped = verify_model(&catalog, sandero, 1);
        assert_eq!(capped.probes, 1);
        assert_eq!(capped.linked_files, 2);
        assert!(!capped.ok);
        assert!(capped.live.is_none());
        assert!(capped.routine.is_none());
        assert!(capped.error.as_deref().unwrap_or("").contains("no live 0x22 or routine 0x31"));

        // Cap 2 probes the second file and accepts both.
        let full = verify_model(&catalog, sandero, 2);
        assert_eq!(full.probes, 2);
        assert!(full.ok, "{:?}", full.error);
        assert_eq!(full.live.as_ref().unwrap().file, "X52_EMS.json");
        assert_eq!(full.routine.as_ref().unwrap().file, "X52_EMS.json");

        // A file with only a live request yields live Some and a routine error.
        let live_only = r#"{
          "endian": "Big",
          "ecuname": "LIVE_ONLY",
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
        let (root2, catalog2) = fixture("liveonly", &[("X52_LIVE.json", live_only)]);
        let partial = verify_model(&catalog2, sandero, 4);
        assert!(!partial.ok);
        assert_eq!(partial.probes, 1);
        assert!(partial.live.is_some());
        assert!(partial.routine.is_none());
        let err = partial.error.as_deref().unwrap_or("");
        assert!(err.contains("no routine 0x31"), "{err}");

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn canze_parser_and_dtc_lookup() {
        let root = temp_root("canze");
        let alpha = root.join("Alpha");
        std::fs::create_dir_all(&alpha).unwrap();
        std::fs::write(
            alpha.join("_Ecus.csv"),
            "# Descriptive name, Renault ID\nECU1,1,V,7e4,7ec,EVC\nECU2,2,V,79b,7bb,LBC\nbadline\n\n",
        )
        .unwrap();
        std::fs::write(
            alpha.join("_Fields.csv"),
            "# SID, ID, startBit, endBit, resolution, offset, decimals, unit, requestID, responseID, options, optional name\n\
             ,130,44,55,-3,4094,0,Nm,,,ff,NameOne\n\
             ,131,16,27,0.5,800,1,Nm,,,ff,\"Quoted, Name\"\n\
             malformed,line\n\
             ,132,1,2,1,0,0,,,ff,\n\
             ,133,1,2,1,0,0,,,ff,OnlyEleven\n\
             # ,134,1,2,1,0,0,,,ff,CommentName\n\
             ,135,1,2,1,0,0,,,ff,NameThree,extra\n",
        )
        .unwrap();
        // _FieldsAlt.csv must be ignored.
        std::fs::write(
            alpha.join("_FieldsAlt.csv"),
            ",1,2,3,4,5,6,7,8,9,ff,ShouldBeIgnored\n",
        )
        .unwrap();
        std::fs::write(
            alpha.join("_Frames.csv"),
            "# frame\n100,100,100,ECU1\n101,100,100,ECU2\n\n",
        )
        .unwrap();
        std::fs::write(
            alpha.join("A_Dtcs.csv"),
            "# code,description\n33E2,[P33E2]Battery High Temperature\n0a1f,Some desc\n33e2,Duplicate code\n,\n",
        )
        .unwrap();
        std::fs::write(
            alpha.join("B_Dtcs.csv"),
            "33E2,Another ECU code\nC10000,Long code\nABCD,[P9999]Bracket only\nbadline\n",
        )
        .unwrap();

        let beta = root.join("Beta");
        std::fs::create_dir_all(&beta).unwrap();
        std::fs::write(beta.join("_Ecus.csv"), "ECU1,1,V\n").unwrap();
        std::fs::write(
            beta.join("_Fields.csv"),
            ",1,2,3,1,0,0,,,,ff,BetaField\n",
        )
        .unwrap();
        std::fs::write(beta.join("_Dtcs.csv"), "1234,Only summary\n").unwrap();

        let ignored = root.join("NotAVehicle");
        std::fs::create_dir_all(&ignored).unwrap();
        std::fs::write(ignored.join("README.md"), "no csv").unwrap();

        // Missing dir => Io error.
        let missing = root.join("absent");
        let err = parse_canze_dir(&missing.to_string_lossy()).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        let err = canze_dtc_lookup(&missing.to_string_lossy(), "33E2").unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");

        // Empty existing dir is valid and returns zero vehicles.
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_summary = parse_canze_dir(&empty.to_string_lossy()).unwrap();
        assert!(empty_summary.vehicles.is_empty());
        assert_eq!(empty_summary.total_ecus, 0);

        let summary = parse_canze_dir(&root.to_string_lossy()).unwrap();
        assert_eq!(summary.root, root.to_string_lossy());
        assert_eq!(summary.vehicles.len(), 2, "{:?}", summary.vehicles);
        assert_eq!(summary.vehicles[0].name, "Alpha");
        assert_eq!(summary.vehicles[0].ecus, 2);
        assert_eq!(summary.vehicles[0].fields, 3);
        assert_eq!(summary.vehicles[0].dtcs, 4); // 33E2, 0A1F, C10000, ABCD
        assert_eq!(summary.vehicles[0].frames, 2);
        assert_eq!(summary.vehicles[1].name, "Beta");
        assert_eq!(summary.vehicles[1].ecus, 1);
        assert_eq!(summary.vehicles[1].fields, 1);
        assert_eq!(summary.vehicles[1].dtcs, 1);
        assert_eq!(summary.vehicles[1].frames, 0);
        assert_eq!(summary.total_ecus, 3);
        assert_eq!(summary.total_fields, 4);
        assert_eq!(summary.total_dtcs, 5);
        let summary_text = json::stringify(&summary.to_json());
        assert!(summary_text.contains("\"total_fields\":4"), "{summary_text}");
        assert!(summary_text.contains("\"name\":\"Alpha\""), "{summary_text}");
        let veh_text = json::stringify(&summary.vehicles[0].to_json());
        assert!(veh_text.contains("\"dtcs\":4"), "{veh_text}");

        // DTC lookup: code normalization, bracket description match, ordering.
        let hits = canze_dtc_lookup(&root.to_string_lossy(), "33E2").unwrap();
        assert_eq!(hits.len(), 3, "{hits:?}");
        assert_eq!(hits[0].0, "Alpha");
        assert_eq!(hits[0].1, "A_Dtcs.csv");
        assert_eq!(hits[0].2, "[P33E2]Battery High Temperature");
        assert_eq!(hits[1].1, "A_Dtcs.csv");
        assert_eq!(hits[1].2, "Duplicate code");
        assert_eq!(hits[2].1, "B_Dtcs.csv");
        assert_eq!(hits[2].2, "Another ECU code");
        assert_eq!(canze_dtc_lookup(&root.to_string_lossy(), "p33e2").unwrap(), hits);
        let hits = canze_dtc_lookup(&root.to_string_lossy(), "0x0A1F").unwrap();
        assert_eq!(hits, vec![("Alpha".into(), "A_Dtcs.csv".into(), "Some desc".into())]);
        let hits = canze_dtc_lookup(&root.to_string_lossy(), "P9999").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].2, "[P9999]Bracket only");
        let hits = canze_dtc_lookup(&root.to_string_lossy(), "c10000").unwrap();
        assert_eq!(hits, vec![("Alpha".into(), "B_Dtcs.csv".into(), "Long code".into())]);
        assert!(canze_dtc_lookup(&root.to_string_lossy(), "NOPE").unwrap().is_empty());
        assert!(canze_dtc_lookup(&root.to_string_lossy(), "  ").unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn real_data_tier_a_smoke() {
        // Cargo runs unit tests with the crate directory as cwd, so resolve
        // the workspace-root `data/` both ways; CI without data skips.
        let data_dir = if Path::new("data/ddt4all/projects.json").is_file() {
            PathBuf::from("data")
        } else if Path::new("../../data/ddt4all/projects.json").is_file() {
            PathBuf::from("../../data")
        } else {
            eprintln!("skipping real_data_tier_a_smoke: data/ddt4all/projects.json not present");
            return;
        };
        let ddt4all_root = data_dir.join("ddt4all").to_string_lossy().into_owned();
        let cache = data_dir
            .join("ddt4all/.oem-index.cache.json")
            .to_string_lossy()
            .into_owned();
        let catalog = OemCatalog::load(&ddt4all_root, Some(&cache)).expect("load ddt4all catalog");
        eprintln!(
            "catalog: cache_hit={} manifest_present={} manifest_entries={} ecus={} projects_total={}",
            catalog.cache_hit, catalog.manifest_present, catalog.manifest_entries,
            catalog.ecus.len(), catalog.projects_total
        );

        let real_rd: Vec<&crate::oem::OemProject> = catalog
            .real_projects()
            .into_iter()
            .filter(|p| matches!(p.group, OemGroup::Renault | OemGroup::Dacia))
            .collect();
        let renault_projects: Vec<&crate::oem::OemProject> = real_rd
            .iter()
            .copied()
            .filter(|p| p.group == OemGroup::Renault)
            .collect();
        let dacia_projects: Vec<&crate::oem::OemProject> = real_rd
            .iter()
            .copied()
            .filter(|p| p.group == OemGroup::Dacia)
            .collect();
        assert_eq!(real_rd.len(), 149);
        assert_eq!(renault_projects.len(), 132);
        assert_eq!(dacia_projects.len(), 17);
        let linked = |projects: &[&crate::oem::OemProject]| {
            projects.iter().filter(|p| !p.ecu_files.is_empty()).count()
        };
        let renault_linked = linked(&renault_projects);
        let dacia_linked = linked(&dacia_projects);
        eprintln!(
            "real projects: total={} renault={} (linked {}) dacia={} (linked {}) linked_total={}",
            real_rd.len(), renault_projects.len(), renault_linked,
            dacia_projects.len(), dacia_linked, renault_linked + dacia_linked
        );
        assert_eq!(renault_linked, 121);
        assert_eq!(dacia_linked, 14);
        assert_eq!(linked(&real_rd), 135);

        // Every real Renault/Dacia project code is in the static catalog once,
        // and every static code exists in the real catalog.
        let mut static_codes = BTreeSet::new();
        for model in RENAULT_MODELS {
            for code in model.project_codes {
                assert!(static_codes.insert((*code).to_string()), "duplicate {code}");
            }
        }
        let real_codes: BTreeSet<String> = real_rd
            .iter()
            .map(|p| p.code.to_ascii_uppercase())
            .collect();
        assert_eq!(static_codes, real_codes);
        for code in &static_codes {
            assert!(catalog.project_by_code(code).is_some(), "catalog missing {code}");
        }

        // Tier A: 23 models, all linked, all verified in the simulator.
        assert_eq!(tier_a_models().len(), 23);
        for model in tier_a_models() {
            let coverage = model_coverage(&catalog, model);
            assert!(coverage.linked_files > 0, "{} has no linked files", model.id);
            assert!(coverage.missing_codes.is_empty(), "{}: {:?}", model.id, coverage.missing_codes);
        }
        let verifications = verify_tier_a(&catalog, 48);
        assert_eq!(verifications.len(), 23);
        for v in &verifications {
            eprintln!(
                "tier_a {} ok={} linked_files={} probes={} live={} routine={} error={:?}",
                v.model_id, v.ok, v.linked_files, v.probes,
                match &v.live {
                    Some(s) => format!(
                        "{}|{}|{}|did=0x{:04X}|items={}|len={}",
                        s.file, s.request_name, s.ecu_name,
                        s.did.unwrap_or(0), s.items, s.response_len
                    ),
                    None => "none".into(),
                },
                match &v.routine {
                    Some(s) => format!(
                        "{}|{}|{}|rid=0x{:04X}|len={}",
                        s.file, s.request_name, s.ecu_name,
                        s.routine_id.unwrap_or(0), s.response_len
                    ),
                    None => "none".into(),
                },
                v.error
            );
        }
        let failed: Vec<&ModelVerification> = verifications.iter().filter(|v| !v.ok).collect();
        assert!(
            failed.is_empty(),
            "Tier A simulator verification failures: {:?}",
            failed
                .iter()
                .map(|v| (v.model_id.as_str(), v.error.clone()))
                .collect::<Vec<_>>()
        );

        let report = tier_a_report_json(&catalog, 48);
        assert_eq!(report.get("tier_a_total").and_then(Json::as_f64), Some(23.0));
        assert_eq!(report.get("tier_a_linked").and_then(Json::as_f64), Some(23.0));
        assert_eq!(report.get("tier_a_verified").and_then(Json::as_f64), Some(23.0));
        let unmatched: Vec<&str> = report
            .get("tier_b_unmatched")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        let expected = [
            "NOVA", "RM2B1", "RM2H1", "RM2L1", "X1320", "X1324", "X1325", "X1326",
            "X1327", "X8310", "X8311", "X89", "XDF", "XP10A",
        ];
        assert_eq!(unmatched, expected.to_vec());
        assert_eq!(report.get("tier_b_total").and_then(Json::as_f64), Some(55.0));
        eprintln!("tier_a_report: {}", json::stringify(&report));

        let canze_dir = data_dir.join("renault/canze");
        if canze_dir.is_dir() {
            let canze_str = canze_dir.to_string_lossy().into_owned();
            let summary = parse_canze_dir(&canze_str).expect("parse CanZE dir");
            assert_eq!(summary.vehicles.len(), 4);
            assert_eq!(summary.total_ecus, 82);
            assert_eq!(summary.total_fields, 1065);
            assert_eq!(summary.total_dtcs, 3456);
            eprintln!("canze: {}", json::stringify(&summary.to_json()));
            let hits = canze_dtc_lookup(&canze_str, "33E2").expect("lookup 33E2");
            assert!(hits.iter().any(|(vehicle, file, desc)| {
                vehicle == "ZOE" && file == "LBC_Dtcs.csv" && desc.contains("Battery High Temperature")
            }));
            eprintln!("canze 33E2: {:?}", hits);
        }
        let obdb_dir = data_dir.join("renault/obdb");
        if obdb_dir.is_dir() {
            let repos = load_renault_obdb(&data_dir.join("renault").to_string_lossy()).unwrap();
            assert_eq!(repos.len(), 19);
            let commands: usize = repos.iter().map(|r| r.commands).sum();
            let signals: usize = repos.iter().map(|r| r.signals).sum();
            assert_eq!(commands, 5252);
            assert_eq!(signals, 7482);
            let new_models = [
                "Renault-Megane",
                "Renault-Captur",
                "Renault-Trafic",
                "Renault-Scenic",
                "Renault-Twingo",
                "Dacia-Duster",
                "Dacia-Sandero",
                "Dacia-Spring",
                "Dacia-Dokker",
            ];
            let mut new_commands = 0usize;
            let mut new_signals = 0usize;
            for repo in new_models {
                let entry = repos
                    .iter()
                    .find(|r| r.repo == repo)
                    .unwrap_or_else(|| panic!("missing OBDb repo {repo}"));
                assert!(entry.commands > 0, "{repo} has no commands");
                assert!(entry.file.ends_with("signalsets/v3/default.json"), "{repo}: {}", entry.file);
                assert!(entry.mode22 > 0, "{repo} has no 0x22 commands");
                new_commands += entry.commands;
                new_signals += entry.signals;
            }
            assert_eq!(new_commands, 2908);
            assert_eq!(new_signals, 3688);
            let legacy = repos.iter().find(|r| r.repo == "Renault-ZOE").unwrap();
            assert_eq!(legacy.file, "default.json");
            assert!(legacy.dids.contains(&"0x0207".to_string()));
            // Simulator smoke over parsed OBDb identifiers (DID 0x0100/
            // Megane hdr 0x740/rax 0x760; Duster 0x3001 hdr 0x748).
            let meg = repos.iter().find(|r| r.repo == "Renault-Megane").unwrap();
            assert!(meg.dids.contains(&"0x0100".to_string()));
            let sim = crate::ddt4all_ecu::simulate_read_did(0x740, 0x760, 0x0100).unwrap();
            assert!(!sim.is_empty());
            let duster = repos.iter().find(|r| r.repo == "Dacia-Duster").unwrap();
            assert!(duster.dids.contains(&"0x3001".to_string()));
            let sim = crate::ddt4all_ecu::simulate_read_did(0x748, 0x750, 0x3001).unwrap();
            assert!(!sim.is_empty());
            eprintln!(
                "renault obdb: repos={} commands={} signals={} new9_cmds={} new9_sigs={} sim={}B",
                repos.len(),
                commands,
                signals,
                new_commands,
                new_signals,
                sim.len()
            );
        }
    }

    #[test]
    fn load_renault_obdb_nested_and_legacy_repos() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-renault-obdb-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let obdb = tmp.join("obdb");
        std::fs::create_dir_all(obdb.join("Renault-Legacy")).unwrap();
        std::fs::create_dir_all(obdb.join("Renault-Nested").join("signalsets").join("v3")).unwrap();
        std::fs::create_dir_all(obdb.join("Renault-Broken").join("signalsets").join("v3")).unwrap();
        std::fs::create_dir_all(obdb.join("Renault-Empty")).unwrap();
        std::fs::write(
            obdb.join("Renault-Legacy").join("default.json"),
            r#"{"commands":[{"hdr":"743","cmd":{"22":"0207"},"signals":[{"id":"ODO","name":"Odometer","fmt":{"len":24,"unit":"kilometers"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            obdb.join("Renault-Nested").join("signalsets").join("v3").join("default.json"),
            r#"{"commands":[
              {"hdr":"740","cmd":{"22":"0100"},"signals":[{"id":"ANGLE","fmt":{"len":16,"unit":"degrees"}}]},
              {"hdr":"740","cmd":{"22":"0100"},"signals":[{"id":"ANGLE2","fmt":{"len":16,"unit":"degrees"}}]},
              {"hdr":"740","cmd":{"22":"3001"},"signals":[]}
            ]}"#,
        )
        .unwrap();
        std::fs::write(
            obdb.join("Renault-Broken").join("signalsets").join("v3").join("default.json"),
            "{not json",
        )
        .unwrap();
        let root_str = tmp.to_string_lossy().to_string();
        let repos = load_renault_obdb(&root_str).unwrap();
        assert_eq!(repos.len(), 3);
        assert_eq!(repos[0].repo, "Renault-Broken");
        assert_eq!(repos[0].commands, 0);
        assert_eq!(repos[1].repo, "Renault-Legacy");
        assert_eq!(repos[1].file, "default.json");
        assert_eq!(repos[1].commands, 1);
        assert_eq!(repos[1].signals, 1);
        assert_eq!(repos[1].converted, 1);
        assert_eq!(repos[1].mode22, 1);
        assert_eq!(repos[1].dids, vec!["0x0207".to_string()]);
        assert_eq!(repos[2].repo, "Renault-Nested");
        assert_eq!(repos[2].file, "signalsets/v3/default.json");
        assert_eq!(repos[2].commands, 3);
        assert_eq!(repos[2].signals, 2);
        assert_eq!(repos[2].converted, 2);
        assert_eq!(repos[2].mode22, 3);
        assert_eq!(
            repos[2].dids,
            vec!["0x0100".to_string(), "0x3001".to_string()]
        );
        assert_eq!(
            repos[1].to_json().get("dids").and_then(Json::as_u32),
            Some(1)
        );
        // Direct `obdb` directory root is accepted too.
        let direct = load_renault_obdb(&obdb.to_string_lossy()).unwrap();
        assert_eq!(direct.len(), 3);
        assert!(load_renault_obdb("/no-such-renault-root").is_err());
        let empty = tmp.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(load_renault_obdb(&empty.to_string_lossy()).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
