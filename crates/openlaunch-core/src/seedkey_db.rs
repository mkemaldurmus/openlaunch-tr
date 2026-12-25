//! Seed-key and BMW diagnostic reference indexes (WP10 lane `wp10-seedkey-db`).
//!
//! Offline, std-only parsers for the local `data/staged/seedkey_and_routines/`
//! corpus:
//!
//! * `unlock-ecu/UnlockECU/db.json` – 3,039 seed-key definitions with
//!   ECU name, aliases, access level, seed/key lengths, provider, origin and
//!   provider parameters ([`UnlockEcuDb`], [`lookup_ecu`],
//!   [`providers_summary`]).
//! * `unlock-ecu/UnlockECU/UnlockECU/Security/*.cs` – metadata index only
//!   (class/provider name, base class, doc summary, references, flags, using
//!   namespaces); no C# algorithm code is copied into the crate
//!   ([`ProviderIndex`], [`load_security_providers`]).
//! * `psa-seedkey-algorithm/ECU_KEYS.md` – PSA/Stellantis 2-byte ECU keys
//!   grouped by ECU family ([`PsaKeyCatalog`]).
//! * `beemuu/src/js/signal_index.json` – BMW community OBD/DID/local signal
//!   definitions ([`BeemuuSignalIndex`]).
//! * `beemuu/research/bmw_diag_dim01_dtcs.md` – 213 BMW hex DTC research
//!   entries with forum source/URL/confidence ([`BeemuuDtc`]).
//! * `ford_seedkey_jjtech_gist.py` – reference metadata for the Ford
//!   legacy LFSR / modern HMAC-SHA1 0x27 gist ([`FordReference`]); the gist
//!   has no license file, so its license is recorded as `"unspecified"`.
//!
//! Provenance is mandatory on every record and every JSON output:
//! `source` (exact local path), `license` (known or `"unspecified"`),
//! `confidence` (one of `oem_manual`, `multi_source_confirmed`,
//! `forum_reported`, `imported_unverified`) and `vehicle_verified: false`
//! always. Conflicting/duplicate rows are preserved rather than
//! overwritten; no row or field is invented. `seedkey.rs` and `sa2.rs` are
//! intentionally untouched.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Canonical sources, licenses and provenance
// ---------------------------------------------------------------------------

pub const SRC_SEEDKEY_ROOT: &str = "data/staged/seedkey_and_routines";
pub const SRC_UNLOCKECU_DB: &str =
    "data/staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json";
pub const SRC_UNLOCKECU_SECURITY_DIR: &str =
    "data/staged/seedkey_and_routines/unlock-ecu/UnlockECU/UnlockECU/Security";
pub const SRC_PSA_KEYS: &str =
    "data/staged/seedkey_and_routines/psa-seedkey-algorithm/ECU_KEYS.md";
pub const SRC_BEEMUU_ROOT: &str = "data/staged/seedkey_and_routines/beemuu";
pub const SRC_BEEMUU_SIGNALS: &str =
    "data/staged/seedkey_and_routines/beemuu/src/js/signal_index.json";
pub const SRC_BEEMUU_DTCS: &str =
    "data/staged/seedkey_and_routines/beemuu/research/bmw_diag_dim01_dtcs.md";
pub const SRC_FORD_GIST: &str =
    "data/staged/seedkey_and_routines/ford_seedkey_jjtech_gist.py";

pub const UPSTREAM_UNLOCKECU: &str = "https://github.com/jglim/UnlockECU";
pub const UPSTREAM_PSA: &str = "https://github.com/ludwig-v/psa-seedkey-algorithm";
pub const UPSTREAM_BEEMUU: &str = "https://github.com/ohgeeceee/beemuu";

pub const LICENSE_MIT: &str = "MIT";
pub const LICENSE_GPL3: &str = "GPL-3.0";
pub const LICENSE_UNSPECIFIED: &str = "unspecified";

pub const CONFIDENCE_OEM_MANUAL: &str = "oem_manual";
pub const CONFIDENCE_MULTI_SOURCE_CONFIRMED: &str = "multi_source_confirmed";
pub const CONFIDENCE_FORUM_REPORTED: &str = "forum_reported";
pub const CONFIDENCE_IMPORTED_UNVERIFIED: &str = "imported_unverified";

/// Allowed provenance confidence tiers (exactly these four strings).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    OemManual,
    MultiSourceConfirmed,
    ForumReported,
    ImportedUnverified,
}

impl Confidence {
    pub const ALL: [Confidence; 4] = [
        Confidence::OemManual,
        Confidence::MultiSourceConfirmed,
        Confidence::ForumReported,
        Confidence::ImportedUnverified,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Confidence::OemManual => CONFIDENCE_OEM_MANUAL,
            Confidence::MultiSourceConfirmed => CONFIDENCE_MULTI_SOURCE_CONFIRMED,
            Confidence::ForumReported => CONFIDENCE_FORUM_REPORTED,
            Confidence::ImportedUnverified => CONFIDENCE_IMPORTED_UNVERIFIED,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|confidence| confidence.as_str() == text)
    }
}

impl std::fmt::Display for Confidence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Mandatory provenance carried by every record and serialized into every
/// JSON output. `vehicle_verified` is always `false` (no hardware proof).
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
        Self {
            source: source.into(),
            license: license.into(),
            confidence,
            vehicle_verified: false,
        }
    }

    /// Always `false`: records are reference data, never vehicle-verified.
    pub fn vehicle_verified(&self) -> bool {
        self.vehicle_verified
    }

    fn push_json_fields(&self, out: &mut Vec<(String, Json)>) {
        out.push(("source".into(), Json::String(self.source.clone())));
        out.push(("license".into(), Json::String(self.license.clone())));
        out.push((
            "confidence".into(),
            Json::String(self.confidence.as_str().into()),
        ));
        out.push(("vehicle_verified".into(), Json::Bool(false)));
    }

    /// Provenance-only JSON object (used inside `sources` arrays).
    pub fn to_json_object(&self) -> Json {
        let mut fields = Vec::new();
        self.push_json_fields(&mut fields);
        Json::Object(fields)
    }
}

fn json_with_provenance(provenance: &Provenance, mut rest: Vec<(String, Json)>) -> Json {
    let mut fields = Vec::new();
    provenance.push_json_fields(&mut fields);
    fields.append(&mut rest);
    Json::Object(fields)
}

// ---------------------------------------------------------------------------
// Small std-only helpers
// ---------------------------------------------------------------------------

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

fn protocol_context(err: Error, context: &str) -> Error {
    match err {
        Error::Protocol(msg) => Error::Protocol(format!("{context}: {msg}")),
        other => other,
    }
}

fn json_require_string(obj: &Json, key: &str, context: &str) -> Result<String> {
    obj.get(key)
        .and_then(Json::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing string field '{key}'")))
}

fn json_require_nonempty_string(obj: &Json, key: &str, context: &str) -> Result<String> {
    let value = json_require_string(obj, key, context)?;
    if value.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "{context}: field '{key}' must not be empty"
        )));
    }
    Ok(value)
}

fn json_optional_string(obj: &Json, key: &str, context: &str) -> Result<Option<String>> {
    match obj.get(key) {
        None => Ok(None),
        Some(Json::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(Error::Protocol(format!(
            "{context}: field '{key}' must be a string"
        ))),
    }
}

fn json_require_u32(obj: &Json, key: &str, context: &str) -> Result<u32> {
    obj.get(key).and_then(Json::as_u32).ok_or_else(|| {
        Error::Protocol(format!(
            "{context}: field '{key}' must be a non-negative integer"
        ))
    })
}

fn json_require_f64(obj: &Json, key: &str, context: &str) -> Result<f64> {
    obj.get(key)
        .and_then(Json::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            Error::Protocol(format!("{context}: field '{key}' must be a finite number"))
        })
}

fn json_number(value: usize) -> Json {
    Json::Number(value as f64)
}

fn json_string_array(items: &[String]) -> Json {
    Json::Array(items.iter().cloned().map(Json::String).collect())
}

fn json_u32_array(items: &[u32]) -> Json {
    Json::Array(items.iter().map(|v| Json::Number(*v as f64)).collect())
}

fn json_usize_array(items: &[usize]) -> Json {
    Json::Array(items.iter().map(|v| Json::Number(*v as f64)).collect())
}

fn json_optional_string_value(value: Option<&str>) -> Json {
    match value {
        Some(s) => Json::String(s.to_string()),
        None => Json::Null,
    }
}

fn json_counts(map: &BTreeMap<String, usize>) -> Json {
    Json::Object(
        map.iter()
            .map(|(key, value)| (key.clone(), json_number(*value)))
            .collect(),
    )
}

fn contains_casefold(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

// ---------------------------------------------------------------------------
// UnlockECU db.json parser, lookup and provider summaries
// ---------------------------------------------------------------------------

/// One parameter row from an UnlockECU definition. Fields are optional
/// because one real record (`ESP9_212_EXPERIMENTAL`) carries `[{}]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedKeyParam {
    pub key: Option<String>,
    pub value: Option<String>,
    pub data_type: Option<String>,
}

impl SeedKeyParam {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "key".into(),
                json_optional_string_value(self.key.as_deref()),
            ),
            (
                "value".into(),
                json_optional_string_value(self.value.as_deref()),
            ),
            (
                "data_type".into(),
                json_optional_string_value(self.data_type.as_deref()),
            ),
        ])
    }
}

/// One seed-key definition row from `UnlockECU/db.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedKeyEntry {
    pub ecu_name: String,
    pub aliases: Vec<String>,
    pub access_level: u32,
    pub seed_length: usize,
    pub key_length: usize,
    pub provider: String,
    pub origin: String,
    pub parameters: Vec<SeedKeyParam>,
    pub provenance: Provenance,
}

impl SeedKeyEntry {
    pub fn to_json(&self) -> Json {
        let parameters = Json::Array(self.parameters.iter().map(SeedKeyParam::to_json).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                ("ecu_name".into(), Json::String(self.ecu_name.clone())),
                ("aliases".into(), json_string_array(&self.aliases)),
                (
                    "access_level".into(),
                    Json::Number(self.access_level as f64),
                ),
                (
                    "seed_length".into(),
                    json_number(self.seed_length),
                ),
                ("key_length".into(), json_number(self.key_length)),
                ("provider".into(), Json::String(self.provider.clone())),
                ("origin".into(), Json::String(self.origin.clone())),
                ("parameters".into(), parameters),
            ],
        )
    }
}

/// Parsed `UnlockECU/db.json` document, preserving source order and
/// duplicate rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnlockEcuDb {
    pub entries: Vec<SeedKeyEntry>,
}

impl UnlockEcuDb {
    pub fn parse(input: &str) -> Result<Self> {
        parse_unlockecu_db(input)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        load_unlockecu_db(path)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

pub fn parse_unlockecu_db(input: &str) -> Result<UnlockEcuDb> {
    let root = json::parse(strip_bom(input))
        .map_err(|err| protocol_context(err, "unlockecu db"))?;
    let items = root.as_array().ok_or_else(|| {
        Error::Protocol("unlockecu db: root must be a JSON array of ECU definitions".into())
    })?;
    let mut entries = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let context = format!("unlockecu db entry {idx}");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{context}: entry must be a JSON object"
            )));
        }
        let ecu_name = json_require_nonempty_string(item, "EcuName", &context)?;
        let aliases_json = item
            .get("Aliases")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Protocol(format!("{context}: missing array field 'Aliases'")))?;
        let mut aliases = Vec::with_capacity(aliases_json.len());
        for (alias_idx, alias) in aliases_json.iter().enumerate() {
            let alias = alias.as_str().ok_or_else(|| {
                Error::Protocol(format!(
                    "{context}: Aliases[{alias_idx}] must be a string"
                ))
            })?;
            aliases.push(alias.to_string());
        }
        let access_level = json_require_u32(item, "AccessLevel", &context)?;
        let seed_length = json_require_u32(item, "SeedLength", &context)? as usize;
        if seed_length == 0 {
            return Err(Error::Protocol(format!(
                "{context}: SeedLength must be greater than zero"
            )));
        }
        let key_length = json_require_u32(item, "KeyLength", &context)? as usize;
        if key_length == 0 {
            return Err(Error::Protocol(format!(
                "{context}: KeyLength must be greater than zero"
            )));
        }
        let provider = json_require_nonempty_string(item, "Provider", &context)?;
        let origin = json_require_nonempty_string(item, "Origin", &context)?;
        let params_json = item
            .get("Parameters")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Protocol(format!("{context}: missing array field 'Parameters'")))?;
        let mut parameters = Vec::with_capacity(params_json.len());
        for (param_idx, param) in params_json.iter().enumerate() {
            let pctx = format!("{context}: Parameters[{param_idx}]");
            if param.as_object().is_none() {
                return Err(Error::Protocol(format!(
                    "{pctx}: parameter must be a JSON object"
                )));
            }
            parameters.push(SeedKeyParam {
                key: json_optional_string(param, "Key", &pctx)?,
                value: json_optional_string(param, "Value", &pctx)?,
                data_type: json_optional_string(param, "DataType", &pctx)?,
            });
        }
        entries.push(SeedKeyEntry {
            ecu_name,
            aliases,
            access_level,
            seed_length,
            key_length,
            provider,
            origin,
            parameters,
            provenance: Provenance::new(
                SRC_UNLOCKECU_DB,
                LICENSE_MIT,
                Confidence::ImportedUnverified,
            ),
        });
    }
    Ok(UnlockEcuDb { entries })
}

