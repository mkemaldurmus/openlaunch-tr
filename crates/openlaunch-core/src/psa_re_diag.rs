//! PSA-RE diagnostic object catalog loader (generated JSON, read-only).
//!
//! `tools/import_psa_re.py` converts the local Apache-2.0 `prototux/PSA-RE`
//! diagnostic objects under `data/stellantis/psa-re/diag/**/{dids,lids,
//! routines,ioctls}/*.yml` into four compact aggregate JSON files under
//! gitignored `data/stellantis/psa-re-parsed/diag/` (`dids.json`,
//! `lids.json`, `routines.json`, `ioctls.json`, schema
//! [`PSA_RE_DIAG_SCHEMA`]).
//!
//! This std-only module loads and validates that generated directory tree:
//!
//! * [`load_psa_re_diag`] reads a `psa-re-parsed` root (resolving its `diag/`
//!   child) or the `diag/` directory itself and builds a
//!   [`PsaReDiagCatalog`].
//! * [`load_psa_re_diag_if_present`] returns `Ok(None)` instead of an error
//!   when the generated directory is absent, so clean checkouts without the
//!   gitignored `data/` tree stay graceful.
//! * The catalog exposes counts per category/platform, combined lookup by
//!   category/platform/node/model/code/kind and free-text search across the
//!   code, name, display label, identifiers and paths.
//!
//! Every record is unverified descriptive metadata (`vehicle_verified:
//! false`, Apache-2.0 source); the loader only reads files and never sends
//! frames or modifies the corpus.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Schema id emitted by `tools/import_psa_re.py` for `diag/*.json`.
pub const PSA_RE_DIAG_SCHEMA: &str = "openlaunch.psa_re_diag_import.v1";
/// Upstream license of the PSA-RE source corpus.
pub const PSA_RE_DIAG_LICENSE: &str = "Apache-2.0";
/// Canonical aggregate category names (also generated JSON file stems).
pub const PSA_RE_DIAG_CATEGORIES: &[&str] = &["dids", "lids", "routines", "ioctls"];

/// Localized `language -> text` map used by ioctl control choices.
pub type PsaDiagLocalized = BTreeMap<String, String>;

/// One diagnostic object record (DID, LID, routine or ioctl).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaDiagRecord {
    /// Canonical category: `dids`, `lids`, `routines` or `ioctls`.
    pub category: String,
    /// Platform directory (e.g. `AEE2001.full`).
    pub platform: String,
    pub node: String,
    pub model: String,
    /// ECU directory path relative to `diag/` (`platform/node/model`).
    pub path: String,
    /// Source YAML path relative to `diag/`.
    pub source_file: String,
    /// Hex code (`0x0021`, `0x80`, `0xB9`, `0x24`).
    pub code: String,
    pub name: String,
    /// English display text, falling back to French/other/name.
    pub display_name_en: String,
    /// French display text, falling back to English/other/name.
    pub display_name_fr: String,
    pub kind: Option<String>,
    pub access: Option<String>,
    pub length: Option<u32>,
    /// Routine control operations (`start`, `stop`, `results`).
    pub control: Vec<String>,
    /// Ioctl control choices: hex code -> localized label.
    pub controls: BTreeMap<String, PsaDiagLocalized>,
    pub param_count: u32,
    pub result_count: u32,
    pub value_count: u32,
    pub test_count: u32,
    pub license: String,
    pub vehicle_verified: bool,
}

impl PsaDiagRecord {
    /// Numeric value of the hex code, when parseable.
    pub fn code_u64(&self) -> Option<u64> {
        parse_diag_code(&self.code)
    }

    /// Label for a language, using the generated en/fr fallback fields.
    pub fn display_name_for(&self, lang: &str) -> &str {
        if lang.trim().eq_ignore_ascii_case("fr") {
            &self.display_name_fr
        } else {
            &self.display_name_en
        }
    }

    /// Deterministic JSON object mirroring the generated record schema.
    pub fn to_json(&self) -> Json {
        let optional = |value: Option<&str>| {
            value.map_or(Json::Null, |text| Json::String(text.to_string()))
        };
        let controls = self
            .controls
            .iter()
            .map(|(code, labels)| {
                let labels = labels
                    .iter()
                    .map(|(lang, text)| (lang.clone(), Json::String(text.clone())))
                    .collect();
                (code.clone(), Json::Object(labels))
            })
            .collect();
        Json::Object(vec![
            ("category".into(), Json::String(self.category.clone())),
            ("platform".into(), Json::String(self.platform.clone())),
            ("node".into(), Json::String(self.node.clone())),
            ("model".into(), Json::String(self.model.clone())),
            ("path".into(), Json::String(self.path.clone())),
            (
                "source_file".into(),
                Json::String(self.source_file.clone()),
            ),
            ("code".into(), Json::String(self.code.clone())),
            ("name".into(), Json::String(self.name.clone())),
            (
                "display_name_en".into(),
                Json::String(self.display_name_en.clone()),
            ),
            (
                "display_name_fr".into(),
                Json::String(self.display_name_fr.clone()),
            ),
            ("kind".into(), optional(self.kind.as_deref())),
            ("access".into(), optional(self.access.as_deref())),
            (
                "length".into(),
                self.length
                    .map_or(Json::Null, |length| Json::Number(length as f64)),
            ),
            (
                "control".into(),
                Json::Array(
                    self.control
                        .iter()
                        .cloned()
                        .map(Json::String)
                        .collect(),
                ),
            ),
            ("controls".into(), Json::Object(controls)),
            ("param_count".into(), Json::Number(self.param_count as f64)),
            (
                "result_count".into(),
                Json::Number(self.result_count as f64),
            ),
            (
                "value_count".into(),
                Json::Number(self.value_count as f64),
            ),
            ("test_count".into(), Json::Number(self.test_count as f64)),
            ("license".into(), Json::String(self.license.clone())),
            (
                "vehicle_verified".into(),
                Json::Bool(self.vehicle_verified),
            ),
        ])
    }
}

/// Catalog of all loaded PSA-RE diagnostic object records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PsaReDiagCatalog {
    pub records: Vec<PsaDiagRecord>,
    /// Category -> record count.
    pub categories: BTreeMap<String, usize>,
    /// Platform -> total record count across categories.
    pub platforms: BTreeMap<String, usize>,
    /// Category -> platform -> record count.
    pub platform_categories: BTreeMap<String, BTreeMap<String, usize>>,
    pub file_count: usize,
    pub licenses: BTreeSet<String>,
}

fn wrap_context(err: Error, context: &str) -> Error {
    match err {
        Error::Protocol(msg) => Error::Protocol(format!("{context}: {msg}")),
        other => other,
    }
}

fn parse_diag_code(raw: &str) -> Option<u64> {
    let text = raw.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok()
}

fn parse_diag_record_code(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if !(text.starts_with("0x") || text.starts_with("0X")) {
        return None;
    }
    parse_diag_code(text)
}