pub fn load_unlockecu_db(path: impl AsRef<Path>) -> Result<UnlockEcuDb> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_unlockecu_db(&text)
        .map_err(|err| protocol_context(err, &format!("{}", path.display())))
}

/// Exact, case-insensitive lookup by ECU name or alias. Duplicate and
/// conflicting definitions are all returned in source order.
pub fn lookup_ecu<'a>(db: &'a UnlockEcuDb, query: &str) -> Vec<&'a SeedKeyEntry> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    db.entries
        .iter()
        .filter(|entry| {
            entry.ecu_name.eq_ignore_ascii_case(query)
                || entry.aliases.iter().any(|a| a.eq_ignore_ascii_case(query))
        })
        .collect()
}

/// Case-insensitive substring search over ECU name, aliases, provider and
/// origin. An empty filter returns every entry.
pub fn search_ecu<'a>(db: &'a UnlockEcuDb, filter: &str) -> Vec<&'a SeedKeyEntry> {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return db.entries.iter().collect();
    }
    db.entries
        .iter()
        .filter(|entry| {
            contains_casefold(&entry.ecu_name, &filter)
                || contains_casefold(&entry.provider, &filter)
                || contains_casefold(&entry.origin, &filter)
                || entry
                    .aliases
                    .iter()
                    .any(|alias| contains_casefold(alias, &filter))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// UnlockECU Security/*.cs provider metadata index
// ---------------------------------------------------------------------------

/// Metadata for one `Security/*.cs` file. Only class/provider names, doc
/// summaries, comments/references and `using` namespaces are indexed; the
/// C# algorithm bodies are not copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityProviderRef {
    pub file: String,
    pub class_name: String,
    pub base_class: Option<String>,
    pub provider_name: Option<String>,
    pub summary: Option<String>,
    pub references: Vec<String>,
    pub flags: Vec<String>,
    pub using_namespaces: Vec<String>,
    pub external_libraries: Vec<String>,
    pub provenance: Provenance,
}

impl SecurityProviderRef {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("file".into(), Json::String(self.file.clone())),
                ("class_name".into(), Json::String(self.class_name.clone())),
                (
                    "base_class".into(),
                    json_optional_string_value(self.base_class.as_deref()),
                ),
                (
                    "provider_name".into(),
                    json_optional_string_value(self.provider_name.as_deref()),
                ),
                (
                    "summary".into(),
                    json_optional_string_value(self.summary.as_deref()),
                ),
                ("references".into(), json_string_array(&self.references)),
                ("flags".into(), json_string_array(&self.flags)),
                (
                    "using_namespaces".into(),
                    json_string_array(&self.using_namespaces),
                ),
                (
                    "external_libraries".into(),
                    json_string_array(&self.external_libraries),
                ),
            ],
        )
    }
}

/// Indexed `Security/*.cs` files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderIndex {
    pub providers: Vec<SecurityProviderRef>,
}

impl ProviderIndex {
    pub fn len(&self) -> usize {
        self.providers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    /// Find a provider implementation by class name or extracted
    /// `GetProviderName()` literal.
    pub fn find(&self, name: &str) -> Option<&SecurityProviderRef> {
        self.providers.iter().find(|provider| {
            provider.class_name.eq_ignore_ascii_case(name)
                || provider
                    .provider_name
                    .as_deref()
                    .is_some_and(|provider_name| provider_name.eq_ignore_ascii_case(name))
        })
    }
}

fn strip_csharp_line_comment(line: &str) -> &str {
    match line.find("//") {
        Some(pos) => &line[..pos],
        None => line,
    }
}

fn extract_csharp_class(input: &str) -> Option<(String, Option<String>)> {
    for raw_line in input.lines() {
        let line = strip_csharp_line_comment(raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(pos) = trimmed.find("class ") else {
            continue;
        };
        let before = &trimmed[..pos];
        if !before.is_empty() && !before.ends_with(' ') && !before.ends_with('\t') {
            continue;
        }
        let rest = trimmed[pos + "class ".len()..].trim_start();
        let name_end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..name_end];
        if name.is_empty()
            || !name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        {
            continue;
        }
        let after = &rest[name_end..];
        let base_class = after
            .trim_start()
            .strip_prefix(':')
            .map(|base| {
                let base = base.trim_start();
                let end = base
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
                    .unwrap_or(base.len());
                base[..end].to_string()
            })
            .filter(|base| !base.is_empty());
        return Some((name.to_string(), base_class));
    }
    None
}

fn extract_csharp_provider_name(input: &str) -> Option<String> {
    let pos = input.find("GetProviderName")?;
    let after = &input[pos..];
    let ret_pos = after.find("return")?;
    let rest = &after[ret_pos + "return".len()..];
    let q1 = rest.find('"')?;
    let rest = &rest[q1 + 1..];
    let q2 = rest.find('"')?;
    Some(rest[..q2].to_string())
}

fn extract_xml_summary(input: &str) -> Option<String> {
    let start = input.find("<summary>")? + "<summary>".len();
    let rest = &input[start..];
    let end = rest.find("</summary>")?;
    let mut lines = Vec::new();
    for line in rest[..end].lines() {
        let line = line.trim().trim_start_matches('/').trim();
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn extract_urls(text: &str) -> Vec<String> {
    let mut urls = BTreeSet::new();
    let mut index = 0usize;
    while index < text.len() {
        let rest = &text[index..];
        if rest.starts_with("https://") || rest.starts_with("http://") {
            let mut end = index;
            for ch in text[index..].chars() {
                if ch.is_whitespace()
                    || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
                {
                    break;
                }
                end += ch.len_utf8();
            }
            let mut url = &text[index..end];
            while url.ends_with('.') {
                url = &url[..url.len() - 1];
            }
            if !url.is_empty() {
                urls.insert(url.to_string());
            }
            index = end.max(index + 1);
        } else {
            let ch = rest.chars().next().expect("non-empty slice");
            index += ch.len_utf8();
        }
    }
    urls.into_iter().collect()
}

fn csharp_comment_text(input: &str) -> String {
    let mut out = String::new();
    for line in input.lines() {
        if let Some(pos) = line.find("//") {
            out.push_str(&line[pos + 2..]);
            out.push('\n');
        }
    }
    out
}

/// Parse metadata from one C# security provider source file.
pub fn parse_security_provider_cs(file_name: &str, input: &str) -> Result<SecurityProviderRef> {
    let file_name = file_name.trim();
    if file_name.is_empty() {
        return Err(Error::Protocol(
            "security provider: empty source file name".into(),
        ));
    }
    let text = strip_bom(input);
    let (class_name, base_class) = extract_csharp_class(text).ok_or_else(|| {
        Error::Protocol(format!(
            "security provider {file_name}: no class declaration found"
        ))
    })?;
    let provider_name = extract_csharp_provider_name(text);
    let summary = extract_xml_summary(text);
    let references = extract_urls(text);
    let comments = csharp_comment_text(text).to_lowercase();
    let mut flags = Vec::new();
    if comments.contains("experimental") {
        flags.push("experimental".to_string());
    }
    if comments.contains("unverified") || comments.contains("not verified") {
        flags.push("unverified".to_string());
    }
    if comments.contains("unofficial") {
        flags.push("unofficial".to_string());
    }
    let mut using_set = BTreeSet::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("using ") {
            if let Some(ns) = rest.strip_suffix(';') {
                let ns = ns.trim();
                if !ns.is_empty() {
                    using_set.insert(ns.to_string());
                }
            }
        }
    }
    let using_namespaces: Vec<String> = using_set.into_iter().collect();
    let mut library_set = BTreeSet::new();
    for ns in &using_namespaces {
        if ns.starts_with("Org.BouncyCastle") {
            library_set.insert("BouncyCastle".to_string());
        }
        if ns.starts_with("System.Security.Cryptography") {
            library_set.insert("System.Security.Cryptography".to_string());
        }
    }
    let external_libraries: Vec<String> = library_set.into_iter().collect();
    let source = format!("{SRC_UNLOCKECU_SECURITY_DIR}/{file_name}");
    Ok(SecurityProviderRef {
        file: file_name.to_string(),
        class_name,
        base_class,
        provider_name,
        summary,
        references,
        flags,
        using_namespaces,
        external_libraries,
        provenance: Provenance::new(source, LICENSE_MIT, Confidence::ImportedUnverified),
    })
}

/// Load and index all `.cs` files under a `Security/` directory in filename
/// order.
pub fn load_security_providers(dir: impl AsRef<Path>) -> Result<ProviderIndex> {
    let dir = dir.as_ref();
    let read_dir =
        fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in read_dir {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("cs") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut providers = Vec::with_capacity(paths.len());
    for path in paths {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::Protocol(format!("invalid file name {}", path.display())))?;
        let text = read_text(&path)?;
        let provider = parse_security_provider_cs(file_name, &text)
            .map_err(|err| protocol_context(err, &format!("{}", path.display())))?;
        providers.push(provider);
    }
    Ok(ProviderIndex { providers })
}

/// Aggregated per-provider counts from `db.json` plus optional matching
/// `Security/*.cs` metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSummary {
    pub provider: String,
    pub entry_count: usize,
    pub unique_ecus: usize,
    pub access_levels: Vec<u32>,
    pub seed_lengths: Vec<usize>,
    pub key_lengths: Vec<usize>,
    pub parameter_keys: Vec<String>,
    pub implementation_file: Option<String>,
    pub implementation_source: Option<String>,
    pub implementation_summary: Option<String>,
    pub implementation_references: Vec<String>,
    pub implementation_flags: Vec<String>,
    pub implementation_external_libraries: Vec<String>,
    pub provenance: Provenance,
}

impl ProviderSummary {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("provider".into(), Json::String(self.provider.clone())),
                ("entry_count".into(), json_number(self.entry_count)),
                ("unique_ecus".into(), json_number(self.unique_ecus)),
                (
                    "access_levels".into(),
                    json_u32_array(&self.access_levels),
                ),
                ("seed_lengths".into(), json_usize_array(&self.seed_lengths)),
                ("key_lengths".into(), json_usize_array(&self.key_lengths)),
                (
                    "parameter_keys".into(),
                    json_string_array(&self.parameter_keys),
                ),
                (
                    "implementation_file".into(),
                    json_optional_string_value(self.implementation_file.as_deref()),
                ),
                (
                    "implementation_source".into(),
                    json_optional_string_value(self.implementation_source.as_deref()),
                ),
                (
                    "implementation_summary".into(),
                    json_optional_string_value(self.implementation_summary.as_deref()),
                ),
                (
                    "implementation_references".into(),
                    json_string_array(&self.implementation_references),
                ),
                (
                    "implementation_flags".into(),
                    json_string_array(&self.implementation_flags),
                ),
                (
                    "implementation_external_libraries".into(),
                    json_string_array(&self.implementation_external_libraries),
                ),
            ],
        )
    }
}