fn normalize_category(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "dids" | "did" => Some("dids"),
        "lids" | "lid" => Some("lids"),
        "routines" | "routine" => Some("routines"),
        "ioctls" | "ioctl" => Some("ioctls"),
        _ => None,
    }
}

fn category_rank(category: &str) -> u8 {
    match category {
        "dids" => 0,
        "lids" => 1,
        "routines" => 2,
        "ioctls" => 3,
        _ => 4,
    }
}

fn code_sort_key(code: &str) -> (u8, u64, String) {
    match parse_diag_code(code) {
        Some(value) => (0, value, code.to_ascii_lowercase()),
        None => (1, 0, code.to_ascii_lowercase()),
    }
}

fn as_object<'a>(value: &'a Json, context: &str) -> Result<&'a [(String, Json)]> {
    value
        .as_object()
        .ok_or_else(|| Error::Protocol(format!("{context}: expected object")))
}

fn get_field<'a>(obj: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    obj.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn reject_unknown_keys(obj: &[(String, Json)], allowed: &[&str], context: &str) -> Result<()> {
    for (key, _) in obj {
        if !allowed.contains(&key.as_str()) {
            return Err(Error::Protocol(format!(
                "{context}: unknown key '{key}'"
            )));
        }
    }
    Ok(())
}

fn require_string(obj: &[(String, Json)], key: &str, context: &str) -> Result<String> {
    let value = get_field(obj, key)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing '{key}'")))?;
    let text = value
        .as_str()
        .ok_or_else(|| Error::Protocol(format!("{context}: '{key}' must be a string")))?;
    if text.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: '{key}' must not be empty"
        )));
    }
    Ok(text.to_string())
}

fn optional_string(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<String>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => {
            if text.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "{context}: '{key}' must not be empty"
                )));
            }
            Ok(Some(text.clone()))
        }
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a string or null"
        ))),
    }
}

fn optional_bool(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<bool>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: '{key}' must be a boolean"
        ))),
    }
}

fn require_u32(obj: &[(String, Json)], key: &str, context: &str) -> Result<u32> {
    let value = get_field(obj, key)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing '{key}'")))?;
    value
        .as_u32()
        .ok_or_else(|| Error::Protocol(format!("{context}: '{key}' must be a non-negative integer")))
}

fn optional_u32(obj: &[(String, Json)], key: &str, context: &str) -> Result<Option<u32>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => value.as_u32().map(Some).ok_or_else(|| {
            Error::Protocol(format!(
                "{context}: '{key}' must be a non-negative integer"
            ))
        }),
    }
}

fn optional_string_list(
    obj: &[(String, Json)],
    key: &str,
    context: &str,
) -> Result<Vec<String>> {
    match get_field(obj, key) {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(value) => {
            let items = value
                .as_array()
                .ok_or_else(|| Error::Protocol(format!("{context}: '{key}' must be an array")))?;
            let mut out = Vec::with_capacity(items.len());
            for (idx, item) in items.iter().enumerate() {
                let text = item.as_str().ok_or_else(|| {
                    Error::Protocol(format!(
                        "{context}: '{key}[{idx}]' must be a string"
                    ))
                })?;
                if text.trim().is_empty() {
                    return Err(Error::Protocol(format!(
                        "{context}: '{key}[{idx}]' must not be empty"
                    )));
                }
                out.push(text.to_string());
            }
            Ok(out)
        }
    }
}

fn parse_localized_map(value: &Json, context: &str) -> Result<PsaDiagLocalized> {
    let obj = as_object(value, context)?;
    if obj.is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: expected non-empty language mapping"
        )));
    }
    let mut out = BTreeMap::new();
    for (lang, text) in obj {
        if lang.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}: empty language key"
            )));
        }
        let text = text
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{context}.{lang}: expected string")))?;
        if text.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.{lang}: empty text"
            )));
        }
        out.insert(lang.clone(), text.to_string());
    }
    Ok(out)
}

fn optional_controls(
    obj: &[(String, Json)],
    context: &str,
) -> Result<BTreeMap<String, PsaDiagLocalized>> {
    let Some(value) = get_field(obj, "controls") else {
        return Ok(BTreeMap::new());
    };
    if matches!(value, Json::Null) {
        return Ok(BTreeMap::new());
    }
    let map = as_object(value, &format!("{context}.controls"))?;
    let mut out = BTreeMap::new();
    for (code, labels) in map {
        if code.trim().is_empty() {
            return Err(Error::Protocol(format!(
                "{context}.controls: empty control code"
            )));
        }
        let labels = parse_localized_map(labels, &format!("{context}.controls.{code}"))?;
        out.insert(code.clone(), labels);
    }
    Ok(out)
}

const DIAG_RECORD_KEYS: &[&str] = &[
    "platform",
    "node",
    "model",
    "path",
    "source_file",
    "code",
    "name",
    "display_name_en",
    "display_name_fr",
    "kind",
    "access",
    "length",
    "control",
    "controls",
    "params",
    "results",
    "param_count",
    "result_count",
    "value_count",
    "test_count",
    "license",
    "vehicle_verified",
];

fn parse_diag_record(
    value: &Json,
    category: &str,
    file_license: &str,
    file_verified: bool,
    context: &str,
) -> Result<PsaDiagRecord> {
    let entry = as_object(value, context)?;
    reject_unknown_keys(entry, DIAG_RECORD_KEYS, context)?;
    let code = require_string(entry, "code", context)?;
    if parse_diag_record_code(&code).is_none() {
        return Err(Error::Protocol(format!(
            "{context}: invalid hex code '{code}'"
        )));
    }
    let license = optional_string(entry, "license", context)?
        .unwrap_or_else(|| file_license.to_string());
    let vehicle_verified = optional_bool(entry, "vehicle_verified", context)?
        .unwrap_or(file_verified);
    Ok(PsaDiagRecord {
        category: category.to_string(),
        platform: require_string(entry, "platform", context)?,
        node: require_string(entry, "node", context)?,
        model: require_string(entry, "model", context)?,
        path: require_string(entry, "path", context)?,
        source_file: require_string(entry, "source_file", context)?,
        code,
        name: require_string(entry, "name", context)?,
        display_name_en: require_string(entry, "display_name_en", context)?,
        display_name_fr: require_string(entry, "display_name_fr", context)?,
        kind: optional_string(entry, "kind", context)?,
        access: optional_string(entry, "access", context)?,
        length: optional_u32(entry, "length", context)?,
        control: optional_string_list(entry, "control", context)?,
        controls: optional_controls(entry, context)?,
        param_count: require_u32(entry, "param_count", context)?,
        result_count: require_u32(entry, "result_count", context)?,
        value_count: require_u32(entry, "value_count", context)?,
        test_count: require_u32(entry, "test_count", context)?,
        license,
        vehicle_verified,
    })
}