/// Summarize `db.json` entries grouped by provider, sorted by entry count
/// (descending) then provider name. `security` may be empty, in which case
/// implementation metadata stays `None`.
pub fn providers_summary(db: &UnlockEcuDb, security: &ProviderIndex) -> Vec<ProviderSummary> {
    let mut grouped: BTreeMap<String, Vec<&SeedKeyEntry>> = BTreeMap::new();
    for entry in &db.entries {
        grouped
            .entry(entry.provider.clone())
            .or_default()
            .push(entry);
    }
    let mut summaries: Vec<ProviderSummary> = grouped
        .into_iter()
        .map(|(provider, entries)| {
            let unique_ecus = entries
                .iter()
                .map(|entry| entry.ecu_name.as_str())
                .collect::<BTreeSet<_>>()
                .len();
            let access_levels = entries
                .iter()
                .map(|entry| entry.access_level)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let seed_lengths = entries
                .iter()
                .map(|entry| entry.seed_length)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let key_lengths = entries
                .iter()
                .map(|entry| entry.key_length)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut parameter_keys = BTreeSet::new();
            for entry in &entries {
                for parameter in &entry.parameters {
                    if let Some(key) = &parameter.key {
                        if !key.is_empty() {
                            parameter_keys.insert(key.clone());
                        }
                    }
                }
            }
            let implementation = security.find(&provider);
            let implementation_source = implementation.map(|item| item.provenance.source.clone());
            let implementation_file = implementation.map(|item| item.file.clone());
            let implementation_summary = implementation.and_then(|item| item.summary.clone());
            let implementation_references = implementation
                .map(|item| item.references.clone())
                .unwrap_or_default();
            let implementation_flags = implementation
                .map(|item| item.flags.clone())
                .unwrap_or_default();
            let implementation_external_libraries = implementation
                .map(|item| item.external_libraries.clone())
                .unwrap_or_default();
            ProviderSummary {
                provider,
                entry_count: entries.len(),
                unique_ecus,
                access_levels,
                seed_lengths,
                key_lengths,
                parameter_keys: parameter_keys.into_iter().collect(),
                implementation_file,
                implementation_source,
                implementation_summary,
                implementation_references,
                implementation_flags,
                implementation_external_libraries,
                provenance: Provenance::new(
                    SRC_UNLOCKECU_DB,
                    LICENSE_MIT,
                    Confidence::ImportedUnverified,
                ),
            }
        })
        .collect();
    summaries.sort_by(|left, right| {
        right
            .entry_count
            .cmp(&left.entry_count)
            .then_with(|| left.provider.cmp(&right.provider))
    });
    summaries
}

pub fn providers_summary_json(db: &UnlockEcuDb, security: &ProviderIndex) -> Json {
    let summaries = providers_summary(db, security);
    json_with_provenance(
        &Provenance::new(
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            Confidence::ImportedUnverified,
        ),
        vec![
            ("count".into(), json_number(summaries.len())),
            (
                "providers".into(),
                Json::Array(summaries.iter().map(ProviderSummary::to_json).collect()),
            ),
        ],
    )
}

// ---------------------------------------------------------------------------
// PSA ECU_KEYS.md parser
// ---------------------------------------------------------------------------

/// One row from `psa-seedkey-algorithm/ECU_KEYS.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaKeyEntry {
    pub section: String,
    pub ecu: String,
    pub raw_keys: String,
    pub keys: Vec<String>,
    pub provenance: Provenance,
}

impl PsaKeyEntry {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("section".into(), Json::String(self.section.clone())),
                ("ecu".into(), Json::String(self.ecu.clone())),
                ("raw_keys".into(), Json::String(self.raw_keys.clone())),
                ("keys".into(), json_string_array(&self.keys)),
            ],
        )
    }
}

/// Parsed PSA `ECU_KEYS.md` catalog, preserving markdown order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsaKeyCatalog {
    pub entries: Vec<PsaKeyEntry>,
    pub provenance: Provenance,
}

impl PsaKeyCatalog {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn lookup(&self, ecu: &str) -> Option<&PsaKeyEntry> {
        let ecu = ecu.trim();
        if ecu.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|entry| entry.ecu.eq_ignore_ascii_case(ecu))
    }

    pub fn search(&self, filter: &str) -> Vec<&PsaKeyEntry> {
        let filter = filter.trim().to_lowercase();
        if filter.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|entry| {
                contains_casefold(&entry.section, &filter)
                    || contains_casefold(&entry.ecu, &filter)
                    || contains_casefold(&entry.raw_keys, &filter)
                    || entry
                        .keys
                        .iter()
                        .any(|key| contains_casefold(key, &filter))
            })
            .collect()
    }

    pub fn total_key_values(&self) -> usize {
        self.entries.iter().map(|entry| entry.keys.len()).sum()
    }

    pub fn sections(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.section.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    pub fn to_json(&self) -> Json {
        let rows = self.entries.len();
        let entries = Json::Array(self.entries.iter().map(PsaKeyEntry::to_json).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                ("rows".into(), json_number(rows)),
                (
                    "key_values".into(),
                    json_number(self.total_key_values()),
                ),
                ("entries".into(), entries),
            ],
        )
    }
}

fn is_markdown_separator(cell: &str) -> bool {
    !cell.is_empty() && cell.chars().all(|c| c == '-' || c == ':' || c == ' ')
}

/// Parse `psa-seedkey-algorithm/ECU_KEYS.md`.
pub fn parse_psa_keys(input: &str) -> Result<PsaKeyCatalog> {
    let text = strip_bom(input);
    let mut entries = Vec::new();
    let mut section: Option<String> = None;
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();
        let line_no = idx + 1;
        if let Some(rest) = trimmed.strip_prefix("### ") {
            let heading = rest.trim();
            if heading.is_empty() {
                return Err(Error::Protocol(format!(
                    "psa keys line {line_no}: empty section heading"
                )));
            }
            section = Some(heading.to_string());
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let heading = rest.trim();
            if heading.is_empty() {
                return Err(Error::Protocol(format!(
                    "psa keys line {line_no}: empty section heading"
                )));
            }
            section = Some(heading.to_string());
            continue;
        }
        if trimmed.starts_with("# ") {
            continue;
        }
        if !trimmed.starts_with('|') {
            continue;
        }
        let inner = trimmed
            .strip_prefix('|')
            .and_then(|line| line.strip_suffix('|'))
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "psa keys line {line_no}: malformed markdown table row"
                ))
            })?;
        let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
        if cells.len() != 2 {
            return Err(Error::Protocol(format!(
                "psa keys line {line_no}: expected 2 table columns, got {}",
                cells.len()
            )));
        }
        if cells[0].eq_ignore_ascii_case("ECU") && cells[1].eq_ignore_ascii_case("KEY") {
            continue;
        }
        if is_markdown_separator(cells[0]) && is_markdown_separator(cells[1]) {
            continue;
        }
        if is_markdown_separator(cells[0]) || is_markdown_separator(cells[1]) {
            return Err(Error::Protocol(format!(
                "psa keys line {line_no}: malformed table separator row"
            )));
        }
        let current_section = section.as_deref().ok_or_else(|| {
            Error::Protocol(format!(
                "psa keys line {line_no}: ECU key row outside a section heading"
            ))
        })?;
        if cells[0].is_empty() || cells[1].is_empty() {
            return Err(Error::Protocol(format!(
                "psa keys line {line_no}: empty ECU or key cell"
            )));
        }
        let raw_keys = cells[1].to_string();
        let mut keys = Vec::new();
        for part in raw_keys.split('/') {
            let key = part.trim();
            if key.len() != 4 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::Protocol(format!(
                    "psa keys line {line_no}: invalid 2-byte hex key '{key}'"
                )));
            }
            keys.push(key.to_ascii_uppercase());
        }
        entries.push(PsaKeyEntry {
            section: current_section.to_string(),
            ecu: cells[0].to_string(),
            raw_keys,
            keys,
            provenance: Provenance::new(
                SRC_PSA_KEYS,
                LICENSE_GPL3,
                Confidence::ImportedUnverified,
            ),
        });
    }
    if entries.is_empty() {
        return Err(Error::Protocol(
            "psa keys: no ECU key rows found".into(),
        ));
    }
    Ok(PsaKeyCatalog {
        entries,
        provenance: Provenance::new(
            SRC_PSA_KEYS,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
    })
}

pub fn load_psa_keys(path: impl AsRef<Path>) -> Result<PsaKeyCatalog> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_psa_keys(&text).map_err(|err| protocol_context(err, &format!("{}", path.display())))
}

/// Case-insensitive lookup of one ECU row in a parsed PSA catalog.
pub fn lookup_psa_key<'a>(catalog: &'a PsaKeyCatalog, ecu: &str) -> Option<&'a PsaKeyEntry> {
    catalog.lookup(ecu)
}

// ---------------------------------------------------------------------------
// Beemuu BMW signal index and DIM01 DTC research parsers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeemuuQueryKind {
    Obd,
    Did,
    Local,
}

impl BeemuuQueryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BeemuuQueryKind::Obd => "obd",
            BeemuuQueryKind::Did => "did",
            BeemuuQueryKind::Local => "local",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BeemuuSignal {
    pub profile_id: String,
    pub profile_label: String,
    pub id: String,
    pub label: String,
    pub query: String,
    pub query_kind: BeemuuQueryKind,
    pub query_code: String,
    pub decode: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub target: u32,
    pub needs_verification: bool,
    pub provenance: Provenance,
}

impl BeemuuSignal {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("profile_id".into(), Json::String(self.profile_id.clone())),
                (
                    "profile_label".into(),
                    Json::String(self.profile_label.clone()),
                ),
                ("id".into(), Json::String(self.id.clone())),
                ("label".into(), Json::String(self.label.clone())),
                ("query".into(), Json::String(self.query.clone())),
                (
                    "query_kind".into(),
                    Json::String(self.query_kind.as_str().into()),
                ),
                ("query_code".into(), Json::String(self.query_code.clone())),
                ("decode".into(), Json::String(self.decode.clone())),
                ("unit".into(), Json::String(self.unit.clone())),
                ("min".into(), Json::Number(self.min)),
                ("max".into(), Json::Number(self.max)),
                ("target".into(), Json::Number(self.target as f64)),
                (
                    "needs_verification".into(),
                    Json::Bool(self.needs_verification),
                ),
            ],
        )
    }
}

/// Parsed `beemuu/src/js/signal_index.json` with metadata and flattened
/// signal rows.
#[derive(Clone, Debug, PartialEq)]
pub struct BeemuuSignalIndex {
    pub generated_by: String,
    pub note: String,
    pub source_profiles: String,
    pub signals: Vec<BeemuuSignal>,
    pub provenance: Provenance,
}

impl BeemuuSignalIndex {
    pub fn profile_count(&self) -> usize {
        self.signals
            .iter()
            .map(|signal| signal.profile_id.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                (
                    "generated_by".into(),
                    Json::String(self.generated_by.clone()),
                ),
                ("note".into(), Json::String(self.note.clone())),
                (
                    "source_profiles".into(),
                    Json::String(self.source_profiles.clone()),
                ),
                ("profiles".into(), json_number(self.profile_count())),
                ("signals".into(), json_number(self.signals.len())),
                (
                    "signal_rows".into(),
                    Json::Array(self.signals.iter().map(BeemuuSignal::to_json).collect()),
                ),
            ],
        )
    }
}

fn parse_beemuu_query(raw: &str, context: &str) -> Result<(BeemuuQueryKind, String)> {
    let (scheme, code) = raw.split_once(':').ok_or_else(|| {
        Error::Protocol(format!(
            "{context}: query '{raw}' must have '<kind>:<hex>' form"
        ))
    })?;
    let kind = match scheme.to_ascii_lowercase().as_str() {
        "obd" => BeemuuQueryKind::Obd,
        "did" => BeemuuQueryKind::Did,
        "local" => BeemuuQueryKind::Local,
        other => {
            return Err(Error::Protocol(format!(
                "{context}: unsupported query kind '{other}'"
            )));
        }
    };
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "{context}: query code '{code}' must be hexadecimal"
        )));
    }
    let expected_len = match kind {
        BeemuuQueryKind::Obd | BeemuuQueryKind::Local => 2,
        BeemuuQueryKind::Did => 4,
    };
    if code.len() != expected_len {
        return Err(Error::Protocol(format!(
            "{context}: query code '{code}' for '{}' must be {expected_len} hex digits",
            kind.as_str()
        )));
    }
    Ok((kind, code.to_ascii_uppercase()))
}