/// Parse one generated `diag/<category>.json` aggregate document.
pub fn parse_psa_re_diag_category_json(
    input: &str,
    source_name: &str,
) -> Result<Vec<PsaDiagRecord>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let root = json::parse(text).map_err(|e| wrap_context(e, source_name))?;
    let obj = as_object(&root, source_name)?;
    let schema = require_string(obj, "schema", source_name)?;
    if schema != PSA_RE_DIAG_SCHEMA {
        return Err(Error::Protocol(format!(
            "{source_name}: unsupported schema '{schema}' (expected {PSA_RE_DIAG_SCHEMA})"
        )));
    }
    let raw_category = require_string(obj, "category", source_name)?;
    let canonical = normalize_category(&raw_category).ok_or_else(|| {
        Error::Protocol(format!(
            "{source_name}: unsupported category '{raw_category}'"
        ))
    })?;
    if raw_category != canonical {
        return Err(Error::Protocol(format!(
            "{source_name}: category must be canonical '{canonical}', got '{raw_category}'"
        )));
    }
    let license = optional_string(obj, "license", source_name)?
        .unwrap_or_else(|| PSA_RE_DIAG_LICENSE.to_string());
    let file_verified = match get_field(obj, "vehicle_verified") {
        None | Some(Json::Null) => false,
        Some(Json::Bool(value)) => *value,
        Some(_) => {
            return Err(Error::Protocol(format!(
                "{source_name}: 'vehicle_verified' must be a boolean"
            )))
        }
    };
    let declared_counts = match get_field(obj, "counts_by_platform") {
        None => {
            return Err(Error::Protocol(format!(
                "{source_name}: missing 'counts_by_platform'"
            )))
        }
        Some(value) => {
            let map = as_object(value, &format!("{source_name}.counts_by_platform"))?;
            let mut counts = BTreeMap::new();
            for (platform, count) in map {
                if platform.trim().is_empty() {
                    return Err(Error::Protocol(format!(
                        "{source_name}.counts_by_platform: empty platform key"
                    )));
                }
                let count = count.as_u32().ok_or_else(|| {
                    Error::Protocol(format!(
                        "{source_name}.counts_by_platform.{platform}: expected non-negative integer"
                    ))
                })?;
                counts.insert(platform.clone(), count as usize);
            }
            counts
        }
    };
    let records_value = get_field(obj, "records")
        .ok_or_else(|| Error::Protocol(format!("{source_name}: missing 'records' array")))?;
    let records_array = records_value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{source_name}: 'records' must be an array")))?;
    let mut records = Vec::with_capacity(records_array.len());
    for (idx, item) in records_array.iter().enumerate() {
        let context = format!("{source_name} records[{idx}]");
        records.push(parse_diag_record(
            item,
            canonical,
            &license,
            file_verified,
            &context,
        )?);
    }
    let mut actual_counts: BTreeMap<String, usize> = BTreeMap::new();
    for record in &records {
        *actual_counts.entry(record.platform.clone()).or_insert(0) += 1;
    }
    if actual_counts != declared_counts {
        return Err(Error::Protocol(format!(
            "{source_name}: counts_by_platform does not match records"
        )));
    }
    sort_diag_records(&mut records);
    Ok(records)
}

fn sort_diag_records(records: &mut [PsaDiagRecord]) {
    records.sort_by(|a, b| {
        category_rank(&a.category)
            .cmp(&category_rank(&b.category))
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.platform.cmp(&b.platform))
            .then_with(|| a.node.cmp(&b.node))
            .then_with(|| a.model.cmp(&b.model))
            .then_with(|| code_sort_key(&a.code).cmp(&code_sort_key(&b.code)))
            .then_with(|| a.source_file.cmp(&b.source_file))
    });
}

fn populate_catalog(catalog: &mut PsaReDiagCatalog) {
    catalog.categories.clear();
    catalog.platforms.clear();
    catalog.platform_categories.clear();
    catalog.licenses.clear();
    for record in &catalog.records {
        *catalog
            .categories
            .entry(record.category.clone())
            .or_insert(0) += 1;
        *catalog.platforms.entry(record.platform.clone()).or_insert(0) += 1;
        *catalog
            .platform_categories
            .entry(record.category.clone())
            .or_default()
            .entry(record.platform.clone())
            .or_insert(0) += 1;
        catalog.licenses.insert(record.license.clone());
    }
}

impl PsaReDiagCatalog {
    /// Build a catalog from already parsed records (deterministic order).
    pub fn from_records(mut records: Vec<PsaDiagRecord>) -> Self {
        sort_diag_records(&mut records);
        let mut catalog = Self {
            records,
            ..Default::default()
        };
        populate_catalog(&mut catalog);
        catalog
    }

    /// Number of loaded diag object records across all categories.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// True when no records were loaded.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// All records in deterministic category/platform/node/model/code order.
    pub fn records(&self) -> &[PsaDiagRecord] {
        &self.records
    }

    /// Count for one category (`dids`/`did`, `lids`/`lid`, ...).
    pub fn category_count(&self, category: &str) -> usize {
        normalize_category(category)
            .and_then(|canonical| self.categories.get(canonical).copied())
            .unwrap_or(0)
    }

    /// Total records for one platform (case-insensitive).
    pub fn platform_count(&self, platform: &str) -> usize {
        let wanted = platform.trim();
        if wanted.is_empty() {
            return 0;
        }
        self.platforms
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
            .map_or(0, |(_, count)| *count)
    }

    /// Count for one category on one platform (case-insensitive).
    pub fn category_platform_count(&self, category: &str, platform: &str) -> usize {
        let Some(canonical) = normalize_category(category) else {
            return 0;
        };
        let wanted = platform.trim();
        if wanted.is_empty() {
            return 0;
        }
        self.platform_categories
            .get(canonical)
            .and_then(|platforms| {
                platforms
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                    .map(|(_, count)| *count)
            })
            .unwrap_or(0)
    }

    fn record_code_matches(record: &PsaDiagRecord, query: &str) -> bool {
        let raw = query.trim();
        if raw.is_empty() {
            return false;
        }
        match (parse_diag_code(raw), record.code_u64()) {
            (Some(wanted), Some(value)) => wanted == value,
            _ => record.code.eq_ignore_ascii_case(raw),
        }
    }

    /// Filter records by any combination of category, platform, node, model,
    /// code and kind. All non-empty comparisons are case-insensitive; hex
    /// codes compare numerically when parseable (`0x0021` == `21` == `0X21`).
    pub fn lookup(
        &self,
        category: Option<&str>,
        platform: Option<&str>,
        node: Option<&str>,
        model: Option<&str>,
        code: Option<&str>,
        kind: Option<&str>,
    ) -> Vec<&PsaDiagRecord> {
        let category_filter = category
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| normalize_category(raw));
        if matches!(category_filter, Some(None)) {
            return Vec::new();
        }
        let platform = platform.map(str::trim).filter(|s| !s.is_empty());
        let node = node.map(str::trim).filter(|s| !s.is_empty());
        let model = model.map(str::trim).filter(|s| !s.is_empty());
        let code = code.map(str::trim).filter(|s| !s.is_empty());
        let kind = kind.map(str::trim).filter(|s| !s.is_empty());
        self.records
            .iter()
            .filter(|record| {
                category_filter
                    .flatten()
                    .is_none_or(|c| record.category == c)
                    && platform.is_none_or(|p| record.platform.eq_ignore_ascii_case(p))
                    && node.is_none_or(|n| record.node.eq_ignore_ascii_case(n))
                    && model.is_none_or(|m| record.model.eq_ignore_ascii_case(m))
                    && code.is_none_or(|c| Self::record_code_matches(record, c))
                    && kind.is_none_or(|k| {
                        record
                            .kind
                            .as_deref()
                            .is_some_and(|value| value.eq_ignore_ascii_case(k))
                    })
            })
            .collect()
    }

    /// Records in one category (singular aliases accepted).
    pub fn records_for_category(&self, category: &str) -> Vec<&PsaDiagRecord> {
        if category.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(Some(category), None, None, None, None, None)
    }

    /// Records on one platform (case-insensitive).
    pub fn records_for_platform(&self, platform: &str) -> Vec<&PsaDiagRecord> {
        if platform.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(None, Some(platform), None, None, None, None)
    }

    /// Records for one node acronym such as `CMM` (case-insensitive).
    pub fn records_for_node(&self, node: &str) -> Vec<&PsaDiagRecord> {
        if node.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(None, None, Some(node), None, None, None)
    }

    /// Records for one model name such as `DCN2` (case-insensitive).
    pub fn records_for_model(&self, model: &str) -> Vec<&PsaDiagRecord> {
        if model.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(None, None, None, Some(model), None, None)
    }

    /// Records with one kind (`live`, `config`, `identification`, ...).
    pub fn records_by_kind(&self, kind: &str) -> Vec<&PsaDiagRecord> {
        if kind.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(None, None, None, None, None, Some(kind))
    }

    /// Records with an exact name (case-insensitive).
    pub fn records_by_name(&self, name: &str) -> Vec<&PsaDiagRecord> {
        let wanted = name.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.records
            .iter()
            .filter(|record| record.name.eq_ignore_ascii_case(wanted))
            .collect()
    }

    /// Records with one code (hex numeric equivalence), optionally in a
    /// single category.
    pub fn records_by_code(&self, category: Option<&str>, code: &str) -> Vec<&PsaDiagRecord> {
        if code.trim().is_empty() {
            return Vec::new();
        }
        self.lookup(category, None, None, None, Some(code), None)
    }

    /// Free-text search across category, platform, node, model, path, source
    /// file, code, name, display labels, kind/access, control lists and ioctl
    /// control codes/labels. All whitespace-separated tokens must match.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&PsaDiagRecord> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|token| token.to_ascii_lowercase())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for record in &self.records {
            let mut haystack = format!(
                "{} {} {} {} {} {} {} {} {} {} {} {} {}",
                record.category,
                record.platform,
                record.node,
                record.model,
                record.path,
                record.source_file,
                record.code,
                record.name,
                record.display_name_en,
                record.display_name_fr,
                record.kind.as_deref().unwrap_or(""),
                record.access.as_deref().unwrap_or(""),
                record.control.join(" "),
            );
            for (code, labels) in &record.controls {
                haystack.push(' ');
                haystack.push_str(code);
                for text in labels.values() {
                    haystack.push(' ');
                    haystack.push_str(text);
                }
            }
            let haystack = haystack.to_ascii_lowercase();
            if tokens.iter().all(|token| haystack.contains(token)) {
                out.push(record);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    /// Deterministic summary JSON (counts per category/platform/aggregates).
    pub fn summary_json(&self) -> Json {
        let map_json = |map: &BTreeMap<String, usize>| {
            Json::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), Json::Number(*value as f64)))
                    .collect(),
            )
        };
        let platform_categories = Json::Object(
            self.platform_categories
                .iter()
                .map(|(category, platforms)| (category.clone(), map_json(platforms)))
                .collect(),
        );
        let licenses = Json::Array(
            self.licenses
                .iter()
                .map(|license| Json::String(license.clone()))
                .collect(),
        );
        let license = if self.licenses.len() == 1 {
            self.licenses
                .iter()
                .next()
                .map_or(Json::Null, |value| Json::String(value.clone()))
        } else {
            Json::Null
        };
        let totals = |field: fn(&PsaDiagRecord) -> u32| -> usize {
            self.records.iter().map(|record| field(record) as usize).sum()
        };
        let vehicle_verified =
            !self.records.is_empty() && self.records.iter().all(|record| record.vehicle_verified);
        Json::Object(vec![
            ("schema".into(), Json::String(PSA_RE_DIAG_SCHEMA.into())),
            ("source".into(), Json::String("prototux/PSA-RE".into())),
            ("license".into(), license),
            ("licenses".into(), licenses),
            ("files".into(), Json::Number(self.file_count as f64)),
            ("records".into(), Json::Number(self.records.len() as f64)),
            ("categories".into(), map_json(&self.categories)),
            ("platforms".into(), map_json(&self.platforms)),
            ("platform_categories".into(), platform_categories),
            (
                "param_count".into(),
                Json::Number(totals(|record| record.param_count) as f64),
            ),
            (
                "result_count".into(),
                Json::Number(totals(|record| record.result_count) as f64),
            ),
            (
                "value_count".into(),
                Json::Number(totals(|record| record.value_count) as f64),
            ),
            (
                "test_count".into(),
                Json::Number(totals(|record| record.test_count) as f64),
            ),
            ("vehicle_verified".into(), Json::Bool(vehicle_verified)),
            ("read_only".into(), Json::Bool(true)),
        ])
    }
}

/// Helper for summary JSON tests / callers: stringify the catalog summary.
pub fn summary_json_string(catalog: &PsaReDiagCatalog) -> String {
    json::stringify(&catalog.summary_json())
}

fn resolve_diag_dir(root: &str) -> Option<PathBuf> {
    let path = Path::new(root);
    let child = path.join("diag");
    if child.is_dir() {
        return Some(child);
    }
    if path.is_dir() {
        let has_category_json = PSA_RE_DIAG_CATEGORIES.iter().any(|category| {
            path.join(format!("{category}.json")).is_file()
        });
        if has_category_json {
            return Some(path.to_path_buf());
        }
    }
    None
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn load_psa_re_diag_from_dir(dir: &Path) -> Result<PsaReDiagCatalog> {
    let entries =
        fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if is_json && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(Error::Protocol(format!(
            "PSA-RE diag directory has no category JSON files: {}",
            dir.display()
        )));
    }
    let within_catalog = paths.len();
    let mut records = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let parsed = parse_psa_re_diag_category_json(&text, &name)
            .map_err(|e| wrap_context(e, &path.to_string_lossy()))?;
        records.extend(parsed);
    }
    let mut catalog = PsaReDiagCatalog::from_records(records);
    catalog.file_count = within_catalog;
    Ok(catalog)
}