pub fn parse_beemuu_signal_index(input: &str) -> Result<BeemuuSignalIndex> {
    let root = json::parse(strip_bom(input))
        .map_err(|err| protocol_context(err, "beemuu signal_index"))?;
    if root.as_object().is_none() {
        return Err(Error::Protocol(
            "beemuu signal_index: root must be a JSON object".into(),
        ));
    }
    let context = "beemuu signal_index";
    let generated_by = json_require_nonempty_string(&root, "generated_by", context)?;
    let note = json_require_string(&root, "note", context)?;
    let source_profiles = json_require_nonempty_string(&root, "source", context)?;
    let profiles = root
        .get("profiles")
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol(format!("{context}: missing array field 'profiles'")))?;
    let mut signals = Vec::new();
    for (profile_idx, profile) in profiles.iter().enumerate() {
        let pctx = format!("beemuu profile {profile_idx}");
        if profile.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "{pctx}: profile must be a JSON object"
            )));
        }
        let profile_id = json_require_nonempty_string(profile, "id", &pctx)?;
        let profile_label = json_require_nonempty_string(profile, "label", &pctx)?;
        let params = profile
            .get("param")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Protocol(format!("{pctx}: missing array field 'param'")))?;
        for (param_idx, param) in params.iter().enumerate() {
            let ctx = format!("beemuu profile '{profile_id}' param {param_idx}");
            if param.as_object().is_none() {
                return Err(Error::Protocol(format!(
                    "{ctx}: param must be a JSON object"
                )));
            }
            let id = json_require_nonempty_string(param, "id", &ctx)?;
            let label = json_require_nonempty_string(param, "label", &ctx)?;
            let query = json_require_nonempty_string(param, "query", &ctx)?;
            let (query_kind, query_code) = parse_beemuu_query(&query, &ctx)?;
            let decode = json_require_nonempty_string(param, "decode", &ctx)?;
            let unit = json_require_string(param, "unit", &ctx)?;
            let min = json_require_f64(param, "min", &ctx)?;
            let max = json_require_f64(param, "max", &ctx)?;
            if min > max {
                return Err(Error::Protocol(format!(
                    "{ctx}: min ({min}) is greater than max ({max})"
                )));
            }
            let target = json_require_u32(param, "target", &ctx)?;
            let lower_label = label.to_lowercase();
            let needs_verification = lower_label.contains("needs verification")
                || lower_label.contains("unverified");
            signals.push(BeemuuSignal {
                profile_id: profile_id.clone(),
                profile_label: profile_label.clone(),
                id,
                label,
                query,
                query_kind,
                query_code,
                decode,
                unit,
                min,
                max,
                target,
                needs_verification,
                provenance: Provenance::new(
                    SRC_BEEMUU_SIGNALS,
                    LICENSE_GPL3,
                    Confidence::ImportedUnverified,
                ),
            });
        }
    }
    Ok(BeemuuSignalIndex {
        generated_by,
        note,
        source_profiles,
        signals,
        provenance: Provenance::new(
            SRC_BEEMUU_SIGNALS,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
    })
}

/// One DTC entry parsed from `beemuu/research/bmw_diag_dim01_dtcs.md`.
/// `reported_confidence` preserves the research doc's `high`/`medium`/`low`;
/// normalized `provenance.confidence` is `forum_reported` because the
/// research itself states it uses only community/forum sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeemuuDtc {
    pub code: String,
    pub category: String,
    pub description: String,
    pub reported_source: String,
    pub reference_url: String,
    pub reported_confidence: String,
    pub provenance: Provenance,
}

impl BeemuuDtc {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("code".into(), Json::String(self.code.clone())),
                ("category".into(), Json::String(self.category.clone())),
                (
                    "description".into(),
                    Json::String(self.description.clone()),
                ),
                (
                    "reported_source".into(),
                    Json::String(self.reported_source.clone()),
                ),
                (
                    "reference_url".into(),
                    Json::String(self.reference_url.clone()),
                ),
                (
                    "reported_confidence".into(),
                    Json::String(self.reported_confidence.clone()),
                ),
            ],
        )
    }
}

struct DtcBlock {
    line_no: usize,
    code: String,
    description: Option<String>,
    reported_source: Option<String>,
    reference_url: Option<String>,
    reported_confidence: Option<String>,
}

fn set_once(
    slot: &mut Option<String>,
    value: String,
    field: &str,
    line_no: usize,
) -> Result<()> {
    if slot.is_some() {
        return Err(Error::Protocol(format!(
            "beemuu dtc line {line_no}: duplicate field '{field}'"
        )));
    }
    *slot = Some(value);
    Ok(())
}

fn finish_dtc_block(
    block: DtcBlock,
    category: Option<&str>,
    out: &mut Vec<BeemuuDtc>,
) -> Result<()> {
    let category = category
        .map(str::trim)
        .filter(|category| !category.is_empty())
        .ok_or_else(|| {
            Error::Protocol(format!(
                "beemuu dtc line {}: code '{}' has no category heading",
                block.line_no, block.code
            ))
        })?;
    let missing = |field: &str| {
        Error::Protocol(format!(
            "beemuu dtc line {}: code '{}' is missing '{field}'",
            block.line_no, block.code
        ))
    };
    let description = block.description.ok_or_else(|| missing("Description"))?;
    let reported_source = block.reported_source.ok_or_else(|| missing("Source"))?;
    let reference_url = block.reference_url.ok_or_else(|| missing("URL"))?;
    let confidence = block
        .reported_confidence
        .ok_or_else(|| missing("Confidence"))?;
    let reported_confidence = confidence.trim().to_lowercase();
    if !matches!(reported_confidence.as_str(), "high" | "medium" | "low") {
        return Err(Error::Protocol(format!(
            "beemuu dtc line {}: invalid Confidence '{}'",
            block.line_no,
            confidence.trim()
        )));
    }
    if description.trim().is_empty()
        || reported_source.trim().is_empty()
        || reference_url.trim().is_empty()
    {
        return Err(Error::Protocol(format!(
            "beemuu dtc line {}: empty required field for '{}'",
            block.line_no, block.code
        )));
    }
    if !(reference_url.starts_with("http://") || reference_url.starts_with("https://")) {
        return Err(Error::Protocol(format!(
            "beemuu dtc line {}: URL '{}' is not http(s)",
            block.line_no, reference_url
        )));
    }
    out.push(BeemuuDtc {
        code: block.code,
        category: category.to_string(),
        description: description.trim().to_string(),
        reported_source: reported_source.trim().to_string(),
        reference_url: reference_url.trim().to_string(),
        reported_confidence,
        provenance: Provenance::new(
            SRC_BEEMUU_DTCS,
            LICENSE_GPL3,
            Confidence::ForumReported,
        ),
    });
    Ok(())
}

/// Parse `beemuu/research/bmw_diag_dim01_dtcs.md`. All 213 entries
/// (including duplicate codes in different/same categories) are preserved.
pub fn parse_beemuu_dtcs(input: &str) -> Result<Vec<BeemuuDtc>> {
    let text = strip_bom(input);
    let mut dtcs = Vec::new();
    let mut category: Option<String> = None;
    let mut current: Option<DtcBlock> = None;
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_no = idx + 1;
        if let Some(rest) = line.strip_prefix("#### ") {
            if let Some(previous) = current.take() {
                finish_dtc_block(previous, category.as_deref(), &mut dtcs)?;
            }
            let code = rest.trim();
            if !(3..=8).contains(&code.len())
                || !code.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(Error::Protocol(format!(
                    "beemuu dtc line {line_no}: invalid hex code '{code}'"
                )));
            }
            current = Some(DtcBlock {
                line_no,
                code: code.to_string(),
                description: None,
                reported_source: None,
                reference_url: None,
                reported_confidence: None,
            });
        } else if let Some(rest) = line.strip_prefix("### ") {
            if let Some(previous) = current.take() {
                finish_dtc_block(previous, category.as_deref(), &mut dtcs)?;
            }
            let heading = rest.trim();
            if heading.is_empty() {
                return Err(Error::Protocol(format!(
                    "beemuu dtc line {line_no}: empty category heading"
                )));
            }
            category = Some(heading.to_string());
        } else if line.trim() == "---"
            || line.starts_with("## ")
            || line.starts_with("# ")
        {
            // Horizontal rule or higher-level heading closes the DTC section
            // (e.g. `## Source Inventory`, `## Methodology Notes`).
            if let Some(previous) = current.take() {
                finish_dtc_block(previous, category.as_deref(), &mut dtcs)?;
            }
            category = None;
        } else if let Some(block) = current.as_mut() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let rest = trimmed.strip_prefix("- **").ok_or_else(|| {
                Error::Protocol(format!(
                    "beemuu dtc line {line_no}: unexpected line inside DTC block"
                ))
            })?;
            let (field, value) = rest.split_once(":**").ok_or_else(|| {
                Error::Protocol(format!(
                    "beemuu dtc line {line_no}: malformed field line"
                ))
            })?;
            let value = value.trim().to_string();
            if value.is_empty() {
                return Err(Error::Protocol(format!(
                    "beemuu dtc line {line_no}: empty value for field '{field}'"
                )));
            }
            match field {
                "Description" => {
                    set_once(&mut block.description, value, "Description", line_no)?;
                }
                "Source" => {
                    set_once(&mut block.reported_source, value, "Source", line_no)?;
                }
                "URL" => {
                    set_once(&mut block.reference_url, value, "URL", line_no)?;
                }
                "Confidence" => {
                    set_once(
                        &mut block.reported_confidence,
                        value,
                        "Confidence",
                        line_no,
                    )?;
                }
                _ => {
                    // Unknown research metadata fields are ignored rather than
                    // inventing or failing on forward-compatible additions.
                }
            }
        }
    }
    if let Some(previous) = current.take() {
        finish_dtc_block(previous, category.as_deref(), &mut dtcs)?;
    }
    if dtcs.is_empty() {
        return Err(Error::Protocol(
            "beemuu dtcs: no DTC entries found".into(),
        ));
    }
    Ok(dtcs)
}

/// Combined Beemuu BMW signal and DTC indexes.
#[derive(Clone, Debug, PartialEq)]
pub struct BeemuuIndex {
    pub signals: BeemuuSignalIndex,
    pub dtcs: Vec<BeemuuDtc>,
}

pub fn load_beemuu_signal_index(path: impl AsRef<Path>) -> Result<BeemuuSignalIndex> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_beemuu_signal_index(&text)
        .map_err(|err| protocol_context(err, &format!("{}", path.display())))
}

pub fn load_beemuu_dtcs(path: impl AsRef<Path>) -> Result<Vec<BeemuuDtc>> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_beemuu_dtcs(&text).map_err(|err| protocol_context(err, &format!("{}", path.display())))
}

pub fn load_beemuu_dir(dir: impl AsRef<Path>) -> Result<BeemuuIndex> {
    let dir = dir.as_ref();
    let signals = load_beemuu_signal_index(dir.join("src/js/signal_index.json"))?;
    let dtcs = load_beemuu_dtcs(dir.join("research/bmw_diag_dim01_dtcs.md"))?;
    Ok(BeemuuIndex { signals, dtcs })
}

pub fn search_beemuu_signals<'a>(
    index: &'a BeemuuSignalIndex,
    filter: &str,
) -> Vec<&'a BeemuuSignal> {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return index.signals.iter().collect();
    }
    index
        .signals
        .iter()
        .filter(|signal| {
            contains_casefold(&signal.profile_id, &filter)
                || contains_casefold(&signal.profile_label, &filter)
                || contains_casefold(&signal.id, &filter)
                || contains_casefold(&signal.label, &filter)
                || contains_casefold(&signal.query, &filter)
                || contains_casefold(&signal.decode, &filter)
                || contains_casefold(&signal.unit, &filter)
        })
        .collect()
}

pub fn search_beemuu_dtcs<'a>(dtcs: &'a [BeemuuDtc], filter: &str) -> Vec<&'a BeemuuDtc> {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return dtcs.iter().collect();
    }
    dtcs.iter()
        .filter(|dtc| {
            contains_casefold(&dtc.code, &filter)
                || contains_casefold(&dtc.category, &filter)
                || contains_casefold(&dtc.description, &filter)
                || contains_casefold(&dtc.reported_source, &filter)
                || contains_casefold(&dtc.reference_url, &filter)
                || contains_casefold(&dtc.reported_confidence, &filter)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Ford gist reference metadata
// ---------------------------------------------------------------------------

/// Reference metadata parsed from `ford_seedkey_jjtech_gist.py`. This is an
/// index only: the legacy 24-bit Galois LFSR and HMAC-SHA1 algorithms are
/// not ported or run here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordReference {
    pub header_notes: Vec<String>,
    pub reference_urls: Vec<String>,
    pub lfsr_init: u32,
    pub lfsr_taps: u32,
    pub functions: Vec<String>,
    pub provenance: Provenance,
}

impl FordReference {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("header_notes".into(), json_string_array(&self.header_notes)),
                (
                    "reference_urls".into(),
                    json_string_array(&self.reference_urls),
                ),
                ("lfsr_init".into(), Json::Number(self.lfsr_init as f64)),
                ("lfsr_taps".into(), Json::Number(self.lfsr_taps as f64)),
                ("functions".into(), json_string_array(&self.functions)),
            ],
        )
    }
}

fn parse_python_hex_const(input: &str, name: &str) -> Result<u32> {
    for line in input.lines() {
        let trimmed = line.trim();
        let Some((lhs, rhs)) = trimmed.split_once('=') else {
            continue;
        };
        if lhs.trim() != name {
            continue;
        }
        let rhs = rhs.trim();
        let hex = rhs
            .strip_prefix("0x")
            .or_else(|| rhs.strip_prefix("0X"))
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "ford gist: constant {name} is not hexadecimal: '{rhs}'"
                ))
            })?;
        return u32::from_str_radix(hex, 16).map_err(|_| {
            Error::Protocol(format!(
                "ford gist: invalid hexadecimal constant {name} = '{rhs}'"
            ))
        });
    }
    Err(Error::Protocol(format!(
        "ford gist: missing constant {name}"
    )))
}

pub fn parse_ford_reference(input: &str) -> Result<FordReference> {
    let text = strip_bom(input);
    let lfsr_init = parse_python_hex_const(text, "FORD_LFSR_INIT")?;
    let lfsr_taps = parse_python_hex_const(text, "FORD_LFSR_TAPS")?;
    let mut header_notes = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !header_notes.is_empty() {
                // Header comments are a contiguous block at the top.
                break;
            }
            continue;
        }
        if let Some(content) = trimmed.strip_prefix('#') {
            let content = content.trim();
            if !content.is_empty() {
                header_notes.push(content.to_string());
            }
            continue;
        }
        break;
    }
    let mut functions = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("def ") {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let name = &rest[..end];
            if !name.is_empty() {
                functions.push(name.to_string());
            }
        }
    }
    for required in [
        "ford_algorithm_legacy",
        "ford_algorithm_hmac_short",
        "ford_algorithm_hmac_long",
    ] {
        if !functions.iter().any(|name| name == required) {
            return Err(Error::Protocol(format!(
                "ford gist: missing function '{required}'"
            )));
        }
    }
    let reference_urls = extract_urls(text);
    Ok(FordReference {
        header_notes,
        reference_urls,
        lfsr_init,
        lfsr_taps,
        functions,
        provenance: Provenance::new(
            SRC_FORD_GIST,
            LICENSE_UNSPECIFIED,
            Confidence::ImportedUnverified,
        ),
    })
}

pub fn load_ford_reference(path: impl AsRef<Path>) -> Result<FordReference> {
    let path = path.as_ref();
    let text = read_text(path)?;
    parse_ford_reference(&text).map_err(|err| protocol_context(err, &format!("{}", path.display())))
}

// ---------------------------------------------------------------------------
// Aggregate loader and CLI-ready JSON helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct SeedKeyDb {
    pub unlockecu: UnlockEcuDb,
    pub providers: ProviderIndex,
    pub psa: PsaKeyCatalog,
    pub beemuu: BeemuuIndex,
    pub ford: FordReference,
}

pub fn load_seedkey_db(dir: impl AsRef<Path>) -> Result<SeedKeyDb> {
    let root = dir.as_ref();
    let unlockecu = load_unlockecu_db(root.join("unlock-ecu/UnlockECU/db.json"))?;
    let providers =
        load_security_providers(root.join("unlock-ecu/UnlockECU/UnlockECU/Security"))?;
    let psa = load_psa_keys(root.join("psa-seedkey-algorithm/ECU_KEYS.md"))?;
    let beemuu = load_beemuu_dir(root.join("beemuu"))?;
    let ford = load_ford_reference(root.join("ford_seedkey_jjtech_gist.py"))?;
    Ok(SeedKeyDb {
        unlockecu,
        providers,
        psa,
        beemuu,
        ford,
    })
}