/// Load generated PSA-RE diag category JSON from `root` (either a
/// `psa-re-parsed` directory containing `diag/`, or the `diag/` directory).
pub fn load_psa_re_diag(root: &str) -> Result<PsaReDiagCatalog> {
    let dir = resolve_diag_dir(root).ok_or_else(|| {
        Error::Io(format!(
            "PSA-RE diag JSON directory not found under {root} (run tools/import_psa_re.py --diag first)"
        ))
    })?;
    load_psa_re_diag_from_dir(&dir)
}

/// Like [`load_psa_re_diag`], but returns `Ok(None)` when the generated
/// directory is absent (clean checkout without gitignored `data/`).
pub fn load_psa_re_diag_if_present(root: &str) -> Result<Option<PsaReDiagCatalog>> {
    match resolve_diag_dir(root) {
        None => Ok(None),
        Some(dir) => load_psa_re_diag_from_dir(&dir).map(Some),
    }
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
            "openlaunch-psa-re-diag-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    const DID_FIXTURE: &str = r#"{
      "schema": "openlaunch.psa_re_diag_import.v1",
      "category": "dids",
      "source": "prototux/PSA-RE",
      "license": "Apache-2.0",
      "read_only": true,
      "vehicle_verified": false,
      "counts_by_platform": {"AEE2001.full": 1},
      "records": [
        {
          "platform": "AEE2001.full",
          "node": "CMM",
          "model": "INJ_ZNA_K_KWP",
          "path": "AEE2001.full/CMM/INJ_ZNA_K_KWP",
          "source_file": "AEE2001.full/CMM/INJ_ZNA_K_KWP/dids/0021.yml",
          "code": "0x0021",
          "name": "VEHICLE_MILEAGE",
          "display_name_en": "Vehicle mileage",
          "display_name_fr": "Kilometrage du vehicule",
          "kind": "live",
          "access": "read",
          "length": 2,
          "param_count": 1,
          "result_count": 0,
          "value_count": 2,
          "test_count": 0,
          "license": "Apache-2.0",
          "vehicle_verified": false
        }
      ]
    }"#;

    const LID_FIXTURE: &str = r#"{
      "schema": "openlaunch.psa_re_diag_import.v1",
      "category": "lids",
      "license": "Apache-2.0",
      "vehicle_verified": false,
      "counts_by_platform": {"AEE2004.full": 1},
      "records": [
        {
          "platform": "AEE2004.full",
          "node": "BSI",
          "model": "BSI_KILO",
          "path": "AEE2004.full/BSI/BSI_KILO",
          "source_file": "AEE2004.full/BSI/BSI_KILO/lids/80.yml",
          "code": "0x80",
          "name": "IDENTIFICATION",
          "display_name_en": "ECU identification",
          "display_name_fr": "Identification du calculateur",
          "kind": "identification",
          "access": "read",
          "length": 17,
          "param_count": 4,
          "result_count": 0,
          "value_count": 32,
          "test_count": 0
        }
      ]
    }"#;

    const ROUTINE_FIXTURE: &str = r#"{
      "schema": "openlaunch.psa_re_diag_import.v1",
      "category": "routines",
      "license": "Apache-2.0",
      "vehicle_verified": false,
      "counts_by_platform": {"AEE2004.full": 1},
      "records": [
        {
          "platform": "AEE2004.full",
          "node": "BSI",
          "model": "BSI_KILO",
          "path": "AEE2004.full/BSI/BSI_KILO",
          "source_file": "AEE2004.full/BSI/BSI_KILO/routines/B9_LID.yml",
          "code": "0xB9",
          "name": "ROUTINE_B9",
          "display_name_en": "Routine B9",
          "display_name_fr": "Routine B9",
          "control": ["start", "stop"],
          "param_count": 1,
          "result_count": 1,
          "value_count": 3,
          "test_count": 0,
          "license": "Apache-2.0",
          "vehicle_verified": false
        }
      ]
    }"#;

    const IOCTL_FIXTURE: &str = r#"{
      "schema": "openlaunch.psa_re_diag_import.v1",
      "category": "ioctls",
      "license": "Apache-2.0",
      "vehicle_verified": false,
      "counts_by_platform": {"AEE2004.full": 1},
      "records": [
        {
          "platform": "AEE2004.full",
          "node": "BSI",
          "model": "BSI_KILO",
          "path": "AEE2004.full/BSI/BSI_KILO",
          "source_file": "AEE2004.full/BSI/BSI_KILO/ioctls/24_LID.yml",
          "code": "0x24",
          "name": "AIR_CONDITIONING_RELAY",
          "display_name_en": "Air conditioning relay",
          "display_name_fr": "Relais climatisation",
          "controls": {
            "0x00": {"en": "Return control to the ECU", "fr": "Rendre la main"},
            "0x01": {"en": "Activate relay"}
          },
          "param_count": 1,
          "result_count": 1,
          "value_count": 2,
          "test_count": 1,
          "license": "Apache-2.0",
          "vehicle_verified": false
        }
      ]
    }"#;

    fn write_fixture_tree(root: &Path) {
        let diag = root.join("diag");
        fs::create_dir_all(&diag).unwrap();
        fs::write(diag.join("dids.json"), DID_FIXTURE).unwrap();
        fs::write(diag.join("lids.json"), LID_FIXTURE).unwrap();
        fs::write(diag.join("routines.json"), ROUTINE_FIXTURE).unwrap();
        fs::write(diag.join("ioctls.json"), IOCTL_FIXTURE).unwrap();
        fs::write(diag.join("README.txt"), "ignored").unwrap();
    }

    #[test]
    fn parses_fixture_tree_and_exposes_lookups_and_search() {
        let root = temp_root("fixture");
        write_fixture_tree(&root);
        let catalog = load_psa_re_diag(&root.to_string_lossy()).unwrap();
        assert_eq!(catalog.file_count, 4);
        assert_eq!(catalog.len(), 4);
        assert!(!catalog.is_empty());
        assert_eq!(
            catalog.categories,
            BTreeMap::from([
                ("dids".to_string(), 1),
                ("ioctls".to_string(), 1),
                ("lids".to_string(), 1),
                ("routines".to_string(), 1),
            ])
        );
        assert_eq!(catalog.category_count("dids"), 1);
        assert_eq!(catalog.category_count("did"), 1);
        assert_eq!(catalog.category_count("unknown"), 0);
        assert_eq!(catalog.platforms.get("AEE2004.full"), Some(&3));
        assert_eq!(catalog.platforms.get("AEE2001.full"), Some(&1));
        assert_eq!(catalog.platform_count("aee2004.full"), 3);
        assert_eq!(catalog.category_platform_count("routines", "AEE2004.full"), 1);
        assert_eq!(catalog.category_platform_count("lids", "AEE2001.full"), 0);
        assert_eq!(catalog.licenses, BTreeSet::from(["Apache-2.0".to_string()]));

        // Deterministic category ordering: dids, lids, routines, ioctls.
        assert_eq!(
            catalog
                .records()
                .iter()
                .map(|record| record.category.as_str())
                .collect::<Vec<_>>(),
            vec!["dids", "lids", "routines", "ioctls"]
        );

        let did = catalog
            .lookup(Some("dids"), Some("aee2001.full"), Some("cmm"), Some("inj_zna_k_kwp"), Some("21"), Some("LIVE"))
            .into_iter()
            .next()
            .expect("fixture DID");
        assert_eq!(did.code, "0x0021");
        assert_eq!(did.code_u64(), Some(0x21));
        assert_eq!(did.name, "VEHICLE_MILEAGE");
        assert_eq!(did.display_name_for("fr"), "Kilometrage du vehicule");
        assert_eq!(did.display_name_for("en"), "Vehicle mileage");
        assert_eq!(did.display_name_for("de"), "Vehicle mileage");
        assert_eq!(did.kind.as_deref(), Some("live"));
        assert_eq!(did.access.as_deref(), Some("read"));
        assert_eq!(did.length, Some(2));
        assert_eq!(did.param_count, 1);
        assert_eq!(did.result_count, 0);
        assert_eq!(did.value_count, 2);
        assert_eq!(did.test_count, 0);
        assert!(!did.vehicle_verified);
        assert_eq!(did.path, "AEE2001.full/CMM/INJ_ZNA_K_KWP");
        assert_eq!(
            did.source_file,
            "AEE2001.full/CMM/INJ_ZNA_K_KWP/dids/0021.yml"
        );

        assert_eq!(catalog.lookup(None, None, None, None, Some("0X0021"), None).len(), 1);
        assert_eq!(catalog.lookup(None, None, None, None, Some("0x21"), None).len(), 1);
        assert_eq!(catalog.lookup(None, None, None, None, Some("0x22"), None).len(), 0);
        assert!(catalog.lookup(Some("bogus"), None, None, None, None, None).is_empty());
        assert_eq!(catalog.lookup(Some("lids"), None, None, None, None, None).len(), 1);
        assert_eq!(catalog.records_for_category("ioctl").len(), 1);
        assert_eq!(catalog.records_for_platform("AEE2004.full").len(), 3);
        assert_eq!(catalog.records_for_node("bsi").len(), 3);
        assert_eq!(catalog.records_for_model("BSI_KILO").len(), 3);
        assert_eq!(catalog.records_by_kind("identification").len(), 1);
        assert_eq!(catalog.records_by_kind("").len(), 0);
        assert_eq!(catalog.records_by_name("vehicle_mileage").len(), 1);
        assert!(catalog.records_by_name("").is_empty());
        assert_eq!(catalog.records_by_code(Some("did"), "0x0021").len(), 1);
        assert_eq!(catalog.records_by_code(None, "0x80").len(), 1);
        assert!(catalog.records_by_code(None, "").is_empty());

        let routine = catalog.records_for_category("routines")[0];
        assert_eq!(routine.control, vec!["start", "stop"]);
        assert!(routine.controls.is_empty());
        assert_eq!(routine.kind, None);
        assert_eq!(routine.length, None);
        let ioctl = catalog.records_for_category("ioctls")[0];
        assert_eq!(ioctl.controls.len(), 2);
        assert_eq!(
            ioctl.controls.get("0x00").and_then(|m| m.get("fr")).map(String::as_str),
            Some("Rendre la main")
        );
        assert_eq!(catalog.records_for_category("lids")[0].length, Some(17));

        let hits = catalog.search("vehicle mileage", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].category, "dids");
        assert_eq!(catalog.search("identif", 10).len(), 1);
        assert_eq!(catalog.search("0xb9", 10).len(), 1);
        assert_eq!(catalog.search("bsi_kilo", 10).len(), 3);
        assert_eq!(catalog.search("rendre la main", 10).len(), 1);
        assert_eq!(catalog.search("aee2004 cord", 10).len(), 0);
        assert_eq!(catalog.search("aee2004", 2).len(), 2);
        assert!(catalog.search("", 10).is_empty());
        assert!(catalog.search("bsi", 0).is_empty());

        let summary = catalog.summary_json();
        assert_eq!(
            summary.get("schema").and_then(Json::as_str),
            Some(PSA_RE_DIAG_SCHEMA)
        );
        assert_eq!(summary.get("license").and_then(Json::as_str), Some("Apache-2.0"));
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("records").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("param_count").and_then(Json::as_u32), Some(7));
        assert_eq!(summary.get("result_count").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("value_count").and_then(Json::as_u32), Some(39));
        assert_eq!(summary.get("test_count").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(summary.get("read_only"), Some(&Json::Bool(true)));
        let categories = summary.get("categories").unwrap();
        assert_eq!(categories.get("dids").and_then(Json::as_u32), Some(1));
        assert_eq!(categories.get("ioctls").and_then(Json::as_u32), Some(1));
        let platform_categories = summary.get("platform_categories").unwrap();
        assert_eq!(
            platform_categories
                .get("lids")
                .and_then(|v| v.get("AEE2004.full"))
                .and_then(Json::as_u32),
            Some(1)
        );
        assert!(summary_json_string(&catalog).contains("\"records\":4"));
        let record_json = json::stringify(&did.to_json());
        assert!(record_json.contains("\"code\":\"0x0021\""));
        assert!(record_json.contains("\"length\":2"));
        assert!(record_json.contains("\"vehicle_verified\":false"));

        // Deterministic repeat load and direct diag/ directory load.
        let again = load_psa_re_diag(&root.to_string_lossy()).unwrap();
        assert_eq!(catalog, again);
        let direct = load_psa_re_diag(&root.join("diag").to_string_lossy()).unwrap();
        assert_eq!(catalog, direct);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_malformed_schema_json_and_records() {
        assert!(parse_psa_re_diag_category_json("not json", "bad").is_err());
        assert!(parse_psa_re_diag_category_json("[]", "bad").is_err());
        assert!(parse_psa_re_diag_category_json("{}", "bad").is_err());
        let base = DID_FIXTURE.replace("openlaunch.psa_re_diag_import.v1", "wrong");
        assert!(parse_psa_re_diag_category_json(&base, "bad").is_err());
        let bad_category = DID_FIXTURE.replace("\"category\": \"dids\"", "\"category\": \"bogus\"");
        assert!(parse_psa_re_diag_category_json(&bad_category, "bad").is_err());
        let singular = DID_FIXTURE.replace("\"category\": \"dids\"", "\"category\": \"did\"");
        assert!(parse_psa_re_diag_category_json(&singular, "bad").is_err());
        let wrong_counts = DID_FIXTURE.replace("\"AEE2001.full\": 1", "\"AEE2001.full\": 2");
        assert!(parse_psa_re_diag_category_json(&wrong_counts, "bad").is_err());
        let no_counts = DID_FIXTURE.replace("\"counts_by_platform\": {\"AEE2001.full\": 1},", "");
        assert!(parse_psa_re_diag_category_json(&no_counts, "bad").is_err());
        let bad_counts_type = DID_FIXTURE.replace("\"AEE2001.full\": 1", "\"AEE2001.full\": \"one\"");
        assert!(parse_psa_re_diag_category_json(&bad_counts_type, "bad").is_err());
        let bad_records = DID_FIXTURE.replace("\"records\": [", "\"records\": \"no\", \"ignored\": [");
        assert!(parse_psa_re_diag_category_json(&bad_records, "bad").is_err());
        let no_records = DID_FIXTURE.replace(
            r#""records": [
        {
          "platform": "AEE2001.full",
          "node": "CMM",
          "model": "INJ_ZNA_K_KWP",
          "path": "AEE2001.full/CMM/INJ_ZNA_K_KWP",
          "source_file": "AEE2001.full/CMM/INJ_ZNA_K_KWP/dids/0021.yml",
          "code": "0x0021",
          "name": "VEHICLE_MILEAGE",
          "display_name_en": "Vehicle mileage",
          "display_name_fr": "Kilometrage du vehicule",
          "kind": "live",
          "access": "read",
          "length": 2,
          "param_count": 1,
          "result_count": 0,
          "value_count": 2,
          "test_count": 0,
          "license": "Apache-2.0",
          "vehicle_verified": false
        }
      ]"#,
            r#""records": []"#,
        );
        assert!(parse_psa_re_diag_category_json(&no_records, "bad").is_err());

        let mutate = |from: &str, to: &str| {
            let doc = DID_FIXTURE.replace(from, to);
            parse_psa_re_diag_category_json(&doc, "bad")
        };
        assert!(mutate(r#""code": "0x0021""#, r#""code": "not-hex""#).is_err());
        assert!(mutate(r#""code": "0x0021""#, r#""code": ""#).is_err());
        assert!(mutate(r#""code": "0x0021""#, r#""code": 33"#).is_err());
        assert!(mutate(r#""name": "VEHICLE_MILEAGE""#, r#""name": """#).is_err());
        assert!(mutate(r#""name": "VEHICLE_MILEAGE""#, r#""name": 5"#).is_err());
        assert!(mutate(r#""display_name_fr": "Kilometrage du vehicule""#, r#""display_name_fr": """#).is_err());
        assert!(mutate(r#""node": "CMM""#, r#""node": "CMM", "bogus": 1"#).is_err());
        assert!(mutate(r#""length": 2"#, r#""length": -1"#).is_err());
        assert!(mutate(r#""length": 2"#, r#""length": "two""#).is_err());
        assert!(mutate(r#""param_count": 1"#, r#""param_count": -1"#).is_err());
        assert!(mutate(r#""param_count": 1"#, r#""param_count": "1""#).is_err());
        assert!(mutate(r#""kind": "live""#, r#""kind": """#).is_err());
        assert!(mutate(r#""vehicle_verified": false"#, r#""vehicle_verified": "no""#).is_err());
        assert!(mutate(r#""license": "Apache-2.0""#, r#""license": 5"#).is_err());
        assert!(mutate(r#""param_count": 1"#, r#""param_count": 1, "control": "start""#).is_err());
        assert!(mutate(r#""param_count": 1"#, r#""param_count": 1, "control": [""]"#).is_err());

        let bad_controls = IOCTL_FIXTURE.replace(
            r#""controls": {
            "0x00": {"en": "Return control to the ECU", "fr": "Rendre la main"},
            "0x01": {"en": "Activate relay"}
          },"#,
            r#""controls": {"0x00": {}},"#,
        );
        assert!(parse_psa_re_diag_category_json(&bad_controls, "bad").is_err());
        let bad_controls_type = IOCTL_FIXTURE.replace(
            r#""controls": {
            "0x00": {"en": "Return control to the ECU", "fr": "Rendre la main"},
            "0x01": {"en": "Activate relay"}
          },"#,
            r#""controls": ["0x00"],"#,
        );
        assert!(parse_psa_re_diag_category_json(&bad_controls_type, "bad").is_err());

        // Empty records with matching empty counts is structurally valid.
        let empty = DID_FIXTURE.replace("\"AEE2001.full\": 1", "");
        let stripped_records = empty
            .split_once("\"records\": [")
            .map(|(head, _)| format!("{head}\"records\": []\n}}"))
            .unwrap();
        assert!(parse_psa_re_diag_category_json(&stripped_records, "ok")
            .unwrap()
            .is_empty());

        // Loader missing/empty/malformed behavior.
        let root = temp_root("errors");
        let missing = root.join("missing");
        let missing_str = missing.to_string_lossy().to_string();
        assert!(matches!(load_psa_re_diag(&missing_str), Err(Error::Io(_))));
        assert_eq!(load_psa_re_diag_if_present(&missing_str).unwrap(), None);
        let empty_root = temp_root("empty");
        assert_eq!(
            load_psa_re_diag_if_present(&empty_root.to_string_lossy()).unwrap(),
            None
        );
        let empty_diag = empty_root.join("diag");
        fs::create_dir_all(&empty_diag).unwrap();
        assert!(matches!(
            load_psa_re_diag(&empty_root.to_string_lossy()),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            load_psa_re_diag_if_present(&empty_root.to_string_lossy()),
            Err(Error::Protocol(_))
        ));
        let bad_root = temp_root("badjson");
        let bad_diag = bad_root.join("diag");
        fs::create_dir_all(&bad_diag).unwrap();
        fs::write(bad_diag.join("dids.json"), "{not json").unwrap();
        assert!(load_psa_re_diag(&bad_root.to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&empty_root);
        let _ = fs::remove_dir_all(&bad_root);
    }

    #[test]
    fn real_data_smoke_exact_counts_and_samples() {
        let mut found = None;
        for base in [
            "../../data/stellantis/psa-re-parsed",
            "data/stellantis/psa-re-parsed",
            "../data/stellantis/psa-re-parsed",
            "../../../data/stellantis/psa-re-parsed",
        ] {
            if let Some(catalog) = load_psa_re_diag_if_present(base)
                .unwrap_or_else(|e| panic!("load generated PSA-RE diag JSON under {base}: {e}"))
            {
                found = Some((base, catalog));
                break;
            }
        }
        let Some((base, catalog)) = found else {
            eprintln!(
                "psa_re_diag real-data smoke skipped: generated diag/ dir missing (run tools/import_psa_re.py --diag)"
            );
            return;
        };
        assert_eq!(catalog.file_count, 4, "4 category JSON files under {base}");
        assert_eq!(catalog.len(), 20513);
        assert_eq!(catalog.categories["dids"], 11938);
        assert_eq!(catalog.categories["lids"], 4215);
        assert_eq!(catalog.categories["routines"], 1472);
        assert_eq!(catalog.categories["ioctls"], 2888);
        assert_eq!(
            catalog.platform_categories["dids"],
            BTreeMap::from([
                ("AEE2001.full".to_string(), 1usize),
                ("AEE2004.ev".to_string(), 729),
                ("AEE2004.full".to_string(), 233),
                ("AEE2010.eco".to_string(), 307),
                ("AEE2010.ev".to_string(), 5779),
                ("AEE2010.full".to_string(), 3164),
                ("FIAT.full".to_string(), 1725),
            ])
        );
        assert_eq!(
            catalog.platform_categories["lids"],
            BTreeMap::from([
                ("AEE2001.full".to_string(), 146usize),
                ("AEE2004.ev".to_string(), 884),
                ("AEE2004.full".to_string(), 1222),
                ("AEE2010.eco".to_string(), 110),
                ("AEE2010.ev".to_string(), 197),
                ("AEE2010.full".to_string(), 165),
                ("FIAT.full".to_string(), 490),
                ("MMC.full".to_string(), 966),
                ("TOYOTA.full".to_string(), 35),
            ])
        );
        assert_eq!(
            catalog.platform_categories["ioctls"],
            BTreeMap::from([
                ("AEE2001.full".to_string(), 59usize),
                ("AEE2004.ev".to_string(), 550),
                ("AEE2004.full".to_string(), 758),
                ("AEE2010.eco".to_string(), 45),
                ("AEE2010.ev".to_string(), 384),
                ("AEE2010.full".to_string(), 406),
                ("FIAT.full".to_string(), 419),
                ("MMC.full".to_string(), 243),
                ("TOYOTA.full".to_string(), 24),
            ])
        );
        assert_eq!(catalog.platforms.len(), 9);
        assert_eq!(catalog.platforms.values().sum::<usize>(), 20513);
        assert_eq!(catalog.licenses, BTreeSet::from(["Apache-2.0".to_string()]));
        assert!(catalog.records.iter().all(|r| !r.vehicle_verified));
        assert!(catalog.records.iter().all(|r| r.license == "Apache-2.0"));

        let did = catalog
            .lookup(
                Some("dids"),
                Some("AEE2001.full"),
                Some("CMM"),
                Some("INJ_ZNA_K_KWP"),
                Some("0x0021"),
                Some("live"),
            )
            .into_iter()
            .next()
            .expect("real DID 0x0021");
        assert_eq!(did.code, "0x0021");
        assert_eq!(did.name, "VEHICLE_MILEAGE");
        assert_eq!(did.display_name_en, "Vehicle mileage");
        assert_eq!(did.display_name_fr, "Kilométrage du véhicule");
        assert_eq!(did.access.as_deref(), Some("read"));
        assert_eq!(did.length, Some(2));
        assert_eq!(did.param_count, 1);
        assert_eq!(did.value_count, 0);
        assert_eq!(
            did.source_file,
            "AEE2001.full/CMM/INJ_ZNA_K_KWP/dids/0021.yml"
        );

        let lid = catalog
            .lookup(
                Some("lids"),
                Some("AEE2001.full"),
                Some("CMM"),
                Some("DCN2"),
                Some("0x80"),
                Some("identification"),
            )
            .into_iter()
            .next()
            .expect("real LID 0x80");
        assert_eq!(lid.name, "IDENTIFICATION");
        assert_eq!(
            lid.display_name_en,
            "ECU identification (part numbers, versions)"
        );
        assert_eq!(
            lid.display_name_fr,
            "Identification du calculateur (références, versions)"
        );
        assert_eq!(lid.access.as_deref(), Some("read"));
        assert_eq!(lid.length, Some(17));
        assert_eq!(lid.param_count, 4);
        assert_eq!(lid.value_count, 32);
        assert_eq!(lid.source_file, "AEE2001.full/CMM/DCN2/lids/80.yml");

        let routine = catalog
            .records_by_code(Some("routines"), "0xB9")
            .into_iter()
            .find(|r| r.platform == "AEE2001.full" && r.model == "DCN2")
            .expect("real routine 0xB9");
        assert_eq!(routine.name, "ROUTINE_B9");
        assert_eq!(routine.display_name_en, "ROUTINE_B9");
        assert_eq!(routine.control, vec!["start"]);
        assert_eq!(routine.param_count, 1);
        assert_eq!(routine.result_count, 1);
        assert_eq!(routine.value_count, 3);
        assert_eq!(
            routine.source_file,
            "AEE2001.full/CMM/DCN2/routines/B9_LID.yml"
        );

        let ioctl = catalog
            .lookup(
                Some("ioctls"),
                Some("AEE2001.full"),
                Some("CMM"),
                Some("DCN2"),
                Some("0x24"),
                None,
            )
            .into_iter()
            .next()
            .expect("real ioctl 0x24");
        assert_eq!(ioctl.name, "AIR_CONDITIONING_RELAY");
        assert_eq!(ioctl.display_name_en, "Air conditioning relay");
        assert_eq!(ioctl.display_name_fr, "Relais climatisation");
        assert_eq!(ioctl.param_count, 1);
        assert_eq!(ioctl.result_count, 1);
        assert_eq!(ioctl.value_count, 2);
        assert_eq!(ioctl.test_count, 1);
        assert_eq!(
            ioctl.source_file,
            "AEE2001.full/CMM/DCN2/ioctls/24_LID.yml"
        );

        let with_controls = catalog
            .records_by_code(Some("ioctls"), "0x5011")
            .into_iter()
            .find(|r| r.controls.contains_key("0x00"))
            .expect("real ioctl with controls");
        assert_eq!(with_controls.name, "IO_CONTROL_5011");
        assert_eq!(
            with_controls
                .controls
                .get("0x00")
                .and_then(|labels| labels.get("en"))
                .map(String::as_str),
            Some("Return control to the ECU")
        );
        assert_eq!(with_controls.controls.len(), 2);

        assert_eq!(catalog.records_by_kind("live").len(), 8242 + 1691);
        assert_eq!(catalog.records_by_kind("identification").len(), 869 + 448);
        assert_eq!(
            catalog
                .records_for_platform("AEE2010.ev")
                .into_iter()
                .filter(|r| r.category == "dids")
                .count(),
            5779
        );
        assert!(!catalog.search("vehicle mileage", 5).is_empty());
        assert!(!catalog.search("routine_b9", 5).is_empty());

        let summary = catalog.summary_json();
        assert_eq!(summary.get("schema").and_then(Json::as_str), Some(PSA_RE_DIAG_SCHEMA));
        assert_eq!(summary.get("license").and_then(Json::as_str), Some("Apache-2.0"));
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("records").and_then(Json::as_u32), Some(20513));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(summary.get("param_count").and_then(Json::as_u32), Some(61165));
        assert_eq!(summary.get("result_count").and_then(Json::as_u32), Some(5896));
        assert_eq!(summary.get("value_count").and_then(Json::as_u32), Some(81562));
        assert_eq!(summary.get("test_count").and_then(Json::as_u32), Some(4141));
        eprintln!(
            "psa_re_diag real smoke ({base}): files={} records={} categories={:?}",
            catalog.file_count,
            catalog.len(),
            catalog.categories
        );
    }
}