pub fn summary_json(db: &SeedKeyDb) -> Json {
    let unlockecu_entries = db.unlockecu.entries.len();
    let unique_ecus = db
        .unlockecu
        .entries
        .iter()
        .map(|entry| entry.ecu_name.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let aliases: usize = db
        .unlockecu
        .entries
        .iter()
        .map(|entry| entry.aliases.len())
        .sum();
    let parameters: usize = db
        .unlockecu
        .entries
        .iter()
        .map(|entry| entry.parameters.len())
        .sum();
    let entries_with_aliases = db
        .unlockecu
        .entries
        .iter()
        .filter(|entry| !entry.aliases.is_empty())
        .count();
    let provider_summaries = providers_summary(&db.unlockecu, &db.providers);
    let unlockecu_json = json_with_provenance(
        &Provenance::new(
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            Confidence::ImportedUnverified,
        ),
        vec![
            ("entries".into(), json_number(unlockecu_entries)),
            ("unique_ecus".into(), json_number(unique_ecus)),
            ("providers".into(), json_number(provider_summaries.len())),
            ("aliases".into(), json_number(aliases)),
            ("parameters".into(), json_number(parameters)),
            (
                "entries_with_aliases".into(),
                json_number(entries_with_aliases),
            ),
            ("upstream".into(), Json::String(UPSTREAM_UNLOCKECU.into())),
            (
                "provider_summary".into(),
                Json::Array(provider_summaries.iter().map(ProviderSummary::to_json).collect()),
            ),
        ],
    );

    let security_with_refs = db
        .providers
        .providers
        .iter()
        .filter(|provider| !provider.references.is_empty())
        .count();
    let security_references: usize = db
        .providers
        .providers
        .iter()
        .map(|provider| provider.references.len())
        .sum();
    let flagged_security = db
        .providers
        .providers
        .iter()
        .filter(|provider| !provider.flags.is_empty())
        .count();
    let security_json = json_with_provenance(
        &Provenance::new(
            SRC_UNLOCKECU_SECURITY_DIR,
            LICENSE_MIT,
            Confidence::ImportedUnverified,
        ),
        vec![
            ("files".into(), json_number(db.providers.providers.len())),
            (
                "with_references".into(),
                json_number(security_with_refs),
            ),
            (
                "reference_count".into(),
                json_number(security_references),
            ),
            ("flagged_files".into(), json_number(flagged_security)),
        ],
    );

    let psa_sections = db.psa.sections().len();
    let psa_multi_key_rows = db
        .psa
        .entries
        .iter()
        .filter(|entry| entry.keys.len() > 1)
        .count();
    let psa_unique_keys = db
        .psa
        .entries
        .iter()
        .flat_map(|entry| entry.keys.iter().map(String::as_str))
        .collect::<BTreeSet<_>>()
        .len();
    let psa_json = json_with_provenance(
        &Provenance::new(
            SRC_PSA_KEYS,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
        vec![
            ("rows".into(), json_number(db.psa.entries.len())),
            ("sections".into(), json_number(psa_sections)),
            (
                "key_values".into(),
                json_number(db.psa.total_key_values()),
            ),
            ("unique_key_values".into(), json_number(psa_unique_keys)),
            (
                "multi_key_rows".into(),
                json_number(psa_multi_key_rows),
            ),
            ("upstream".into(), Json::String(UPSTREAM_PSA.into())),
        ],
    );

    let mut query_kinds: BTreeMap<String, usize> = BTreeMap::new();
    for signal in &db.beemuu.signals.signals {
        *query_kinds
            .entry(signal.query_kind.as_str().to_string())
            .or_default() += 1;
    }
    let needs_verification = db
        .beemuu
        .signals
        .signals
        .iter()
        .filter(|signal| signal.needs_verification)
        .count();
    let mut dtc_categories: BTreeMap<String, usize> = BTreeMap::new();
    let mut dtc_confidences: BTreeMap<String, usize> = BTreeMap::new();
    for dtc in &db.beemuu.dtcs {
        *dtc_categories.entry(dtc.category.clone()).or_default() += 1;
        *dtc_confidences
            .entry(dtc.reported_confidence.clone())
            .or_default() += 1;
    }
    let unique_dtc_codes = db
        .beemuu
        .dtcs
        .iter()
        .map(|dtc| dtc.code.as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let signal_prov = Provenance::new(
        SRC_BEEMUU_SIGNALS,
        LICENSE_GPL3,
        Confidence::ImportedUnverified,
    );
    let dtc_prov = Provenance::new(
        SRC_BEEMUU_DTCS,
        LICENSE_GPL3,
        Confidence::ForumReported,
    );
    let beemuu_json = json_with_provenance(
        &Provenance::new(
            SRC_BEEMUU_ROOT,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
        vec![
            (
                "signals".into(),
                json_number(db.beemuu.signals.signals.len()),
            ),
            (
                "profiles".into(),
                json_number(db.beemuu.signals.profile_count()),
            ),
            ("query_kinds".into(), json_counts(&query_kinds)),
            (
                "needs_verification".into(),
                json_number(needs_verification),
            ),
            ("dtcs".into(), json_number(db.beemuu.dtcs.len())),
            ("unique_dtc_codes".into(), json_number(unique_dtc_codes)),
            ("dtc_categories".into(), json_counts(&dtc_categories)),
            (
                "dtc_reported_confidence".into(),
                json_counts(&dtc_confidences),
            ),
            (
                "sources".into(),
                Json::Array(vec![
                    signal_prov.to_json_object(),
                    dtc_prov.to_json_object(),
                ]),
            ),
            ("upstream".into(), Json::String(UPSTREAM_BEEMUU.into())),
        ],
    );

    json_with_provenance(
        &Provenance::new(
            SRC_SEEDKEY_ROOT,
            LICENSE_UNSPECIFIED,
            Confidence::ImportedUnverified,
        ),
        vec![
            ("unlockecu".into(), unlockecu_json),
            ("security_providers".into(), security_json),
            ("psa_keys".into(), psa_json),
            ("beemuu".into(), beemuu_json),
            ("ford_reference".into(), db.ford.to_json()),
        ],
    )
}

pub fn lookup_ecu_json(db: &SeedKeyDb, ecu: &str) -> Json {
    let hits = lookup_ecu(&db.unlockecu, ecu);
    let fields = vec![
        ("query".into(), Json::String(ecu.to_string())),
        ("count".into(), json_number(hits.len())),
        (
            "entries".into(),
            Json::Array(hits.iter().map(|entry| entry.to_json()).collect()),
        ),
    ];
    json_with_provenance(
        &Provenance::new(
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            Confidence::ImportedUnverified,
        ),
        fields,
    )
}

pub fn psa_keys_json(db: &SeedKeyDb, filter: Option<&str>) -> Json {
    let active_filter = filter.map(str::trim).filter(|filter| !filter.is_empty());
    let hits = match active_filter {
        Some(filter) => db.psa.search(filter),
        None => db.psa.entries.iter().collect(),
    };
    let key_values: usize = hits.iter().map(|entry| entry.keys.len()).sum();
    let fields = vec![
        (
            "filter".into(),
            json_optional_string_value(active_filter),
        ),
        ("count".into(), json_number(hits.len())),
        (
            "total_rows".into(),
            json_number(db.psa.entries.len()),
        ),
        ("key_values".into(), json_number(key_values)),
        (
            "entries".into(),
            Json::Array(hits.iter().map(|entry| entry.to_json()).collect()),
        ),
    ];
    json_with_provenance(
        &Provenance::new(
            SRC_PSA_KEYS,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
        fields,
    )
}

pub fn beemuu_json(db: &SeedKeyDb, filter: Option<&str>) -> Json {
    let active_filter = filter.map(str::trim).filter(|filter| !filter.is_empty());
    let signal_hits = match active_filter {
        Some(filter) => search_beemuu_signals(&db.beemuu.signals, filter),
        None => db.beemuu.signals.signals.iter().collect(),
    };
    let dtc_hits = match active_filter {
        Some(filter) => search_beemuu_dtcs(&db.beemuu.dtcs, filter),
        None => db.beemuu.dtcs.iter().collect(),
    };
    let signal_prov = Provenance::new(
        SRC_BEEMUU_SIGNALS,
        LICENSE_GPL3,
        Confidence::ImportedUnverified,
    );
    let dtc_prov = Provenance::new(
        SRC_BEEMUU_DTCS,
        LICENSE_GPL3,
        Confidence::ForumReported,
    );
    let fields = vec![
        (
            "filter".into(),
            json_optional_string_value(active_filter),
        ),
        ("signal_count".into(), json_number(signal_hits.len())),
        ("dtc_count".into(), json_number(dtc_hits.len())),
        (
            "signals".into(),
            Json::Array(signal_hits.iter().map(|signal| signal.to_json()).collect()),
        ),
        (
            "dtcs".into(),
            Json::Array(dtc_hits.iter().map(|dtc| dtc.to_json()).collect()),
        ),
        (
            "sources".into(),
            Json::Array(vec![
                signal_prov.to_json_object(),
                dtc_prov.to_json_object(),
            ]),
        ),
    ];
    json_with_provenance(
        &Provenance::new(
            SRC_BEEMUU_ROOT,
            LICENSE_GPL3,
            Confidence::ImportedUnverified,
        ),
        fields,
    )
}

/// Dispatch helper for the planned `seedkey-db <dir> summary|lookup <ecu>|
/// psa-keys|beemuu [filter]` CLI surface.
pub fn run_seedkey_db_command(
    dir: impl AsRef<Path>,
    command: &str,
    arg: Option<&str>,
) -> Result<Json> {
    let db = load_seedkey_db(dir)?;
    match command {
        "summary" => {
            if arg.is_some() {
                return Err(Error::Protocol(
                    "seedkey-db summary does not take an argument".into(),
                ));
            }
            Ok(summary_json(&db))
        }
        "lookup" => {
            let ecu = arg.ok_or_else(|| {
                Error::Protocol("seedkey-db lookup requires an <ecu> argument".into())
            })?;
            Ok(lookup_ecu_json(&db, ecu))
        }
        "psa-keys" => Ok(psa_keys_json(&db, arg)),
        "beemuu" => Ok(beemuu_json(&db, arg)),
        other => Err(Error::Protocol(format!(
            "unknown seedkey-db subcommand '{other}' (expected summary, lookup, psa-keys or beemuu)"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Tests (real local data + malformed-input errors + grounded simulator smoke)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands;
    use crate::ddt4all_ecu::simulate_read_did;
    use crate::obd::ObdClient;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use std::sync::OnceLock;

    fn seedkey_root() -> Option<PathBuf> {
        [
            "data/staged/seedkey_and_routines",
            "../../data/staged/seedkey_and_routines",
            "../data/staged/seedkey_and_routines",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.join("unlock-ecu/UnlockECU/db.json").is_file())
    }

    fn real_db() -> Option<&'static SeedKeyDb> {
        static CACHE: OnceLock<Option<SeedKeyDb>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = seedkey_root()?;
                Some(load_seedkey_db(root).expect("load real seed-key reference data"))
            })
            .as_ref()
    }

    fn require_field<'a>(json: &'a Json, key: &str) -> &'a Json {
        json.get(key)
            .unwrap_or_else(|| panic!("missing JSON key '{key}'"))
    }

    fn assert_provenance_json(json: &Json, source: &str, license: &str, confidence: &str) {
        assert_eq!(
            require_field(json, "source").as_str(),
            Some(source),
            "source mismatch"
        );
        assert_eq!(
            require_field(json, "license").as_str(),
            Some(license),
            "license mismatch"
        );
        assert_eq!(
            require_field(json, "confidence").as_str(),
            Some(confidence),
            "confidence mismatch"
        );
        assert_eq!(
            require_field(json, "vehicle_verified"),
            &Json::Bool(false),
            "vehicle_verified must always be false"
        );
    }

    #[test]
    fn parses_real_unlockecu_db_and_preserves_all_entries() {
        let Some(db) = real_db() else { return; };
        let db = &db.unlockecu;
        assert_eq!(db.entries.len(), 3039);
        assert_eq!(
            db.entries
                .iter()
                .map(|entry| entry.ecu_name.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            2237
        );
        assert_eq!(
            db.entries
                .iter()
                .map(|entry| entry.provider.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            42
        );
        assert_eq!(
            db.entries.iter().map(|entry| entry.aliases.len()).sum::<usize>(),
            17420
        );
        assert_eq!(
            db.entries
                .iter()
                .map(|entry| entry.parameters.len())
                .sum::<usize>(),
            4421
        );
        assert_eq!(
            db.entries
                .iter()
                .filter(|entry| !entry.aliases.is_empty())
                .count(),
            1901
        );

        let first = &db.entries[0];
        assert_eq!(first.ecu_name, "acc_205_entriegeln");
        assert_eq!(first.access_level, 99);
        assert_eq!(first.seed_length, 8);
        assert_eq!(first.key_length, 4);
        assert_eq!(first.provider, "EDIFF290");
        assert_eq!(first.origin, "acc_205_entriegeln_14_31_00_20190712100745");
        assert_eq!(first.parameters.len(), 3);
        assert_eq!(first.parameters[0].key.as_deref(), Some("kA"));
        assert_eq!(first.parameters[0].value.as_deref(), Some("F6133C8"));
        assert_eq!(first.parameters[0].data_type.as_deref(), Some("Int32"));

        let empty_param = &lookup_ecu(db, "ESP9_212_EXPERIMENTAL")[0];
        assert_eq!(empty_param.parameters.len(), 1);
        assert_eq!(empty_param.parameters[0], SeedKeyParam {
            key: None,
            value: None,
            data_type: None,
        });

        for entry in &db.entries {
            assert_eq!(entry.provenance.source, SRC_UNLOCKECU_DB);
            assert_eq!(entry.provenance.license, LICENSE_MIT);
            assert_eq!(entry.provenance.confidence, Confidence::ImportedUnverified);
            assert!(!entry.provenance.vehicle_verified());
        }
        let json = first.to_json();
        assert_provenance_json(
            &json,
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(
            require_field(&json, "ecu_name").as_str(),
            Some("acc_205_entriegeln")
        );
    }

    #[test]
    fn lookup_ecu_handles_aliases_conflicts_and_duplicates() {
        let Some(db) = real_db() else { return; };
        let db = &db.unlockecu;
        let ic213 = lookup_ecu(db, "IC213");
        assert_eq!(ic213.len(), 124);
        assert!(ic213.iter().all(|entry| entry.ecu_name == "IC213"));
        assert_eq!(lookup_ecu(db, "ic213").len(), 124);

        let anc = lookup_ecu(db, "ANC_205M");
        assert_eq!(
            anc.iter().map(|entry| entry.access_level).collect::<Vec<_>>(),
            vec![11, 49, 51, 53]
        );
        let me97 = lookup_ecu(db, "ME97");
        assert_eq!(me97.len(), 2);
        assert_ne!(me97[0].provider, me97[1].provider);

        // Alias lookup fans out; "CRD3" is both an ECU name and an alias of
        // CRD3NFZ, so both rows are preserved.
        let med41 = lookup_ecu(db, "MED41");
        assert_eq!(
            med41
                .iter()
                .map(|entry| entry.ecu_name.as_str())
                .collect::<Vec<_>>(),
            vec!["MED40", "MED40ab", "MED419A"]
        );
        let crd3 = lookup_ecu(db, "CRD3");
        assert_eq!(
            crd3.iter().map(|entry| entry.ecu_name.as_str()).collect::<Vec<_>>(),
            vec!["CRD3NFZ", "CRD3"]
        );
        assert_eq!(lookup_ecu(db, "Honda_L1_011149568773").len(), 1);
        assert_eq!(lookup_ecu(db, "IC204").len(), 0);
        assert_eq!(lookup_ecu(db, "").len(), 0);

        // Exact duplicate rows in db.json are preserved (not deduplicated).
        assert_eq!(lookup_ecu(db, "Subaru_2FA9").len(), 4);
        let ic204 = lookup_ecu(db, "IC204_2049027003");
        assert_eq!(ic204.len(), 6);
        assert_eq!(ic204[2].parameters, ic204[4].parameters);
        assert_eq!(ic204[3].parameters, ic204[5].parameters);

        let esp = search_ecu(db, "esp9_212");
        assert_eq!(esp.len(), 2);
        assert_eq!(esp[0].ecu_name, "ESP9_212_EXPERIMENTAL");
        assert_eq!(esp[1].ecu_name, "ESP9_212");
    }

    #[test]
    fn security_provider_index_and_providers_summary_real_counts() {
        let Some(db) = real_db() else { return; };
        let index = &db.providers;
        assert_eq!(index.providers.len(), 43);
        let refs: usize = index
            .providers
            .iter()
            .map(|provider| provider.references.len())
            .sum();
        assert_eq!(refs, 18);
        let unique_refs = index
            .providers
            .iter()
            .flat_map(|provider| provider.references.iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .len();
        assert_eq!(unique_refs, 17);
        assert_eq!(
            index
                .providers
                .iter()
                .filter(|provider| provider.summary.is_some())
                .count(),
            40
        );

        let esp = index.find("ESP9212Algo1").expect("ESP9212Algo1");
        assert_eq!(esp.base_class.as_deref(), Some("SecurityProvider"));
        assert_eq!(esp.flags, vec!["experimental", "unverified"]);
        assert!(esp.summary.as_deref().unwrap().contains("Experimental, unverified"));

        let orc = index.find("ORC166").expect("ORC166");
        assert_eq!(orc.flags, vec!["unverified"]);
        let hu = index.find("HU45Algo").expect("HU45");
        assert_eq!(hu.flags, vec!["unofficial"]);
        let es = index.find("EsLibEd25519").expect("EsLibEd25519");
        assert_eq!(es.external_libraries, vec!["BouncyCastle"]);
        let subaru = index
            .find("SubaruSecurityAccess2018CY1")
            .expect("Subaru");
        assert_eq!(
            subaru.external_libraries,
            vec!["BouncyCastle", "System.Security.Cryptography"]
        );
        assert!(subaru.references.iter().any(|url| url.contains("issues/25")));
        assert_eq!(
            index
                .find("core")
                .map(|provider| provider.class_name.as_str()),
            None
        );
        let base = index
            .providers
            .iter()
            .find(|provider| provider.class_name == "SecurityProvider")
            .expect("base provider");
        assert_eq!(
            base.provider_name.as_deref(),
            Some("ProviderName was not initialized")
        );

        let summaries = providers_summary(&db.unlockecu, index);
        assert_eq!(summaries.len(), 42);
        assert_eq!(summaries.iter().map(|item| item.entry_count).sum::<usize>(), 3039);
        assert_eq!(summaries[0].provider, "HondaAlgo1");
        let honda = summaries
            .iter()
            .find(|item| item.provider == "HondaAlgo1")
            .expect("Honda summary");
        assert_eq!(honda.entry_count, 1895);
        assert_eq!(honda.unique_ecus, 1895);
        assert_eq!(honda.seed_lengths, vec![2]);
        assert_eq!(honda.key_lengths, vec![2]);
        assert_eq!(honda.parameter_keys, vec!["K"]);
        assert_eq!(honda.implementation_file.as_deref(), Some("HondaAlgo1.cs"));
        assert_eq!(
            honda.implementation_references,
            vec![
                "https://github.com/bouletmarc/HondaReflashTool".to_string(),
                "https://github.com/jpancotti/rwd-xray".to_string(),
            ]
        );

        let ic204 = summaries
            .iter()
            .find(|item| item.provider == "IC204")
            .expect("IC204 summary");
        assert_eq!(ic204.entry_count, 336);
        assert_eq!(ic204.unique_ecus, 83);
        assert_eq!(ic204.parameter_keys, vec!["Salt"]);

        let vdo = summaries
            .iter()
            .find(|item| item.provider == "VDOSecurityAlgo")
            .expect("VDO summary");
        assert_eq!(vdo.entry_count, 221);
        assert_eq!(vdo.unique_ecus, 5);

        let renault = summaries
            .iter()
            .find(|item| item.provider == "SecurityAlgorithmRenault")
            .expect("Renault summary");
        assert_eq!(renault.entry_count, 2);
        assert_eq!(renault.implementation_file, None);
        assert_eq!(renault.implementation_source, None);

        for summary in &summaries {
            assert_eq!(summary.provenance.source, SRC_UNLOCKECU_DB);
            assert_eq!(summary.provenance.license, LICENSE_MIT);
            assert_eq!(summary.provenance.confidence, Confidence::ImportedUnverified);
            assert!(!summary.provenance.vehicle_verified());
        }
        let json = providers_summary_json(&db.unlockecu, index);
        assert_provenance_json(
            &json,
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(&json, "count").as_f64(), Some(42.0));
        assert_eq!(
            require_field(&json, "providers").as_array().map(<[Json]>::len),
            Some(42)
        );
        let provider_ref_json = esp.to_json();
        assert_provenance_json(
            &provider_ref_json,
            &esp.provenance.source,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(esp.provenance.source, format!("{SRC_UNLOCKECU_SECURITY_DIR}/ESP9212Algo1.cs"));
    }

    #[test]
    fn parses_real_psa_keys_and_lookup() {
        let Some(db) = real_db() else { return; };
        let psa = &db.psa;
        assert_eq!(psa.entries.len(), 139);
        assert_eq!(psa.total_key_values(), 159);
        assert_eq!(psa.sections().len(), 27);
        assert_eq!(
            psa.entries
                .iter()
                .filter(|entry| entry.keys.len() > 1)
                .count(),
            7
        );
        assert_eq!(
            psa.entries
                .iter()
                .flat_map(|entry| entry.keys.iter().map(String::as_str))
                .collect::<BTreeSet<_>>()
                .len(),
            147
        );

        let nac = lookup_psa_key(psa, "nac").expect("NAC");
        assert_eq!(nac.section, "Telematic Unit (BTEL)");
        assert_eq!(nac.keys, vec!["D91C"]);
        assert_eq!(nac.raw_keys, "D91C");

        let emf = lookup_psa_key(psa, "EMF_DGT_LVDS_BD").expect("EMF");
        assert_eq!(emf.keys, vec!["16FB", "DF69", "CF52"]);
        assert_eq!(emf.raw_keys, "16FB / DF69 / CF52");

        let hdi = lookup_psa_key(psa, "HDI_SID803").expect("HDI");
        assert_eq!(hdi.keys.len(), 12);
        assert_eq!(hdi.keys[0], "D210");
        assert_eq!(hdi.keys[11], "5811");

        let bsi = lookup_psa_key(psa, "BSI_2010 (VALEO)").expect("BSI");
        assert_eq!(bsi.section, "BSI (BMF)");
        assert_eq!(bsi.keys, vec!["E4D8"]);
        let power = lookup_psa_key(psa, "DMTR_DTC3B").expect("Power row");
        assert_eq!(power.section, "Power");
        assert_eq!(lookup_psa_key(psa, "AAS_UDS_G4").unwrap().keys, vec!["0000"]);
        assert_eq!(lookup_psa_key(psa, "AMPLI").unwrap().keys, vec!["0000"]);
        assert!(lookup_psa_key(psa, "missing").is_none());

        for entry in &psa.entries {
            assert_eq!(entry.provenance.source, SRC_PSA_KEYS);
            assert_eq!(entry.provenance.license, LICENSE_GPL3);
            assert_eq!(entry.provenance.confidence, Confidence::ImportedUnverified);
            assert!(!entry.provenance.vehicle_verified());
        }
        assert_eq!(psa.search("SID80").len(), 4);
        assert_eq!(psa.search("16fb").len(), 1);

        let filtered = psa_keys_json(db, Some("SID80"));
        assert_provenance_json(
            &filtered,
            SRC_PSA_KEYS,
            LICENSE_GPL3,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(&filtered, "count").as_f64(), Some(4.0));
        let all = psa_keys_json(db, None);
        assert_eq!(require_field(&all, "count").as_f64(), Some(139.0));
        assert_eq!(require_field(&all, "key_values").as_f64(), Some(159.0));
    }

    #[test]
    fn parses_real_beemuu_signals_and_dtcs() {
        let Some(db) = real_db() else { return; };
        let signals = &db.beemuu.signals;
        assert_eq!(signals.generated_by, "scripts/gen_signal_index.py");
        assert_eq!(signals.source_profiles, "community/profiles/*.toml");
        assert_eq!(signals.signals.len(), 235);
        assert_eq!(signals.profile_count(), 14);
        assert_eq!(
            signals
                .signals
                .iter()
                .map(|signal| signal.id.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            42
        );
        assert_eq!(
            signals
                .signals
                .iter()
                .map(|signal| (signal.profile_id.as_str(), signal.id.as_str()))
                .collect::<BTreeSet<_>>()
                .len(),
            233
        );
        assert_eq!(
            signals
                .signals
                .iter()
                .filter(|signal| signal.query_kind == BeemuuQueryKind::Obd)
                .count(),
            129
        );
        assert_eq!(
            signals
                .signals
                .iter()
                .filter(|signal| signal.query_kind == BeemuuQueryKind::Did)
                .count(),
            101
        );
        assert_eq!(
            signals
                .signals
                .iter()
                .filter(|signal| signal.query_kind == BeemuuQueryKind::Local)
                .count(),
            5
        );
        assert_eq!(
            signals
                .signals
                .iter()
                .filter(|signal| signal.needs_verification)
                .count(),
            106
        );

        let first = &signals.signals[0];
        assert_eq!(first.profile_id, "b48");
        assert_eq!(first.id, "rpm");
        assert_eq!(first.label, "Engine speed");
        assert_eq!(first.query, "obd:0C");
        assert_eq!(first.query_kind, BeemuuQueryKind::Obd);
        assert_eq!(first.query_code, "0C");
        assert_eq!(first.decode, "u16_quarter");
        assert_eq!(first.unit, "rpm");
        assert_eq!(first.min, 0.0);
        assert_eq!(first.max, 7000.0);
        assert_eq!(first.target, 18);
        assert!(!first.needs_verification);

        let b58 = search_beemuu_signals(signals, "b58");
        assert!(!b58.is_empty());
        let b58_battery = b58
            .iter()
            .find(|signal| signal.id == "battery_v")
            .expect("b58 battery_v");
        assert_eq!(b58_battery.query, "did:4002");
        assert_eq!(b58_battery.query_kind, BeemuuQueryKind::Did);
        assert_eq!(b58_battery.query_code, "4002");
        assert_eq!(b58_battery.decode, "u16_tenths");
        assert_eq!(b58_battery.unit, "V");
        assert_eq!(b58_battery.min, 8.0);
        assert_eq!(b58_battery.max, 16.0);

        let local = search_beemuu_signals(signals, "local:01");
        assert_eq!(local.len(), 1);
        assert_eq!(local[0].profile_id, "e46_ms43");
        assert_eq!(local[0].id, "kwp_status_1");
        assert_eq!(search_beemuu_signals(signals, "rpm").len(), 14);
        assert_eq!(
            signals
                .signals
                .iter()
                .filter(|signal| signal.profile_id == "test_plugin")
                .count(),
            4
        );
        for signal in &signals.signals {
            assert_eq!(signal.provenance.source, SRC_BEEMUU_SIGNALS);
            assert_eq!(signal.provenance.license, LICENSE_GPL3);
            assert_eq!(signal.provenance.confidence, Confidence::ImportedUnverified);
            assert!(!signal.provenance.vehicle_verified());
        }
        assert_eq!(signals.provenance.source, SRC_BEEMUU_SIGNALS);

        let dtcs = &db.beemuu.dtcs;
        assert_eq!(dtcs.len(), 213);
        assert_eq!(
            dtcs.iter()
                .map(|dtc| dtc.code.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
            211
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.category == "THROTTLE").count(),
            36
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.category == "TURBO").count(),
            14
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.category == "BATTERY").count(),
            3
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.reported_confidence == "high").count(),
            152
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.reported_confidence == "medium").count(),
            44
        );
        assert_eq!(
            dtcs.iter().filter(|dtc| dtc.reported_confidence == "low").count(),
            17
        );
        for dtc in dtcs {
            assert_eq!(dtc.provenance.source, SRC_BEEMUU_DTCS);
            assert_eq!(dtc.provenance.license, LICENSE_GPL3);
            assert_eq!(dtc.provenance.confidence, Confidence::ForumReported);
            assert!(!dtc.provenance.vehicle_verified());
            assert!(
                dtc.reference_url.starts_with("https://") || dtc.reference_url.starts_with("http://")
            );
        }

        let misfire = search_beemuu_dtcs(dtcs, "29cd");
        assert_eq!(misfire.len(), 1);
        assert_eq!(misfire[0].category, "MISFIRE");
        assert_eq!(misfire[0].description, "Misfire cylinder 1");
        assert_eq!(misfire[0].reported_source, "BimmerFest community list");
        assert_eq!(misfire[0].reported_confidence, "high");
        assert_eq!(
            misfire[0].reference_url,
            "https://www.bimmerfest.com/threads/error-code-2a82-and-2a99.604589/"
        );

        let extended = search_beemuu_dtcs(dtcs, "120308");
        assert_eq!(extended.len(), 1);
        assert_eq!(extended[0].category, "TURBO");
        assert_eq!(extended[0].reported_confidence, "medium");
        let b1000 = search_beemuu_dtcs(dtcs, "B1000");
        assert_eq!(b1000.len(), 1);
        assert_eq!(b1000[0].category, "AIRBAG");
        assert_eq!(search_beemuu_dtcs(dtcs, "misfire").len(), 8);
        assert_eq!(search_beemuu_dtcs(dtcs, "battery").len(), 4);

        // Conflicting and duplicate codes are kept with their sources.
        let duplicated = search_beemuu_dtcs(dtcs, "28A0");
        assert_eq!(duplicated.len(), 2);
        assert_eq!(duplicated[0].category, "TURBO");
        assert_eq!(duplicated[1].category, "THROTTLE");
        assert_ne!(duplicated[0].description, duplicated[1].description);
        let same_duplicate = search_beemuu_dtcs(dtcs, "2793");
        assert_eq!(same_duplicate.len(), 2);
        assert_eq!(same_duplicate[0].category, "BATTERY");
        assert_eq!(same_duplicate[1].category, "BATTERY");
        assert_eq!(same_duplicate[0].description, same_duplicate[1].description);

        let json = signals.to_json();
        assert_provenance_json(
            &json,
            SRC_BEEMUU_SIGNALS,
            LICENSE_GPL3,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        let signal_json = first.to_json();
        assert_provenance_json(
            &signal_json,
            SRC_BEEMUU_SIGNALS,
            LICENSE_GPL3,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(
            require_field(&signal_json, "query_kind").as_str(),
            Some("obd")
        );
        let dtc_json = misfire[0].to_json();
        assert_provenance_json(
            &dtc_json,
            SRC_BEEMUU_DTCS,
            LICENSE_GPL3,
            CONFIDENCE_FORUM_REPORTED,
        );
        assert_eq!(
            require_field(&dtc_json, "reported_confidence").as_str(),
            Some("high")
        );
    }

    #[test]
    fn parses_ford_reference_metadata() {
        let Some(db) = real_db() else { return; };
        let ford = &db.ford;
        assert_eq!(ford.lfsr_init, 0xC541A9);
        assert_eq!(ford.lfsr_taps, 0x109028);
        assert_eq!(
            ford.functions,
            vec![
                "ford_algorithm_legacy".to_string(),
                "ford_algorithm_hmac_short".to_string(),
                "ford_algorithm_hmac_long".to_string(),
                "get_unlock_key".to_string(),
                "main".to_string(),
            ]
        );
        assert_eq!(ford.header_notes.len(), 6);
        assert!(ford.header_notes[0].contains("reversed from libfnvfsa.so on the ECG2 GWM"));
        assert!(ford
            .header_notes
            .iter()
            .any(|note| note.contains("legacy 24-bit Galois LFSR cipher")));
        assert!(ford
            .header_notes
            .iter()
            .any(|note| note.contains("modern HMAC-SHA1")));
        assert_eq!(
            ford.reference_urls,
            vec!["https://flaviodgarcia.com/publications/BtB.pdf".to_string()]
        );
        assert_eq!(ford.provenance.source, SRC_FORD_GIST);
        assert_eq!(ford.provenance.license, LICENSE_UNSPECIFIED);
        assert_eq!(ford.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!ford.provenance.vehicle_verified());
        let json = ford.to_json();
        assert_provenance_json(
            &json,
            SRC_FORD_GIST,
            LICENSE_UNSPECIFIED,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(&json, "lfsr_init").as_f64(), Some(12927401.0));
        assert_eq!(require_field(&json, "lfsr_taps").as_f64(), Some(1085480.0));
    }

    #[test]
    fn malformed_inputs_return_protocol_errors() {
        assert!(parse_unlockecu_db("{").is_err());
        assert!(parse_unlockecu_db("{}").is_err());
        assert!(parse_unlockecu_db("[1]").is_err());
        assert!(parse_unlockecu_db("[{}]").is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":1,"SeedLength":2,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[]}]"#
        )
        .is_ok());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":"bad","AccessLevel":1,"SeedLength":2,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[]}]"#
        )
        .is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":-1,"SeedLength":2,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[]}]"#
        )
        .is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":1,"SeedLength":0,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[]}]"#
        )
        .is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":1,"SeedLength":2,"KeyLength":2,"Provider":"","Origin":"O","Parameters":[]}]"#
        )
        .is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":1,"SeedLength":2,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[1]}]"#
        )
        .is_err());
        assert!(parse_unlockecu_db(
            r#"[{"EcuName":"X","Aliases":[],"AccessLevel":1,"SeedLength":2,"KeyLength":2,"Provider":"P","Origin":"O","Parameters":[{"Key":5}]}]"#
        )
        .is_err());

        // Security provider metadata parser.
        assert!(parse_security_provider_cs("", "class X : SecurityProvider {}").is_err());
        assert!(parse_security_provider_cs("Bad.cs", "// no class here").is_err());
        assert!(parse_security_provider_cs("Bad.cs", "/// summary class words\nnamespace X {}").is_err());
        let minimal = parse_security_provider_cs(
            "X.cs",
            "using System;\n/// <summary>Hello</summary>\nclass X : Base { public string GetProviderName() { return \"X\"; } }",
        )
        .unwrap();
        assert_eq!(minimal.class_name, "X");
        assert_eq!(minimal.base_class.as_deref(), Some("Base"));
        assert_eq!(minimal.provider_name.as_deref(), Some("X"));
        assert_eq!(minimal.summary.as_deref(), Some("Hello"));

        // PSA keys markdown.
        assert!(parse_psa_keys("").is_err());
        assert!(parse_psa_keys("| ECU | KEY |\n|--|--|\n| X | 1234 |").is_err());
        assert!(parse_psa_keys("### Sec\n| ECU | KEY |\n|--|--|\n| X | ZZZZ |").is_err());
        assert!(parse_psa_keys("### Sec\n| ECU | KEY |\n|--|--|\n| X | 123 |").is_err());
        assert!(parse_psa_keys("### Sec\n| ECU | KEY |\n|--|--|\n| X | 1234 | extra |").is_err());
        assert!(parse_psa_keys("### Sec\n| ECU | KEY |\n| X | 1234 |\n| Y |").is_err());
        let minimal_psa = parse_psa_keys("### Sec\n| ECU | KEY |\n|--|--|\n| X | abcd / ef01 |").unwrap();
        assert_eq!(minimal_psa.entries.len(), 1);
        assert_eq!(minimal_psa.entries[0].keys, vec!["ABCD", "EF01"]);

        // Beemuu signal index JSON.
        assert!(parse_beemuu_signal_index("[]").is_err());
        assert!(parse_beemuu_signal_index(r#"{"generated_by":"g","note":"n","source":"s"}"#).is_err());
        let base_signal = |query: &str| {
            format!(
                r#"{{"generated_by":"g","note":"n","source":"s","profiles":[{{"id":"p","label":"P","param":[{{"id":"x","label":"X","query":"{query}","decode":"u8","unit":"","min":0,"max":10,"target":18}}]}}]}}"#
            )
        };
        assert!(parse_beemuu_signal_index(&base_signal("bogus:0C")).is_err());
        assert!(parse_beemuu_signal_index(&base_signal("obd:ZZ")).is_err());
        assert!(parse_beemuu_signal_index(&base_signal("obd:0C0")).is_err());
        assert!(parse_beemuu_signal_index(&base_signal("did:4002")).is_ok());
        let bad_range = r#"{"generated_by":"g","note":"n","source":"s","profiles":[{"id":"p","label":"P","param":[{"id":"x","label":"X","query":"obd:0C","decode":"u8","unit":"","min":10,"max":0,"target":18}]}]}"#;
        assert!(parse_beemuu_signal_index(bad_range).is_err());
        let missing_unit = r#"{"generated_by":"g","note":"n","source":"s","profiles":[{"id":"p","label":"P","param":[{"id":"x","label":"X","query":"obd:0C","decode":"u8","min":0,"max":10,"target":18}]}]}"#;
        assert!(parse_beemuu_signal_index(missing_unit).is_err());

        // Beemuu DTC markdown.
        assert!(parse_beemuu_dtcs("").is_err());
        assert!(parse_beemuu_dtcs("### CAT\n#### ZZZZ\n- **Description:** d\n- **Source:** s\n- **URL:** https://example.test\n- **Confidence:** high\n").is_err());
        assert!(parse_beemuu_dtcs("#### 29CD\n- **Description:** d\n- **Source:** s\n- **URL:** https://example.test\n- **Confidence:** high\n").is_err());
        assert!(parse_beemuu_dtcs("### CAT\n#### 29CD\n- **Description:** d\n- **Source:** s\n- **URL:** https://example.test\n- **Confidence:** extreme\n").is_err());
        assert!(parse_beemuu_dtcs("### CAT\n#### 29CD\n- **Description:** d\n- **Source:** s\n- **Confidence:** high\n").is_err());
        assert!(parse_beemuu_dtcs("### CAT\n#### 29CD\n- **Description:** d\n- **Source:** s\n- **URL:** ftp://example.test\n- **Confidence:** high\n").is_err());
        assert!(parse_beemuu_dtcs("### CAT\n#### 29CD\nnot a field line\n").is_err());
        let minimal_dtc = parse_beemuu_dtcs(
            "### CAT\n#### 29CD\n- **Description:** d\n- **Source:** s\n- **URL:** https://example.test/x\n- **Confidence:** HIGH\n",
        )
        .unwrap();
        assert_eq!(minimal_dtc.len(), 1);
        assert_eq!(minimal_dtc[0].code, "29CD");
        assert_eq!(minimal_dtc[0].reported_confidence, "high");

        // Ford gist reference.
        assert!(parse_ford_reference("").is_err());
        assert!(parse_ford_reference("FORD_LFSR_INIT = 0xC541A9\n").is_err());
        assert!(parse_ford_reference(
            "FORD_LFSR_INIT = 0xC541A9\nFORD_LFSR_TAPS = 0x109028\ndef other():\n    pass\n"
        )
        .is_err());
        assert!(parse_ford_reference(
            "FORD_LFSR_INIT = 0xC541A9\nFORD_LFSR_TAPS = 0x109028\ndef ford_algorithm_legacy():\n    pass\ndef ford_algorithm_hmac_short():\n    pass\ndef ford_algorithm_hmac_long():\n    pass\n"
        )
        .is_ok());

        // Command dispatch errors.
        let Some(root) = seedkey_root() else { return; };
        let err = run_seedkey_db_command(&root, "lookup", None).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
    }

    #[test]
    fn simulator_smoke_pairs_parsed_beemuu_queries_with_bmw_pack() {
        let Some(db) = real_db() else { return; };
        // Honest simulator smoke: the Beemuu signal index carries OBD PIDs
        // (`obd:..`) and UDS DIDs (`did:..`) but NO CAN request/response
        // ids. We therefore pair parsed queries with the crate's existing
        // BMW brand pack (primary ECU is the DME, 0x300/0x308) and the
        // standard functional OBD id used by ObdClient (0x7DF). We do not
        // invent any CAN id or DID.
        let brand = brands::by_id("bmw").expect("bmw brand pack");
        let dme = brand.ecus[0];
        assert_eq!((dme.request_id, dme.response_id), (0x300, 0x308));

        let rpm_signal = search_beemuu_signals(&db.beemuu.signals, "b58")
            .into_iter()
            .find(|signal| signal.id == "rpm")
            .expect("b58 rpm signal");
        let pid = u8::from_str_radix(&rpm_signal.query_code, 16).expect("grounded OBD PID");
        assert_eq!(pid, 0x0C);

        let mut mock = MockTransport::new(brand);
        let mut obd = ObdClient::new(&mut mock, SafetyMode::Simulation);
        let reading = obd.read_pid(pid).expect("simulated OBD Mode 01 read");
        assert_eq!(reading.pid, 0x0C);
        assert_eq!(reading.value, Some(780.0));
        assert_eq!(reading.text, "780 rpm");

        let did_signal = search_beemuu_signals(&db.beemuu.signals, "b58")
            .into_iter()
            .find(|signal| signal.id == "battery_v")
            .expect("b58 battery_v signal");
        let did = u16::from_str_radix(&did_signal.query_code, 16).expect("grounded UDS DID");
        assert_eq!(did, 0x4002);
        let response = simulate_read_did(dme.request_id, dme.response_id, did)
            .expect("simulated 0x22 read through ImportedTransport");
        assert!(!response.is_empty());
    }

    #[test]
    fn summary_json_and_command_helpers_carry_real_counts_and_provenance() {
        let Some(db) = real_db() else { return; };
        let Some(root) = seedkey_root() else { return; };
        let summary = summary_json(db);
        assert_provenance_json(
            &summary,
            SRC_SEEDKEY_ROOT,
            LICENSE_UNSPECIFIED,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        let unlockecu = require_field(&summary, "unlockecu");
        assert_provenance_json(
            unlockecu,
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(unlockecu, "entries").as_f64(), Some(3039.0));
        assert_eq!(require_field(unlockecu, "unique_ecus").as_f64(), Some(2237.0));
        assert_eq!(require_field(unlockecu, "providers").as_f64(), Some(42.0));
        assert_eq!(require_field(unlockecu, "aliases").as_f64(), Some(17420.0));
        assert_eq!(require_field(unlockecu, "parameters").as_f64(), Some(4421.0));
        assert_eq!(
            require_field(unlockecu, "entries_with_aliases").as_f64(),
            Some(1901.0)
        );
        assert_eq!(
            require_field(unlockecu, "provider_summary")
                .as_array()
                .map(<[Json]>::len),
            Some(42)
        );
        let security = require_field(&summary, "security_providers");
        assert_provenance_json(
            security,
            SRC_UNLOCKECU_SECURITY_DIR,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(security, "files").as_f64(), Some(43.0));
        assert_eq!(require_field(security, "reference_count").as_f64(), Some(18.0));
        let psa = require_field(&summary, "psa_keys");
        assert_provenance_json(
            psa,
            SRC_PSA_KEYS,
            LICENSE_GPL3,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(psa, "rows").as_f64(), Some(139.0));
        assert_eq!(require_field(psa, "key_values").as_f64(), Some(159.0));
        assert_eq!(require_field(psa, "unique_key_values").as_f64(), Some(147.0));
        assert_eq!(require_field(psa, "sections").as_f64(), Some(27.0));
        assert_eq!(require_field(psa, "multi_key_rows").as_f64(), Some(7.0));

        let beemuu = require_field(&summary, "beemuu");
        assert_provenance_json(
            beemuu,
            SRC_BEEMUU_ROOT,
            LICENSE_GPL3,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(beemuu, "signals").as_f64(), Some(235.0));
        assert_eq!(require_field(beemuu, "profiles").as_f64(), Some(14.0));
        assert_eq!(require_field(beemuu, "dtcs").as_f64(), Some(213.0));
        assert_eq!(require_field(beemuu, "unique_dtc_codes").as_f64(), Some(211.0));
        assert_eq!(
            require_field(beemuu, "needs_verification").as_f64(),
            Some(106.0)
        );
        let query_kinds = require_field(beemuu, "query_kinds");
        assert_eq!(require_field(query_kinds, "obd").as_f64(), Some(129.0));
        assert_eq!(require_field(query_kinds, "did").as_f64(), Some(101.0));
        assert_eq!(require_field(query_kinds, "local").as_f64(), Some(5.0));
        let reported = require_field(beemuu, "dtc_reported_confidence");
        assert_eq!(require_field(reported, "high").as_f64(), Some(152.0));
        assert_eq!(require_field(reported, "medium").as_f64(), Some(44.0));
        assert_eq!(require_field(reported, "low").as_f64(), Some(17.0));
        assert_eq!(
            require_field(beemuu, "sources")
                .as_array()
                .map(<[Json]>::len),
            Some(2)
        );
        let ford = require_field(&summary, "ford_reference");
        assert_provenance_json(
            ford,
            SRC_FORD_GIST,
            LICENSE_UNSPECIFIED,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(ford, "lfsr_init").as_f64(), Some(12927401.0));

        let lookup = lookup_ecu_json(db, "IC213");
        assert_provenance_json(
            &lookup,
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );
        assert_eq!(require_field(&lookup, "count").as_f64(), Some(124.0));
        let entries = require_field(&lookup, "entries")
            .as_array()
            .expect("entries array");
        assert_eq!(entries.len(), 124);
        assert_provenance_json(
            &entries[0],
            SRC_UNLOCKECU_DB,
            LICENSE_MIT,
            CONFIDENCE_IMPORTED_UNVERIFIED,
        );

        let beemuu_filtered = beemuu_json(db, Some("29CD"));
        assert_eq!(
            require_field(&beemuu_filtered, "signal_count").as_f64(),
            Some(0.0)
        );
        assert_eq!(
            require_field(&beemuu_filtered, "dtc_count").as_f64(),
            Some(1.0)
        );
        let beemuu_all = beemuu_json(db, None);
        assert_eq!(
            require_field(&beemuu_all, "signal_count").as_f64(),
            Some(235.0)
        );
        assert_eq!(require_field(&beemuu_all, "dtc_count").as_f64(), Some(213.0));

        let command_lookup = run_seedkey_db_command(&root, "lookup", Some("IC213"))
            .expect("lookup command");
        assert_eq!(require_field(&command_lookup, "count").as_f64(), Some(124.0));
        let command_psa = run_seedkey_db_command(&root, "psa-keys", None)
            .expect("psa-keys command");
        assert_eq!(require_field(&command_psa, "count").as_f64(), Some(139.0));
        let command_beemuu = run_seedkey_db_command(&root, "beemuu", Some("120308"))
            .expect("beemuu command");
        assert_eq!(require_field(&command_beemuu, "dtc_count").as_f64(), Some(1.0));
        assert!(matches!(
            run_seedkey_db_command(&root, "bogus", None),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            run_seedkey_db_command(&root, "summary", Some("extra")),
            Err(Error::Protocol(_))
        ));
        assert_eq!(Confidence::parse("forum_reported"), Some(Confidence::ForumReported));
        assert_eq!(Confidence::parse("verified"), None);
        assert_eq!(Confidence::OemManual.to_string(), "oem_manual");
    }
}
