//! Unified bulk DTC index from the local WP9 community sources.
//!
//! Sources parsed here (std-only, offline; `.sqlite`/`.db` binaries are never
//! touched):
//!
//! * `data/global/lucasveneno-dtc/data/processed/{merged_total_v2,generic,manufacturer}.json`
//!   — JSON arrays of records `{code, description, manufacturer, system,
//!   severity, aliases, ...}`.
//! * `data/global/sensei-caruspex/tools/dtc/{brand_codes,extended}.csv` —
//!   semicolon-separated tables. `extended.csv` has 9 columns
//!   (`code;part;args;fault;form;severity;system;detail;tier`), `brand_codes.csv`
//!   has 11 (`family;code;part;args;fault;form;severity;system;detail;tier;source`).
//! * `data/global/wal33d-dtc-database/data/source-data/*.txt` — `CODE - Description`
//!   lines; the filename stem selects the brand (`honda_codes.txt` → `honda`,
//!   `p_codes.txt`/`b_codes.txt`/`c_codes.txt`/`u_codes.txt`/`other_codes.txt`
//!   are generic/unbranded).
//! * `data/global/sensei-caruspex/tools/dtc/bmw_numbers.csv` — six-hex BMW
//!   fault numbers (`;`-separated, 11 columns). These live in a separate
//!   six-hex namespace and are parsed by [`parse_bmw_numbers_csv`] /
//!   [`BmwNumberCatalog`] / [`load_bmw_numbers`] without changing the
//!   P/C/B/U bulk index; source references and raw phrase fields are kept.
//!
//! # Normalization
//!
//! * Codes are trimmed, whitespace-collapsed, uppercased and validated as
//!   printable ASCII tokens (letters/digits plus ` _-(),./:&`, max 64 bytes,
//!   at least one alphanumeric character). This keeps real heavy-duty
//!   `SPN 84 FMI 0` and UDS/underscore codes while rejecting empty or control
//!   character junk. Descriptions and aliases are whitespace-collapsed.
//! * Brands are canonicalized to lowercase keys: trim/collapse whitespace,
//!   lowercase, then apply grounded aliases (`chevy`/`chevorlet` → `chevrolet`,
//!   `vw` → `volkswagen`, `mercedes-benz` → `mercedes`). Generic markers
//!   (`generic`, `generic/pt`, `other`, `dtcp`, `universal`, `unknown`, …)
//!   become `None` (unbranded). Corporate code families from Caruspex
//!   (`gm`, `vag`, `jlr`) stay distinct brand scopes rather than being expanded
//!   into marques.
//!
//! # Deduplication and precedence
//!
//! The unified index is keyed by `(normalized_code, normalized_brand)`; one
//! [`DtcEntry`] is stored per key. Every input row still increments
//! [`DtcBulkIndex::raw_records`], so [`DtcBulkIndex::deduped`] equals
//! `raw_records - total` (rows collapsed into an existing key). `by_brand`
//! counts entries per brand key, with unbranded entries counted under
//! `"generic"`.
//!
//! When several rows map to the same key, source precedence is:
//!
//! 1. `lucasveneno/merged_total_v2` (composite processed dataset)
//! 2. `lucasveneno/generic`
//! 3. `lucasveneno/manufacturer` (and plain `lucasveneno` parser output)
//! 4. `caruspex/brand_codes` (manufacturer code families)
//! 5. `caruspex/extended` (extended generic codes)
//! 6. `wal33d/source-data` (plain-text legacy tables)
//! 7. unknown sources (insertion order)
//!
//! The highest-precedence row supplies the primary `description`, `source`,
//! `system`, `severity` and `tier`. Lower-precedence duplicates contribute
//! their distinct descriptions and explicit aliases to the sorted `aliases`
//! list and are recorded in `sources` (sorted by precedence). A lower source
//! fills metadata fields only when the primary value is missing or
//! `"unknown"`. Equal-precedence duplicates keep the first row seen (the
//! loader processes files in sorted/deterministic order).
//!
//! # Lookup and search
//!
//! * [`DtcBulkIndex::lookup_code`]: `brand = None` prefers the generic entry,
//!   else the first branded entry ordered by brand key; `Some("generic")`
//!   (or another generic token) requires an unbranded entry; `Some(brand)`
//!   tries the canonical brand entry and falls back to the generic entry.
//!   Use [`DtcBulkIndex::lookup_code_all`] to list every brand variant.
//! * [`DtcBulkIndex::search_codes`]: whitespace-separated query tokens must all
//!   occur (case-insensitive) in code, description, brand, aliases, system,
//!   severity, tier or source. A supplied brand filters to that canonical
//!   brand (or generic only for a generic token) without fallback. Results
//!   rank exact code match, code prefix, code substring, then text match, and
//!   tie-break by code then brand key (generic first); `limit == 0` and empty
//!   queries return no results.
//!
//! JSON helpers ([`DtcBulkIndex::summary_json`], [`DtcBulkIndex::lookup_json`],
//! [`DtcBulkIndex::search_json`], [`DtcEntry::to_json`]) use fixed object key
//! order and `BTreeMap` brand/source ordering so CLI output is deterministic.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Canonical `by_brand` key for unbranded/generic entries.
pub const GENERIC_BRAND_KEY: &str = "generic";

/// Source id for `lucasveneno-dtc/data/processed/merged_total_v2.json`.
pub const SOURCE_LUCASVENENO_MERGED: &str = "lucasveneno/merged_total_v2";
/// Source id for `lucasveneno-dtc/data/processed/generic.json`.
pub const SOURCE_LUCASVENENO_GENERIC: &str = "lucasveneno/generic";
/// Source id for `lucasveneno-dtc/data/processed/manufacturer.json`.
pub const SOURCE_LUCASVENENO_MANUFACTURER: &str = "lucasveneno/manufacturer";
/// Source id for `sensei-caruspex/tools/dtc/brand_codes.csv`.
pub const SOURCE_CARUSPEX_BRAND: &str = "caruspex/brand_codes";
/// Source id for `sensei-caruspex/tools/dtc/extended.csv`.
pub const SOURCE_CARUSPEX_EXTENDED: &str = "caruspex/extended";
/// Source id for `wal33d-dtc-database/data/source-data/*.txt`.
pub const SOURCE_WAL33D: &str = "wal33d/source-data";

/// One deduplicated DTC entry in the unified index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcEntry {
    /// Normalized uppercase code (`P0301`, `SPN 84 FMI 0`, ...).
    pub code: String,
    /// Canonical lowercase brand key; `None` means generic/unbranded.
    pub brand: Option<String>,
    /// Primary description from the highest-precedence source.
    pub description: String,
    /// Distinct alternate descriptions/aliases from duplicate rows (sorted).
    pub aliases: Vec<String>,
    /// Vehicle system when known (e.g. `powertrain`, `airbag`, `hybrid`).
    pub system: Option<String>,
    /// Severity when known (`low`, `medium`, `high`, `critical`, `unknown`).
    pub severity: Option<String>,
    /// Caruspex confidence tier when known (`single`, `confirmed`).
    pub tier: Option<String>,
    /// Primary source id (see `SOURCE_*` constants).
    pub source: String,
    /// All contributing source ids, sorted by precedence then name.
    pub sources: Vec<String>,
}

impl DtcEntry {
    /// Brand key used in `by_brand`: canonical brand or `"generic"`.
    pub fn brand_key(&self) -> &str {
        self.brand.as_deref().unwrap_or(GENERIC_BRAND_KEY)
    }

    /// Deterministic JSON object for this entry (fixed key order).
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".to_string(), Json::String(self.code.clone())),
            ("brand".to_string(), opt_string_json(&self.brand)),
            (
                "description".to_string(),
                Json::String(self.description.clone()),
            ),
            (
                "aliases".to_string(),
                Json::Array(
                    self.aliases
                        .iter()
                        .map(|a| Json::String(a.clone()))
                        .collect(),
                ),
            ),
            ("system".to_string(), opt_string_json(&self.system)),
            ("severity".to_string(), opt_string_json(&self.severity)),
            ("tier".to_string(), opt_string_json(&self.tier)),
            ("source".to_string(), Json::String(self.source.clone())),
            (
                "sources".to_string(),
                Json::Array(
                    self.sources
                        .iter()
                        .map(|s| Json::String(s.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

fn opt_string_json(value: &Option<String>) -> Json {
    match value {
        Some(text) => Json::String(text.clone()),
        None => Json::Null,
    }
}

fn json_num(value: usize) -> Json {
    Json::Number(value as f64)
}

/// Summary statistics of a [`DtcBulkIndex`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcBulkStats {
    /// Number of deduplicated `(code, brand)` entries.
    pub total: usize,
    /// Number of distinct normalized codes across all brands.
    pub unique_codes: usize,
    /// Raw input rows seen before deduplication.
    pub raw_records: usize,
    /// Rows collapsed into existing keys (`raw_records - total`).
    pub deduped: usize,
    /// Entry count per brand key; unbranded entries use `"generic"`.
    pub by_brand: BTreeMap<String, usize>,
    /// Raw input rows per source id.
    pub source_counts: BTreeMap<String, usize>,
}

impl DtcBulkStats {
    /// Deterministic JSON object with fixed key order and sorted maps.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("total".to_string(), json_num(self.total)),
            ("unique_codes".to_string(), json_num(self.unique_codes)),
            ("raw_records".to_string(), json_num(self.raw_records)),
            ("deduped".to_string(), json_num(self.deduped)),
            (
                "by_brand".to_string(),
                Json::Object(
                    self.by_brand
                        .iter()
                        .map(|(brand, count)| (brand.clone(), json_num(*count)))
                        .collect(),
                ),
            ),
            (
                "sources".to_string(),
                Json::Object(
                    self.source_counts
                        .iter()
                        .map(|(source, count)| (source.clone(), json_num(*count)))
                        .collect(),
                ),
            ),
        ])
    }
}

/// Unified deduplicated DTC index (`(code, brand)` → [`DtcEntry`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtcBulkIndex {
    entries: BTreeMap<(String, Option<String>), DtcEntry>,
    raw_records: usize,
    by_brand: BTreeMap<String, usize>,
    source_counts: BTreeMap<String, usize>,
}

impl DtcBulkIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build an index from raw entries (dedupe/precedence rules apply).
    pub fn from_entries<I: IntoIterator<Item = DtcEntry>>(entries: I) -> Self {
        let mut index = Self::new();
        index.merge_entries(entries);
        index
    }

    /// Merge raw entries into this index.
    pub fn merge_entries<I: IntoIterator<Item = DtcEntry>>(&mut self, entries: I) {
        for entry in entries {
            self.add_entry(entry);
        }
    }

    /// Insert one raw row; duplicates merge according to module precedence.
    pub fn add_entry(&mut self, mut entry: DtcEntry) {
        self.raw_records += 1;
        *self.source_counts.entry(entry.source.clone()).or_insert(0) += 1;
        if entry.sources.is_empty() {
            entry.sources.push(entry.source.clone());
        }
        let primary_desc = entry.description.clone();
        normalize_entry_aliases(&mut entry, &primary_desc);
        normalize_entry_sources(&mut entry);

        let key = (entry.code.clone(), entry.brand.clone());
        if !self.entries.contains_key(&key) {
            *self.by_brand.entry(entry.brand_key().to_string()).or_insert(0) += 1;
            self.entries.insert(key, entry);
            return;
        }
        let existing = self.entries.get_mut(&key).expect("key checked above");
        if source_rank(&entry.source) < source_rank(&existing.source) {
            let old = std::mem::replace(existing, entry);
            promote_with_secondary(existing, old);
        } else {
            promote_with_secondary(existing, entry);
        }
        let primary_desc = existing.description.clone();
        normalize_entry_aliases(existing, &primary_desc);
        normalize_entry_sources(existing);
    }

    /// Deduplicated entry count.
    pub fn total(&self) -> usize {
        self.entries.len()
    }

    pub fn len(&self) -> usize {
        self.total()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Raw input rows before deduplication.
    pub fn raw_records(&self) -> usize {
        self.raw_records
    }

    /// Number of raw rows collapsed into existing entries.
    pub fn deduped(&self) -> usize {
        self.raw_records.saturating_sub(self.entries.len())
    }

    /// Number of distinct normalized codes.
    pub fn unique_codes(&self) -> usize {
        let mut count = 0usize;
        let mut previous: Option<&str> = None;
        for (code, _) in self.entries.keys() {
            if previous != Some(code.as_str()) {
                count += 1;
                previous = Some(code.as_str());
            }
        }
        count
    }

    /// Entry count per brand key (`"generic"` for unbranded).
    pub fn by_brand(&self) -> &BTreeMap<String, usize> {
        &self.by_brand
    }

    /// Raw row count per source id.
    pub fn source_counts(&self) -> &BTreeMap<String, usize> {
        &self.source_counts
    }

    /// Snapshot of all summary statistics.
    pub fn stats(&self) -> DtcBulkStats {
        DtcBulkStats {
            total: self.total(),
            unique_codes: self.unique_codes(),
            raw_records: self.raw_records,
            deduped: self.deduped(),
            by_brand: self.by_brand.clone(),
            source_counts: self.source_counts.clone(),
        }
    }

    /// Iterate entries in deterministic `(code, brand)` order (generic first).
    pub fn entries(&self) -> impl Iterator<Item = &DtcEntry> {
        self.entries.values()
    }

    /// Look up one entry for `code` using the brand rules documented at module
    /// level (exact brand then generic fallback; `None` prefers generic).
    pub fn lookup_code(&self, code: &str, brand: Option<&str>) -> Option<&DtcEntry> {
        let code = normalize_code(code)?;
        match brand_filter(brand) {
            None => self
                .entries
                .get(&(code.clone(), None))
                .or_else(|| self.first_for_code(&code)),
            Some(None) => self.entries.get(&(code, None)),
            Some(Some(brand_key)) => self
                .entries
                .get(&(code.clone(), Some(brand_key)))
                .or_else(|| self.entries.get(&(code, None))),
        }
    }

    /// All entries for `code` matching the brand filter (no fallback).
    pub fn lookup_code_all(&self, code: &str, brand: Option<&str>) -> Vec<&DtcEntry> {
        let Some(code) = normalize_code(code) else {
            return Vec::new();
        };
        match brand_filter(brand) {
            None => self
                .entries
                .range((code.clone(), None)..)
                .take_while(|((entry_code, _), _)| entry_code == &code)
                .map(|(_, entry)| entry)
                .collect(),
            Some(None) => self
                .entries
                .get(&(code, None))
                .into_iter()
                .collect(),
            Some(Some(brand_key)) => self
                .entries
                .get(&(code, Some(brand_key)))
                .into_iter()
                .collect(),
        }
    }

    fn first_for_code(&self, code: &str) -> Option<&DtcEntry> {
        self.entries
            .range((code.to_string(), None)..)
            .take_while(|((entry_code, _), _)| entry_code == code)
            .map(|(_, entry)| entry)
            .next()
    }

    /// Search codes/descriptions with optional brand filter and deterministic
    /// ranking. See module docs for matching and ordering rules.
    pub fn search_codes(
        &self,
        query: &str,
        brand: Option<&str>,
        limit: usize,
    ) -> Vec<&DtcEntry> {
        if limit == 0 {
            return Vec::new();
        }
        let query_norm = clean_text(query).to_ascii_lowercase();
        if query_norm.is_empty() {
            return Vec::new();
        }
        let filter = brand_filter(brand);
        let tokens: Vec<&str> = query_norm.split(' ').filter(|t| !t.is_empty()).collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, &DtcEntry)> = Vec::new();
        for entry in self.entries.values() {
            if !entry_matches_brand_filter(entry, filter.as_ref()) {
                continue;
            }
            let haystack = search_haystack(entry);
            if !tokens.iter().all(|token| haystack.contains(token)) {
                continue;
            }
            let code_lower = entry.code.to_ascii_lowercase();
            let score = if code_lower == query_norm {
                0
            } else if code_lower.starts_with(&query_norm) {
                1
            } else if code_lower.contains(&query_norm) {
                2
            } else {
                3
            };
            hits.push((score, entry));
        }
        hits.sort_by(|(score_a, a), (score_b, b)| {
            score_a
                .cmp(score_b)
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| brand_sort_key(a).cmp(brand_sort_key(b)))
                .then_with(|| a.description.cmp(&b.description))
        });
        hits.truncate(limit);
        hits.into_iter().map(|(_, entry)| entry).collect()
    }

    /// Deterministic summary JSON for CLI output.
    pub fn summary_json(&self) -> Json {
        self.stats().to_json()
    }

    /// Deterministic entry JSON for [`lookup_code`](Self::lookup_code), or
    /// [`Json::Null`] when absent.
    pub fn lookup_json(&self, code: &str, brand: Option<&str>) -> Json {
        match self.lookup_code(code, brand) {
            Some(entry) => entry.to_json(),
            None => Json::Null,
        }
    }

    /// Deterministic JSON array for [`search_codes`](Self::search_codes).
    pub fn search_json(&self, query: &str, brand: Option<&str>, limit: usize) -> Json {
        Json::Array(
            self.search_codes(query, brand, limit)
                .into_iter()
                .map(DtcEntry::to_json)
                .collect(),
        )
    }
}

fn search_haystack(entry: &DtcEntry) -> String {
    let mut parts: Vec<String> = vec![
        entry.code.clone(),
        entry.description.clone(),
        entry.brand_key().to_string(),
    ];
    parts.extend(entry.aliases.iter().cloned());
    if let Some(system) = &entry.system {
        parts.push(system.clone());
    }
    if let Some(severity) = &entry.severity {
        parts.push(severity.clone());
    }
    if let Some(tier) = &entry.tier {
        parts.push(tier.clone());
    }
    parts.push(entry.source.clone());
    parts.extend(entry.sources.iter().cloned());
    parts.join(" ").to_ascii_lowercase()
}

fn brand_sort_key(entry: &DtcEntry) -> &str {
    entry.brand.as_deref().unwrap_or("")
}

/// Source precedence rank (lower number = higher precedence).
fn source_rank(source: &str) -> u8 {
    match source {
        SOURCE_LUCASVENENO_MERGED => 0,
        SOURCE_LUCASVENENO_GENERIC => 1,
        SOURCE_LUCASVENENO_MANUFACTURER | "lucasveneno" => 2,
        SOURCE_CARUSPEX_BRAND | "caruspex" => 3,
        SOURCE_CARUSPEX_EXTENDED => 4,
        SOURCE_WAL33D | "wal33d" => 5,
        _ => 6,
    }
}

fn promote_with_secondary(primary: &mut DtcEntry, secondary: DtcEntry) {
    if !secondary.description.is_empty() && secondary.description != primary.description {
        push_unique(&mut primary.aliases, &secondary.description);
    }
    for alias in &secondary.aliases {
        if !alias.is_empty() && alias != &primary.description {
            push_unique(&mut primary.aliases, alias);
        }
    }
    push_unique(&mut primary.sources, &secondary.source);
    for source in &secondary.sources {
        if !source.is_empty() {
            push_unique(&mut primary.sources, source);
        }
    }
    fill_meta(&mut primary.system, &secondary.system);
    fill_meta(&mut primary.severity, &secondary.severity);
    fill_meta(&mut primary.tier, &secondary.tier);
}

fn fill_meta(target: &mut Option<String>, candidate: &Option<String>) {
    let missing = match target.as_deref() {
        None => true,
        Some(value) => value.trim().is_empty() || value.eq_ignore_ascii_case("unknown"),
    };
    if !missing {
        return;
    }
    if let Some(value) = candidate.as_deref() {
        let value = value.trim();
        if !value.is_empty() && !value.eq_ignore_ascii_case("unknown") {
            *target = Some(value.to_string());
        }
    }
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if item.is_empty() {
        return;
    }
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_string());
    }
}

fn normalize_entry_aliases(entry: &mut DtcEntry, primary_description: &str) {
    entry
        .aliases
        .retain(|alias| !alias.is_empty() && alias != primary_description);
    entry.aliases.sort();
    entry.aliases.dedup();
}

fn normalize_entry_sources(entry: &mut DtcEntry) {
    if !entry.source.is_empty() {
        push_unique(&mut entry.sources, &entry.source);
    }
    entry.sources.sort_by(|a, b| {
        source_rank(a)
            .cmp(&source_rank(b))
            .then_with(|| a.cmp(b))
    });
    entry.sources.dedup();
}

/// Collapse internal whitespace runs and trim.
fn clean_text(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_generic_brand_token(cleaned_lower: &str) -> bool {
    matches!(
        cleaned_lower,
        "generic"
            | "generic/pt"
            | "generic / pt"
            | "other"
            | "dtcp"
            | "universal"
            | "all"
            | "unknown"
            | "n/a"
            | "na"
            | "none"
            | "-"
    )
}

/// Normalize a DTC code: trim/collapse whitespace, uppercase, validate.
/// Returns `None` for empty, overlong, control-character or non-printable
/// codes lacking alphanumeric content.
pub fn normalize_code(raw: &str) -> Option<String> {
    let cleaned = clean_text(raw).trim_matches('"').to_string();
    if cleaned.is_empty() || cleaned.len() > 64 {
        return None;
    }
    let mut has_alnum = false;
    for ch in cleaned.chars() {
        if ch.is_ascii_alphanumeric() {
            has_alnum = true;
        } else if !matches!(ch, ' ' | '_' | '-' | '(' | ')' | ',' | '.' | '/' | ':' | '&') {
            return None;
        }
    }
    if !has_alnum {
        return None;
    }
    Some(cleaned.to_ascii_uppercase())
}

/// Normalize a brand label to a canonical lowercase key. Generic markers
/// return `None`. See module docs for alias rules.
pub fn normalize_brand(raw: &str) -> Option<String> {
    let cleaned = clean_text(raw);
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if is_generic_brand_token(&lower) {
        return None;
    }
    let canonical = match lower.as_str() {
        "chevy" | "chevorlet" | "chevrolet" => "chevrolet",
        "vw" | "volkswagen" => "volkswagen",
        "mercedes" | "mercedes-benz" | "mercedesbenz" => "mercedes",
        "general motors" => "gm",
        _ => return Some(lower),
    };
    Some(canonical.to_string())
}

fn brand_filter(brand: Option<&str>) -> Option<Option<String>> {
    let raw = brand?;
    let cleaned = clean_text(raw);
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    if is_generic_brand_token(&lower) {
        return Some(None);
    }
    Some(normalize_brand(&cleaned))
}

fn entry_matches_brand_filter(entry: &DtcEntry, filter: Option<&Option<String>>) -> bool {
    match filter {
        None => true,
        Some(None) => entry.brand.is_none(),
        Some(Some(wanted)) => entry.brand.as_deref() == Some(wanted.as_str()),
    }
}

fn optional_text_field(item: &Json, key: &str) -> Result<Option<String>> {
    match item.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => {
            let cleaned = clean_text(text);
            if cleaned.is_empty() {
                Ok(None)
            } else {
                Ok(Some(cleaned))
            }
        }
        Some(_) => Err(Error::Protocol(format!(
            "lucasveneno json: field '{key}' must be a string or null"
        ))),
    }
}

/// Parse one lucasveneno processed JSON array (`merged_total_v2.json`,
/// `generic.json` or `manufacturer.json` schema) into normalized raw entries.
/// Entries are labelled with the plain source id `"lucasveneno"`; the
/// directory loader assigns the file-specific precedence labels.
///
/// Malformed JSON, wrong root/record types, empty descriptions, invalid codes
/// and non-string aliases are errors.
pub fn parse_lucasveneno_json(input: &str) -> Result<Vec<DtcEntry>> {
    parse_lucasveneno_json_as(input, "lucasveneno")
}

fn parse_lucasveneno_json_as(input: &str, source: &str) -> Result<Vec<DtcEntry>> {
    let root = json::parse(input)
        .map_err(|e| Error::Protocol(format!("lucasveneno json: {e}")))?;
    let records = root.as_array().ok_or_else(|| {
        Error::Protocol("lucasveneno json: expected top-level array".to_string())
    })?;
    let mut out = Vec::with_capacity(records.len());
    for (idx, item) in records.iter().enumerate() {
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "lucasveneno json record {idx}: expected object"
            )));
        }
        let raw_code = item.get("code").and_then(Json::as_str).ok_or_else(|| {
            Error::Protocol(format!(
                "lucasveneno json record {idx}: missing or non-string 'code'"
            ))
        })?;
        let code = normalize_code(raw_code).ok_or_else(|| {
            Error::Protocol(format!(
                "lucasveneno json record {idx}: invalid code {raw_code:?}"
            ))
        })?;
        let raw_description =
            item.get("description")
                .and_then(Json::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "lucasveneno json record {idx}: missing or non-string 'description'"
                    ))
                })?;
        let description = clean_text(raw_description);
        if description.is_empty() {
            return Err(Error::Protocol(format!(
                "lucasveneno json record {idx}: empty description"
            )));
        }
        let brand = match item.get("manufacturer") {
            None | Some(Json::Null) => None,
            Some(Json::String(text)) => normalize_brand(text),
            Some(_) => {
                return Err(Error::Protocol(format!(
                    "lucasveneno json record {idx}: 'manufacturer' must be a string or null"
                )))
            }
        };
        let system = optional_text_field(item, "system")?
            .map(|text| text.to_ascii_lowercase());
        let severity = optional_text_field(item, "severity")?
            .map(|text| text.to_ascii_lowercase());
        let mut aliases = Vec::new();
        match item.get("aliases") {
            None | Some(Json::Null) => {}
            Some(Json::Array(values)) => {
                for (alias_idx, value) in values.iter().enumerate() {
                    let Some(text) = value.as_str() else {
                        return Err(Error::Protocol(format!(
                            "lucasveneno json record {idx}: alias {alias_idx} must be a string"
                        )));
                    };
                    let cleaned = clean_text(text);
                    if !cleaned.is_empty() {
                        aliases.push(cleaned);
                    }
                }
            }
            Some(_) => {
                return Err(Error::Protocol(format!(
                    "lucasveneno json record {idx}: 'aliases' must be an array"
                )))
            }
        }
        let mut entry = DtcEntry {
            code,
            brand,
            description,
            aliases,
            system,
            severity,
            tier: None,
            source: source.to_string(),
            sources: vec![source.to_string()],
        };
        let primary = entry.description.clone();
        normalize_entry_aliases(&mut entry, &primary);
        normalize_entry_sources(&mut entry);
        out.push(entry);
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaruspexLayout {
    Extended,
    Brand,
}

fn parse_caruspex_optional(raw: &str) -> Option<String> {
    let cleaned = clean_text(raw).to_ascii_lowercase();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Parse one Sensei-Caruspex DTC CSV file (semicolon-separated; `#` comment
/// lines skipped). Layout is auto-detected from the column count: 9 columns =
/// `extended.csv` (generic, brand `None`), 11 columns = `brand_codes.csv`
/// (brand from column 0). Mixed layouts, wrong column counts, empty
/// codes/descriptions/brand families and files without data rows are errors.
pub fn parse_caruspex_dtc_csv(input: &str) -> Result<Vec<DtcEntry>> {
    let mut layout: Option<CaruspexLayout> = None;
    let mut out = Vec::new();
    let mut saw_any_non_comment = false;
    for (line_idx, raw_line) in input.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        // Tolerate an un-commented header row in synthetic inputs.
        if !saw_any_non_comment {
            saw_any_non_comment = true;
            let first = line.split(';').next().unwrap_or("").trim();
            if first.eq_ignore_ascii_case("code") || first.eq_ignore_ascii_case("family") {
                continue;
            }
        }
        let cols: Vec<&str> = line.split(';').collect();
        let row_layout = match cols.len() {
            9 => CaruspexLayout::Extended,
            11 => CaruspexLayout::Brand,
            other => {
                return Err(Error::Protocol(format!(
                    "caruspex csv line {line_no}: expected 9 or 11 ';'-separated columns, got {other}"
                )))
            }
        };
        if let Some(expected) = layout {
            if expected != row_layout {
                return Err(Error::Protocol(format!(
                    "caruspex csv line {line_no}: mixed 9-column extended and 11-column brand rows"
                )));
            }
        } else {
            layout = Some(row_layout);
        }
        let (source, brand_col, code_col, desc_col, sev_col, sys_col, tier_col) =
            match row_layout {
                CaruspexLayout::Extended => (
                    SOURCE_CARUSPEX_EXTENDED,
                    None,
                    0usize,
                    1usize,
                    5usize,
                    6usize,
                    8usize,
                ),
                CaruspexLayout::Brand => (
                    SOURCE_CARUSPEX_BRAND,
                    Some(0usize),
                    1usize,
                    2usize,
                    6usize,
                    7usize,
                    9usize,
                ),
            };
        let brand = match brand_col {
            None => None,
            Some(col) => {
                let family = cols[col].trim();
                if family.is_empty() {
                    return Err(Error::Protocol(format!(
                        "caruspex csv line {line_no}: empty brand family"
                    )));
                }
                normalize_brand(family)
            }
        };
        let code = normalize_code(cols[code_col]).ok_or_else(|| {
            Error::Protocol(format!(
                "caruspex csv line {line_no}: invalid code {:?}",
                cols[code_col].trim()
            ))
        })?;
        let description = clean_text(cols[desc_col]);
        if description.is_empty() {
            return Err(Error::Protocol(format!(
                "caruspex csv line {line_no}: empty description"
            )));
        }
        out.push(DtcEntry {
            code,
            brand,
            description,
            aliases: Vec::new(),
            system: parse_caruspex_optional(cols[sys_col]),
            severity: parse_caruspex_optional(cols[sev_col]),
            tier: parse_caruspex_optional(cols[tier_col]),
            source: source.to_string(),
            sources: vec![source.to_string()],
        });
    }
    if out.is_empty() {
        return Err(Error::Protocol(
            "caruspex csv: no data rows".to_string(),
        ));
    }
    Ok(out)
}

fn wal_brand_from_hint(hint: Option<&str>) -> Option<String> {
    let hint = hint?.trim();
    if hint.is_empty() {
        return None;
    }
    let file = Path::new(hint)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(hint);
    let lower = file.to_ascii_lowercase();
    let without_ext = lower.strip_suffix(".txt").unwrap_or(&lower);
    let stem = without_ext
        .strip_suffix("_codes")
        .unwrap_or(without_ext);
    match stem {
        "p" | "b" | "c" | "u" | "other" => None,
        _ => normalize_brand(stem),
    }
}

/// Parse one Wal33D `source-data/*.txt` file (`CODE - Description` per line;
/// blank lines and `#` comments skipped). `brand_hint` may be a filename,
/// stem, or brand (`"honda_codes.txt"`, `"honda_codes"`, `"honda"`); the
/// generic stems `p`/`b`/`c`/`u`/`other` and `None` yield unbranded entries.
/// A line without `" - "`, an invalid code or an empty description is an
/// error; files without data rows are errors.
pub fn parse_wal33d_txt(input: &str, brand_hint: Option<&str>) -> Result<Vec<DtcEntry>> {
    let brand = wal_brand_from_hint(brand_hint);
    let mut out = Vec::new();
    for (line_idx, raw_line) in input.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((raw_code, raw_description)) = line.split_once(" - ") else {
            return Err(Error::Protocol(format!(
                "wal33d txt line {line_no}: expected 'CODE - Description'"
            )));
        };
        let code = normalize_code(raw_code).ok_or_else(|| {
            Error::Protocol(format!(
                "wal33d txt line {line_no}: invalid code {:?}",
                raw_code.trim()
            ))
        })?;
        let description = clean_text(raw_description);
        if description.is_empty() {
            return Err(Error::Protocol(format!(
                "wal33d txt line {line_no}: empty description"
            )));
        }
        out.push(DtcEntry {
            code,
            brand: brand.clone(),
            description,
            aliases: Vec::new(),
            system: None,
            severity: None,
            tier: None,
            source: SOURCE_WAL33D.to_string(),
            sources: vec![SOURCE_WAL33D.to_string()],
        });
    }
    if out.is_empty() {
        return Err(Error::Protocol("wal33d txt: no data rows".to_string()));
    }
    Ok(out)
}

fn path_error(path: &Path, err: Error) -> Error {
    match err {
        Error::Protocol(message) => {
            Error::Protocol(format!("{}: {message}", path.display()))
        }
        other => other,
    }
}

fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))
}

fn load_lucasveneno(index: &mut DtcBulkIndex, root: &Path, loaded: &mut usize) -> Result<()> {
    let dir = root
        .join("lucasveneno-dtc")
        .join("data")
        .join("processed");
    let files = [
        ("merged_total_v2.json", SOURCE_LUCASVENENO_MERGED),
        ("generic.json", SOURCE_LUCASVENENO_GENERIC),
        ("manufacturer.json", SOURCE_LUCASVENENO_MANUFACTURER),
    ];
    for (file, source) in files {
        let path = dir.join(file);
        if !path.is_file() {
            continue;
        }
        let text = read_text(&path)?;
        let entries = parse_lucasveneno_json_as(&text, source)
            .map_err(|e| path_error(&path, e))?;
        index.merge_entries(entries);
        *loaded += 1;
    }
    Ok(())
}

fn load_caruspex(index: &mut DtcBulkIndex, root: &Path, loaded: &mut usize) -> Result<()> {
    let dir = root.join("sensei-caruspex").join("tools").join("dtc");
    // Explicit order: brand-specific table before extended generic table
    // (precedence rank also enforces this when rows collide).
    for file in ["brand_codes.csv", "extended.csv"] {
        let path = dir.join(file);
        if !path.is_file() {
            continue;
        }
        let text = read_text(&path)?;
        let entries =
            parse_caruspex_dtc_csv(&text).map_err(|e| path_error(&path, e))?;
        index.merge_entries(entries);
        *loaded += 1;
    }
    Ok(())
}

fn load_wal33d(index: &mut DtcBulkIndex, root: &Path, loaded: &mut usize) -> Result<()> {
    let dir = root
        .join("wal33d-dtc-database")
        .join("data")
        .join("source-data");
    if !dir.is_dir() {
        return Ok(());
    }
    let read_dir = std::fs::read_dir(&dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in read_dir {
        let entry = entry
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let is_txt = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
        if path.is_file() && is_txt {
            files.push(path);
        }
    }
    files.sort();
    for path in files {
        let text = read_text(&path)?;
        let hint = path.file_name().and_then(|name| name.to_str());
        let entries =
            parse_wal33d_txt(&text, hint).map_err(|e| path_error(&path, e))?;
        index.merge_entries(entries);
        *loaded += 1;
    }
    Ok(())
}

/// Load the unified bulk DTC index from the local `data/global` directory
/// (or a parent `data` directory that contains `global/`).
///
/// Expected layout under the resolved root:
/// * `lucasveneno-dtc/data/processed/{merged_total_v2,generic,manufacturer}.json`
/// * `sensei-caruspex/tools/dtc/{brand_codes,extended}.csv`
/// * `wal33d-dtc-database/data/source-data/*.txt` (sorted, `.txt` only;
///   `.sqlite`/`.db` files are ignored)
///
/// Missing individual source files/subdirectories are skipped so partial
/// mirrors still load; a missing/unreadable root directory, a malformed
/// present file, or a directory with no recognized source files is an error.
pub fn load_dtc_bulk_dir(dir: &str) -> Result<DtcBulkIndex> {
    let root = Path::new(dir);
    let meta = std::fs::metadata(root)
        .map_err(|e| Error::Io(format!("stat {dir}: {e}")))?;
    if !meta.is_dir() {
        return Err(Error::Io(format!("{dir}: not a directory")));
    }
    let root: PathBuf = if !root.join("lucasveneno-dtc").exists()
        && !root.join("sensei-caruspex").exists()
        && !root.join("wal33d-dtc-database").exists()
        && root.join("global").is_dir()
    {
        root.join("global")
    } else {
        root.to_path_buf()
    };
    let mut index = DtcBulkIndex::new();
    let mut loaded = 0usize;
    load_lucasveneno(&mut index, &root, &mut loaded)?;
    load_caruspex(&mut index, &root, &mut loaded)?;
    load_wal33d(&mut index, &root, &mut loaded)?;
    if loaded == 0 {
        return Err(Error::Protocol(format!(
            "dtc bulk: no recognized source files under {dir}"
        )));
    }
    Ok(index)
}

// ---------------------------------------------------------------------------
// BMW six-hex fault numbers (`sensei-caruspex/tools/dtc/bmw_numbers.csv`)
// ---------------------------------------------------------------------------

/// Source id for `sensei-caruspex/tools/dtc/bmw_numbers.csv`.
pub const SOURCE_CARUSPEX_BMW_NUMBERS: &str = "caruspex/bmw_numbers";

/// Human-readable provenance for the BMW six-hex number table.
pub const BMW_NUMBERS_PROVENANCE: &str =
    "BMW service bulletins in NHTSA's public data set (public domain); wording from Caruspex phrases";

const BMW_SEVERITIES: &[&str] = &["info", "low", "medium", "high", "critical"];
const BMW_SYSTEMS: &[&str] = &[
    "unknown",
    "fuel",
    "intake",
    "throttle",
    "ignition",
    "timing",
    "injection",
    "turbo",
    "cooling",
    "lubrication",
    "exhaust",
    "egr",
    "evap",
    "diesel",
    "charging",
    "engine",
    "transmission",
    "hybrid",
    "network",
    "brakes",
    "steering",
    "chassis",
    "airbag",
    "body",
    "security",
    "climate",
];

/// One row of `bmw_numbers.csv`: a six-hex-digit fault number reported by
/// newer BMW/Mini/Rolls-Royce control units, composed from phrase keys.
///
/// The raw `part`, `args`, `fault`, `form`, `severity`, `system`, `detail`,
/// `tier` and `source` fields are preserved so callers can render or audit the
/// row without losing provenance. `source` holds the original comma-separated
/// NHTSA bulletin ids; `sources` is the validated list. An empty `fault`
/// means the part phrase is the whole description (never append a dash or a
/// made-up placeholder), and a missing number lookup returns `None` rather
/// than a fabricated description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BmwNumberEntry {
    /// Six uppercase hex digits, e.g. `01D89A`.
    pub number: String,
    /// Control unit named in the bulletin (`APM`, `DME`, ...), if any.
    pub unit: Option<String>,
    /// English part phrase key from Caruspex `phrases.py`.
    pub part: String,
    /// Arguments for `%1`..`%9` in `part` (split from `args` by `|`).
    pub args: Vec<String>,
    /// English fault phrase key, or `None` when the part says it all.
    pub fault: Option<String>,
    /// `-` = `part - fault`, `:` = `fault: part` (`lead`).
    pub form: char,
    /// `info`, `low`, `medium`, `high` or `critical`.
    pub severity: String,
    /// Caruspex system key (`network`, `engine`, ...).
    pub system: String,
    /// Caruspex detail-block key, if any.
    pub detail: Option<String>,
    /// `single` or `confirmed`.
    pub tier: String,
    /// Original comma-separated source references, preserved verbatim.
    pub source: String,
    /// Validated source references (NHTSA bulletin ids).
    pub sources: Vec<String>,
}

impl BmwNumberEntry {
    /// True when two independent sources confirm the meaning.
    pub fn is_confirmed(&self) -> bool {
        self.tier == "confirmed"
    }

    /// True for the rare `fault: part` form.
    pub fn is_lead_form(&self) -> bool {
        self.form == ':'
    }

    /// Fill `%1`..`%9` placeholders in `part` with `args` exactly like the
    /// upstream Caruspex table renderer.
    pub fn filled_part(&self) -> String {
        fill_bmw_placeholders(&self.part, &self.args)
    }

    /// Render the English description without inventing any placeholder for
    /// rows whose `fault` column is empty.
    pub fn description(&self) -> String {
        let part = self.filled_part();
        let Some(fault) = self.fault.as_deref() else {
            return part;
        };
        if self.form == ':' {
            format!("{fault}: {part}")
        } else {
            format!("{part} - {fault}")
        }
    }

    /// Deterministic JSON representation including raw fields and rendered
    /// description.
    pub fn to_json(&self) -> Json {
        let opt = |value: &Option<String>| {
            value
                .as_ref()
                .map_or(Json::Null, |v| Json::String(v.clone()))
        };
        Json::Object(vec![
            ("number".into(), Json::String(self.number.clone())),
            ("unit".into(), opt(&self.unit)),
            ("part".into(), Json::String(self.part.clone())),
            ("args".into(), Json::String(self.args.join("|"))),
            ("fault".into(), opt(&self.fault)),
            ("form".into(), Json::String(self.form.to_string())),
            ("severity".into(), Json::String(self.severity.clone())),
            ("system".into(), Json::String(self.system.clone())),
            ("detail".into(), opt(&self.detail)),
            ("tier".into(), Json::String(self.tier.clone())),
            ("source".into(), Json::String(self.source.clone())),
            (
                "sources".into(),
                Json::Array(
                    self.sources
                        .iter()
                        .map(|s| Json::String(s.clone()))
                        .collect(),
                ),
            ),
            ("description".into(), Json::String(self.description())),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }
}

fn fill_bmw_placeholders(phrase: &str, args: &[String]) -> String {
    if args.is_empty() {
        return phrase.to_string();
    }
    let mut out = String::with_capacity(phrase.len() + 8);
    let mut chars = phrase.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%' {
            if let Some(digit) = chars.peek().and_then(|d| d.to_digit(10)) {
                let index = digit as usize;
                if (1..=args.len()).contains(&index) {
                    chars.next();
                    out.push_str(&args[index - 1]);
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

fn bmw_placeholders(part: &str) -> BTreeSet<usize> {
    let chars: Vec<char> = part.chars().collect();
    let mut out = BTreeSet::new();
    for pair in chars.windows(2) {
        if pair[0] == '%' {
            if let Some(digit) = pair[1].to_digit(10) {
                if (1..=9).contains(&digit) {
                    out.insert(digit as usize);
                }
            }
        }
    }
    out
}

fn bmw_line_error(line: usize, msg: impl AsRef<str>) -> Error {
    Error::Protocol(format!("bmw_numbers.csv line {line}: {}", msg.as_ref()))
}

fn split_bmw_semicolon_record(line: &str, line_no: usize) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut quoted = false;
    let mut field_started = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if !field_started => {
                in_quotes = true;
                quoted = true;
                field_started = true;
            }
            '"' => {
                return Err(bmw_line_error(line_no, "unexpected quote in field"));
            }
            ';' => {
                fields.push(std::mem::take(&mut field).trim().to_string());
                quoted = false;
                field_started = false;
            }
            other => {
                if quoted {
                    return Err(bmw_line_error(
                        line_no,
                        "unexpected character after closing quote",
                    ));
                }
                field.push(other);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err(bmw_line_error(line_no, "unterminated quoted field"));
    }
    fields.push(field.trim().to_string());
    Ok(fields)
}

fn validate_bmw_source_ref(ref_id: &str, line_no: usize) -> Result<()> {
    if ref_id.len() != 8 || !ref_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bmw_line_error(
            line_no,
            format!("source reference '{ref_id}' must be 8 digits"),
        ));
    }
    Ok(())
}

/// Parse `bmw_numbers.csv` (semicolon-separated, `#` comment lines) into
/// deterministic sorted entries. Enforces the upstream schema rules:
/// 11 fields, six uppercase hex digits, unique sorted numbers, valid
/// form/fault pairing, severity/system keys, tier/source multiplicity,
/// placeholder/arg match and `[A-Z0-9]{1,3}` args.
pub fn parse_bmw_numbers_csv(input: &str) -> Result<Vec<BmwNumberEntry>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut entries: Vec<BmwNumberEntry> = Vec::new();
    let mut previous_number: Option<String> = None;
    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let fields = split_bmw_semicolon_record(line, line_no)?;
        if fields.len() != 11 {
            return Err(bmw_line_error(
                line_no,
                format!("expected 11 fields, got {}", fields.len()),
            ));
        }
        let number = fields[0].clone();
        if number.len() != 6
            || !number
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
        {
            return Err(bmw_line_error(
                line_no,
                format!("number '{number}' is not six uppercase hex digits"),
            ));
        }
        if let Some(prev) = &previous_number {
            if number == *prev {
                return Err(bmw_line_error(
                    line_no,
                    format!("number {number} listed twice"),
                ));
            }
            if number < *prev {
                return Err(bmw_line_error(
                    line_no,
                    format!("number {number} is not sorted after {prev}"),
                ));
            }
        }
        previous_number = Some(number.clone());

        let unit = if fields[1].is_empty() {
            None
        } else {
            Some(fields[1].clone())
        };
        let part = fields[2].clone();
        if part.trim().is_empty() {
            return Err(bmw_line_error(line_no, "empty part phrase"));
        }
        let args_raw = &fields[3];
        let args: Vec<String> = if args_raw.is_empty() {
            Vec::new()
        } else {
            args_raw
                .split('|')
                .map(|a| a.trim().to_string())
                .collect()
        };
        if args.iter().any(|arg| {
            arg.is_empty()
                || arg.len() > 3
                || !arg
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        }) {
            return Err(bmw_line_error(
                line_no,
                format!("bad args '{args_raw}'"),
            ));
        }
        let placeholders = bmw_placeholders(&part);
        let expected: BTreeSet<usize> = (1..=args.len()).collect();
        if placeholders != expected {
            return Err(bmw_line_error(
                line_no,
                format!(
                    "part placeholders {placeholders:?} do not match {} args",
                    args.len()
                ),
            ));
        }
        let fault = if fields[4].is_empty() {
            None
        } else {
            Some(fields[4].clone())
        };
        let form = match fields[5].as_str() {
            "-" => '-',
            ":" => ':',
            other => {
                return Err(bmw_line_error(
                    line_no,
                    format!("form must be '-' or ':', got '{other}'"),
                ))
            }
        };
        if form == ':' && fault.is_none() {
            return Err(bmw_line_error(line_no, "':' form requires a fault"));
        }
        let severity = fields[6].clone();
        if !BMW_SEVERITIES.contains(&severity.as_str()) {
            return Err(bmw_line_error(
                line_no,
                format!("unknown severity '{severity}'"),
            ));
        }
        let system = fields[7].clone();
        if !BMW_SYSTEMS.contains(&system.as_str()) {
            return Err(bmw_line_error(line_no, format!("unknown system '{system}'")));
        }
        let detail = if fields[8].is_empty() {
            None
        } else {
            Some(fields[8].clone())
        };
        let tier = fields[9].clone();
        if !matches!(tier.as_str(), "single" | "confirmed") {
            return Err(bmw_line_error(line_no, format!("unknown tier '{tier}'")));
        }
        let source = fields[10].clone();
        if source.is_empty() {
            return Err(bmw_line_error(line_no, "empty source"));
        }
        let mut sources = Vec::new();
        for ref_id in source.split(',') {
            validate_bmw_source_ref(ref_id, line_no)?;
            if sources.iter().any(|existing| existing == ref_id) {
                return Err(bmw_line_error(
                    line_no,
                    format!("duplicate source reference '{ref_id}'"),
                ));
            }
            sources.push(ref_id.to_string());
        }
        if tier == "confirmed" && sources.len() < 2 {
            return Err(bmw_line_error(
                line_no,
                "confirmed tier needs at least two source references",
            ));
        }
        entries.push(BmwNumberEntry {
            number,
            unit,
            part,
            args,
            fault,
            form,
            severity,
            system,
            detail,
            tier,
            source,
            sources,
        });
    }
    Ok(entries)
}

/// Catalog over BMW six-hex fault numbers, sorted by number for binary
/// lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BmwNumberCatalog {
    entries: Vec<BmwNumberEntry>,
}

impl BmwNumberCatalog {
    /// Build a catalog from entries (sorted by number).
    pub fn from_entries(mut entries: Vec<BmwNumberEntry>) -> Self {
        entries.sort_by(|a, b| a.number.cmp(&b.number));
        Self { entries }
    }

    /// All entries sorted by number.
    pub fn entries(&self) -> &[BmwNumberEntry] {
        &self.entries
    }

    /// Number of catalogued fault numbers.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Lookup one six-hex number (case-insensitive whitespace-trimmed).
    /// Unknown numbers return `None`; no placeholder description is invented.
    pub fn lookup(&self, number: &str) -> Option<&BmwNumberEntry> {
        let key = number.trim().to_ascii_uppercase();
        self.entries
            .binary_search_by(|entry| entry.number.as_str().cmp(key.as_str()))
            .ok()
            .map(|idx| &self.entries[idx])
    }

    /// Entries attributed to one control unit label (case-insensitive).
    pub fn lookup_by_unit(&self, unit: &str) -> Vec<&BmwNumberEntry> {
        let wanted = unit.trim();
        if wanted.is_empty() {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|entry| {
                entry
                    .unit
                    .as_deref()
                    .is_some_and(|u| u.eq_ignore_ascii_case(wanted))
            })
            .collect()
    }

    /// Free-text search over number, unit, phrases, args, severity, system,
    /// detail, tier, source and rendered description. All whitespace-separated
    /// tokens must match; `limit == 0` or empty query returns no rows.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&BmwNumberEntry> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut out: Vec<&BmwNumberEntry> = self
            .entries
            .iter()
            .filter(|entry| {
                let haystack = format!(
                    "{} {} {} {} {} {} {} {} {} {} {}",
                    entry.number,
                    entry.unit.as_deref().unwrap_or(""),
                    entry.part,
                    entry.args.join("|"),
                    entry.fault.as_deref().unwrap_or(""),
                    entry.severity,
                    entry.system,
                    entry.detail.as_deref().unwrap_or(""),
                    entry.tier,
                    entry.source,
                    entry.description(),
                )
                .to_ascii_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .collect();
        let query_lower = query.trim().to_ascii_lowercase();
        out.sort_by(|a, b| {
            let rank = |entry: &BmwNumberEntry| {
                let num = entry.number.to_ascii_lowercase();
                if num == query_lower {
                    0
                } else if num.starts_with(&query_lower) {
                    1
                } else if num.contains(&query_lower) {
                    2
                } else {
                    3
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.number.cmp(&b.number))
        });
        out.truncate(limit);
        out
    }

    /// Deterministic summary JSON with counts and provenance.
    pub fn summary_json(&self) -> Json {
        let mut severities: BTreeMap<String, usize> = BTreeMap::new();
        let mut systems: BTreeMap<String, usize> = BTreeMap::new();
        let mut tiers: BTreeMap<String, usize> = BTreeMap::new();
        let mut source_refs: BTreeSet<String> = BTreeSet::new();
        let mut with_unit = 0usize;
        let mut with_fault = 0usize;
        let mut part_only = 0usize;
        let mut with_args = 0usize;
        let mut lead_form = 0usize;
        for entry in &self.entries {
            *severities.entry(entry.severity.clone()).or_insert(0) += 1;
            *systems.entry(entry.system.clone()).or_insert(0) += 1;
            *tiers.entry(entry.tier.clone()).or_insert(0) += 1;
            source_refs.extend(entry.sources.iter().cloned());
            if entry.unit.is_some() {
                with_unit += 1;
            }
            if entry.fault.is_some() {
                with_fault += 1;
            } else {
                part_only += 1;
            }
            if !entry.args.is_empty() {
                with_args += 1;
            }
            if entry.form == ':' {
                lead_form += 1;
            }
        }
        let map_json = |map: BTreeMap<String, usize>| {
            Json::Object(
                map.into_iter()
                    .map(|(k, v)| (k, Json::Number(v as f64)))
                    .collect(),
            )
        };
        Json::Object(vec![
            ("source".into(), Json::String(SOURCE_CARUSPEX_BMW_NUMBERS.into())),
            ("provenance".into(), Json::String(BMW_NUMBERS_PROVENANCE.into())),
            ("entries".into(), Json::Number(self.entries.len() as f64)),
            ("tiers".into(), map_json(tiers)),
            ("severities".into(), map_json(severities)),
            ("systems".into(), map_json(systems)),
            ("with_unit".into(), Json::Number(with_unit as f64)),
            ("with_fault".into(), Json::Number(with_fault as f64)),
            ("part_only".into(), Json::Number(part_only as f64)),
            ("with_args".into(), Json::Number(with_args as f64)),
            ("lead_form".into(), Json::Number(lead_form as f64)),
            (
                "unique_source_refs".into(),
                Json::Number(source_refs.len() as f64),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ])
    }

    /// Serialize all entries as a JSON array.
    pub fn to_json(&self) -> Json {
        Json::Array(self.entries.iter().map(BmwNumberEntry::to_json).collect())
    }
}

/// Parse `bmw_numbers.csv` text into a catalog.
pub fn parse_bmw_numbers_catalog(input: &str) -> Result<BmwNumberCatalog> {
    Ok(BmwNumberCatalog::from_entries(parse_bmw_numbers_csv(input)?))
}

/// Load the BMW six-hex number table from `dir`. `dir` may be the CSV file
/// itself, the `tools/dtc` directory, `sensei-caruspex`, `global`, or a parent
/// `data` directory containing `global/sensei-caruspex/...`.
pub fn load_bmw_numbers(dir: &str) -> Result<BmwNumberCatalog> {
    let root = Path::new(dir);
    let candidates: Vec<PathBuf> = if root.is_file() {
        vec![root.to_path_buf()]
    } else {
        vec![
            root.join("bmw_numbers.csv"),
            root.join("tools/dtc/bmw_numbers.csv"),
            root.join("sensei-caruspex/tools/dtc/bmw_numbers.csv"),
            root.join("global/sensei-caruspex/tools/dtc/bmw_numbers.csv"),
        ]
    };
    let path = candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| Error::Io(format!("bmw_numbers.csv not found under {dir}")))?;
    let bytes = std::fs::read(&path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    };
    parse_bmw_numbers_catalog(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn real_index() -> Option<&'static DtcBulkIndex> {
        static REAL: OnceLock<Option<DtcBulkIndex>> = OnceLock::new();
        REAL.get_or_init(|| {
            for base in [
                "../../data/global",
                "data/global",
                "../data/global",
                "../../../data/global",
            ] {
                if Path::new(base).join("lucasveneno-dtc").is_dir() {
                    let index = load_dtc_bulk_dir(base).expect("load real dtc bulk dir");
                    eprintln!(
                        "dtc_bulk real smoke: total={} raw={} deduped={} unique_codes={} brands={}",
                        index.total(),
                        index.raw_records(),
                        index.deduped(),
                        index.unique_codes(),
                        index.by_brand().len()
                    );
                    return Some(index);
                }
            }
            None
        })
        .as_ref()
    }

    #[test]
    fn lucasveneno_json_parses_normalizes_and_rejects_malformed() {
        let input = r#"[
            {"code":"p0301","description":"  Cylinder 1\n misfire  ","manufacturer":null,
             "system":"Powertrain","severity":"HIGH","aliases":["Misfire cyl 1",""]},
            {"code":"B1004","description":"Tailgate release button","manufacturer":"CHEVY",
             "system":"body","severity":"low","aliases":[]},
            {"code":"SPN 84 FMI 0","description":"Wheel speed range","manufacturer":"Generic/PT",
             "system":"uds","severity":"unknown"},
            {"code":"P1100","description":"Fiat lambda","manufacturer":"Fiat"}
        ]"#;
        let entries = parse_lucasveneno_json(input).unwrap();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].code, "P0301");
        assert_eq!(entries[0].brand, None);
        assert_eq!(entries[0].description, "Cylinder 1 misfire");
        assert_eq!(entries[0].system.as_deref(), Some("powertrain"));
        assert_eq!(entries[0].severity.as_deref(), Some("high"));
        assert_eq!(entries[0].aliases, vec!["Misfire cyl 1"]);
        assert_eq!(entries[0].source, "lucasveneno");
        assert_eq!(entries[0].sources, vec!["lucasveneno"]);
        assert_eq!(entries[1].brand.as_deref(), Some("chevrolet"));
        assert_eq!(entries[2].brand, None);
        assert_eq!(entries[2].code, "SPN 84 FMI 0");
        assert_eq!(entries[3].brand.as_deref(), Some("fiat"));

        assert!(parse_lucasveneno_json("not json").is_err());
        assert!(parse_lucasveneno_json("{}").is_err());
        assert!(parse_lucasveneno_json("[1]").is_err());
        assert!(parse_lucasveneno_json(r#"[{"description":"x"}]"#).is_err());
        assert!(parse_lucasveneno_json(r#"[{"code":"","description":"x"}]"#).is_err());
        assert!(parse_lucasveneno_json(r#"[{"code":"bad!!","description":"x"}]"#).is_err());
        assert!(parse_lucasveneno_json(r#"[{"code":"P0301"}]"#).is_err());
        assert!(
            parse_lucasveneno_json(r#"[{"code":"P0301","description":"   "}]"#).is_err()
        );
        assert!(parse_lucasveneno_json(
            r#"[{"code":"P0301","description":"x","manufacturer":5}]"#
        )
        .is_err());
        assert!(parse_lucasveneno_json(
            r#"[{"code":"P0301","description":"x","aliases":"nope"}]"#
        )
        .is_err());
        assert!(parse_lucasveneno_json(
            r#"[{"code":"P0301","description":"x","aliases":[7]}]"#
        )
        .is_err());
    }

    #[test]
    fn caruspex_csv_parses_both_layouts_and_rejects_malformed() {
        let extended = "\
# Extended generic fault codes
# code;part;args;fault;form;severity;system;detail;tier
B0003;Driver frontal stage %1 deployment control;3;fault;-;high;airbag;airbag;single
P0100;Mass air flow circuit;;circuit;-;low;engine;intake;confirmed
";
        let entries = parse_caruspex_dtc_csv(extended).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].code, "B0003");
        assert_eq!(entries[0].brand, None);
        assert_eq!(entries[0].description, "Driver frontal stage %1 deployment control");
        assert_eq!(entries[0].severity.as_deref(), Some("high"));
        assert_eq!(entries[0].system.as_deref(), Some("airbag"));
        assert_eq!(entries[0].tier.as_deref(), Some("single"));
        assert_eq!(entries[0].source, "caruspex/extended");
        assert_eq!(entries[1].code, "P0100");

        let brand = "\
# brand codes
# family;code;part;args;fault;form;severity;system;detail;tier;source
VAG;B1004;Passenger head airbag circuit;;;-;high;airbag;airbag;single;10247136
CHEVY;U148D;Front camera;;Invalid data received;:;medium;network;invalid_data;single;10203313
";
        let entries = parse_caruspex_dtc_csv(brand).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].code, "B1004");
        assert_eq!(entries[0].brand.as_deref(), Some("vag"));
        assert_eq!(entries[0].description, "Passenger head airbag circuit");
        assert_eq!(entries[0].tier.as_deref(), Some("single"));
        assert_eq!(entries[0].source, "caruspex/brand_codes");
        assert_eq!(entries[1].brand.as_deref(), Some("chevrolet"));
        assert_eq!(entries[1].system.as_deref(), Some("network"));

        assert!(parse_caruspex_dtc_csv("").is_err());
        assert!(parse_caruspex_dtc_csv("# only comment\n").is_err());
        assert!(parse_caruspex_dtc_csv("P0100;too;few;cols\n").is_err());
        assert!(parse_caruspex_dtc_csv(
            "B0003;desc;;fault;-;high;airbag;airbag;single\nVAG;B1004;desc;;;-;high;airbag;airbag;single;1\n"
        )
        .is_err());
        assert!(parse_caruspex_dtc_csv(
            ";empty code;;fault;-;high;airbag;airbag;single\n"
        )
        .is_err());
        assert!(parse_caruspex_dtc_csv(
            "B0003;;;fault;-;high;airbag;airbag;single\n"
        )
        .is_err());
        assert!(parse_caruspex_dtc_csv(
            ";B1004;desc;;;-;high;airbag;airbag;single;1\n"
        )
        .is_err());
    }

    #[test]
    fn wal33d_txt_parses_brand_hints_and_rejects_malformed() {
        let input = "\
# comment
P1106 - BARO Circuit Range Performance Malfunction
P0301 - Misfire cylinder 1
";
        let honda = parse_wal33d_txt(input, Some("honda_codes.txt")).unwrap();
        assert_eq!(honda.len(), 2);
        assert_eq!(honda[0].code, "P1106");
        assert_eq!(honda[0].brand.as_deref(), Some("honda"));
        assert_eq!(
            honda[0].description,
            "BARO Circuit Range Performance Malfunction"
        );
        assert_eq!(honda[0].source, "wal33d/source-data");

        let generic_p = parse_wal33d_txt(input, Some("p_codes")).unwrap();
        assert!(generic_p.iter().all(|entry| entry.brand.is_none()));
        let generic_other = parse_wal33d_txt(input, Some("other_codes.txt")).unwrap();
        assert!(generic_other.iter().all(|entry| entry.brand.is_none()));
        let no_hint = parse_wal33d_txt(input, None).unwrap();
        assert!(no_hint.iter().all(|entry| entry.brand.is_none()));
        let chevy = parse_wal33d_txt("P1100 - BARO\n", Some("chevy_codes")).unwrap();
        assert_eq!(chevy[0].brand.as_deref(), Some("chevrolet"));

        assert!(parse_wal33d_txt("", Some("honda")).is_err());
        assert!(parse_wal33d_txt("P1106 BARO without separator\n", None).is_err());
        assert!(parse_wal33d_txt(" - Empty code\n", None).is_err());
        assert!(parse_wal33d_txt("P1106 -   \n", None).is_err());
        assert!(parse_wal33d_txt("bad!! - nope\n", None).is_err());
    }

    #[test]
    fn dedupes_by_code_brand_with_precedence_aliases_and_stats() {
        let mut index = DtcBulkIndex::new();
        // Insert lowest precedence first to prove rank-based promotion.
        let wal = parse_wal33d_txt("P0301 - Wal misfire text\n", Some("p_codes")).unwrap();
        index.merge_entries(wal);
        let caruspex = parse_caruspex_dtc_csv(
            "B1004;Caruspex generic tailgate;;;-;low;body;body;single\n",
        )
        .unwrap();
        index.merge_entries(caruspex);
        let lv_merged = parse_lucasveneno_json_as(
            r#"[
              {"code":"P0301","description":"Merged misfire text","manufacturer":null,
               "system":"powertrain","severity":"unknown","aliases":["Merged alias"]},
              {"code":"P0301","description":"Duplicate merged text","manufacturer":null}
            ]"#,
            SOURCE_LUCASVENENO_MERGED,
        )
        .unwrap();
        index.merge_entries(lv_merged);
        let lv_generic = parse_lucasveneno_json_as(
            r#"[{"code":"P0301","description":"Generic misfire text","manufacturer":null,
                 "severity":"critical"}]"#,
            SOURCE_LUCASVENENO_GENERIC,
        )
        .unwrap();
        index.merge_entries(lv_generic);
        let caruspex_brand =
            parse_caruspex_dtc_csv("VAG;B1004;VAG tailgate;;;-;high;airbag;airbag;confirmed;1\n")
                .unwrap();
        index.merge_entries(caruspex_brand);

        // P0301 generic: merged is primary, others become aliases/sources.
        let p0301 = index.lookup_code("p0301", None).unwrap();
        assert_eq!(p0301.brand, None);
        assert_eq!(p0301.description, "Merged misfire text");
        assert_eq!(p0301.source, SOURCE_LUCASVENENO_MERGED);
        assert_eq!(p0301.severity.as_deref(), Some("critical")); // filled from generic
        assert_eq!(
            p0301.aliases,
            vec![
                "Duplicate merged text",
                "Generic misfire text",
                "Merged alias",
                "Wal misfire text"
            ]
        );
        assert_eq!(
            p0301.sources,
            vec![
                SOURCE_LUCASVENENO_MERGED,
                SOURCE_LUCASVENENO_GENERIC,
                SOURCE_WAL33D
            ]
        );

        // Generic B1004 and VAG B1004 are distinct brand keys.
        let generic_b1004 = index.lookup_code("B1004", Some("generic")).unwrap();
        assert_eq!(generic_b1004.source, SOURCE_CARUSPEX_EXTENDED);
        assert_eq!(generic_b1004.tier.as_deref(), Some("single"));
        let vag_b1004 = index.lookup_code("B1004", Some("vag")).unwrap();
        assert_eq!(vag_b1004.description, "VAG tailgate");
        assert_eq!(vag_b1004.source, SOURCE_CARUSPEX_BRAND);
        assert_eq!(vag_b1004.severity.as_deref(), Some("high"));
        // Unknown brand falls back to generic entry.
        assert_eq!(
            index.lookup_code("B1004", Some("bmw")).unwrap().brand,
            None
        );
        assert_eq!(index.lookup_code_all("B1004", None).len(), 2);
        assert!(index.lookup_code("P9999", None).is_none());
        assert!(index.lookup_code("bad!!", None).is_none());

        assert_eq!(index.total(), 3);
        assert_eq!(index.raw_records(), 6);
        assert_eq!(index.deduped(), 3);
        assert_eq!(index.unique_codes(), 2);
        assert_eq!(index.by_brand().get("generic"), Some(&2));
        assert_eq!(index.by_brand().get("vag"), Some(&1));
        assert_eq!(index.by_brand().values().sum::<usize>(), index.total());
        assert_eq!(
            index.source_counts().get(SOURCE_LUCASVENENO_MERGED),
            Some(&2)
        );
        assert_eq!(index.source_counts().get(SOURCE_LUCASVENENO_GENERIC), Some(&1));
        assert_eq!(index.source_counts().get(SOURCE_CARUSPEX_BRAND), Some(&1));
        assert_eq!(index.source_counts().get(SOURCE_CARUSPEX_EXTENDED), Some(&1));
        assert_eq!(index.source_counts().get(SOURCE_WAL33D), Some(&1));

        // JSON helpers are deterministic and contain the requested stats keys.
        let summary = json::stringify(&index.summary_json());
        assert_eq!(summary, json::stringify(&index.summary_json()));
        assert!(summary.contains("\"total\":3"));
        assert!(summary.contains("\"deduped\":3"));
        assert!(summary.contains("\"by_brand\":{\"generic\":2,\"vag\":1}"));
        let lookup = json::stringify(&index.lookup_json("P0301", None));
        assert_eq!(lookup, json::stringify(&p0301.to_json()));
        assert!(lookup.contains("\"brand\":null"));
        let missing = index.lookup_json("P9999", None);
        assert_eq!(missing, Json::Null);
        let results = json::stringify(&index.search_json("misfire", None, 5));
        assert!(results.contains("\"code\":\"P0301\""));
        assert!(json::parse(&summary).is_ok());
        assert!(json::parse(&lookup).is_ok());
        assert!(json::parse(&results).is_ok());

        // Search ranking/filters.
        assert_eq!(index.search_codes("p0301", None, 10)[0].code, "P0301");
        assert_eq!(index.search_codes("misfire", Some("generic"), 5).len(), 1);
        assert!(index.search_codes("misfire", Some("vag"), 5).is_empty());
        assert!(index.search_codes("misfire", None, 0).is_empty());
        assert!(index.search_codes("   ", None, 10).is_empty());
        assert_eq!(index.search_codes("tailgate", Some("vag"), 5)[0].code, "B1004");
    }

    #[test]
    fn load_dir_errors_on_missing_or_malformed_inputs() {
        assert!(load_dtc_bulk_dir("/no/such/dtc-bulk-dir").is_err());

        let dir = std::env::temp_dir().join(format!(
            "openlaunch-dtc-bulk-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lucasveneno-dtc/data/processed")).unwrap();
        // Empty directory has no recognized source files.
        assert!(load_dtc_bulk_dir(&dir.to_string_lossy()).is_err());
        // Malformed present JSON fails with path context.
        std::fs::write(
            dir.join("lucasveneno-dtc/data/processed/generic.json"),
            "{not json",
        )
        .unwrap();
        let err = load_dtc_bulk_dir(&dir.to_string_lossy()).unwrap_err();
        assert!(err.to_string().contains("generic.json"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);

        // Minimal valid directory (partial mirror) loads.
        let dir2 = std::env::temp_dir().join(format!(
            "openlaunch-dtc-bulk-ok-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(dir2.join("wal33d-dtc-database/data/source-data")).unwrap();
        std::fs::write(
            dir2.join("wal33d-dtc-database/data/source-data/honda_codes.txt"),
            "P1106 - BARO Circuit Range Performance Malfunction\n",
        )
        .unwrap();
        // Binary/non-.txt files are ignored.
        std::fs::write(
            dir2.join("wal33d-dtc-database/data/source-data/codes.sqlite"),
            "ignored",
        )
        .unwrap();
        let index = load_dtc_bulk_dir(&dir2.to_string_lossy()).unwrap();
        assert_eq!(index.total(), 1);
        assert_eq!(index.raw_records(), 1);
        assert_eq!(
            index.lookup_code("P1106", Some("honda")).unwrap().description,
            "BARO Circuit Range Performance Malfunction"
        );
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn real_data_counts_lookup_and_search() {
        let Some(index) = real_index() else {
            return;
        };
        // Raw rows per source file discovered from the real data tree.
        assert_eq!(index.raw_records(), 94_577);
        assert_eq!(index.source_counts().get(SOURCE_LUCASVENENO_MERGED), Some(&47_315));
        assert_eq!(index.source_counts().get(SOURCE_LUCASVENENO_GENERIC), Some(&9_228));
        assert_eq!(
            index.source_counts().get(SOURCE_LUCASVENENO_MANUFACTURER),
            Some(&4_886)
        );
        assert_eq!(index.source_counts().get(SOURCE_CARUSPEX_BRAND), Some(&6_508));
        assert_eq!(index.source_counts().get(SOURCE_CARUSPEX_EXTENDED), Some(&7_985));
        assert_eq!(index.source_counts().get(SOURCE_WAL33D), Some(&18_655));

        // Deduplicated key stats.
        assert_eq!(index.total(), 28_492);
        assert_eq!(index.deduped(), 66_085);
        assert_eq!(index.unique_codes(), 18_354);
        assert_eq!(index.by_brand().len(), 43);
        assert_eq!(index.by_brand().values().sum::<usize>(), index.total());
        assert_eq!(index.by_brand().get("generic"), Some(&13_624));
        assert_eq!(index.by_brand().get("gm"), Some(&3_116));
        assert_eq!(index.by_brand().get("volkswagen"), Some(&1_603));
        assert_eq!(index.by_brand().get("vag"), Some(&615));
        assert_eq!(index.by_brand().get("ford"), Some(&582));
        assert_eq!(index.by_brand().get("toyota"), Some(&178));
        assert_eq!(index.by_brand().get("chevrolet"), Some(&405));
        assert!(!index.by_brand().contains_key("chevy"));
        assert!(!index.by_brand().contains_key("chevorlet"));

        // Known generic lookup (P0100) with merged precedence + aliases.
        let p0100 = index.lookup_code("p0100", None).unwrap();
        assert_eq!(p0100.code, "P0100");
        assert_eq!(p0100.brand, None);
        assert_eq!(p0100.description, "Mass or Volume Air Flow Circuit Malfunction");
        assert_eq!(p0100.source, SOURCE_LUCASVENENO_MERGED);
        assert_eq!(p0100.system.as_deref(), Some("powertrain"));
        assert_eq!(p0100.severity.as_deref(), Some("low"));
        assert!(p0100
            .sources
            .contains(&SOURCE_LUCASVENENO_GENERIC.to_string()));
        assert!(p0100.sources.contains(&SOURCE_WAL33D.to_string()));
        assert!(p0100
            .aliases
            .iter()
            .any(|a| a == "Mass or Volume Air Flow Sensor A Circuit"));
        assert_eq!(index.lookup_code("P0100", Some("generic")).unwrap(), p0100);

        // Brand lookup: Toyota P1100, Fiat P1172, Chevrolet alias (`chevy`).
        let p1100_toyota = index.lookup_code("P1100", Some("toyota")).unwrap();
        assert_eq!(p1100_toyota.brand.as_deref(), Some("toyota"));
        assert_eq!(p1100_toyota.description, "BARO Sensor Circuit");
        assert!(p1100_toyota.aliases.iter().any(|a| a == "BARO Sensor Circuit."));
        assert!(!index.lookup_code_all("P1100", None).is_empty());
        assert_eq!(index.lookup_code_all("P1100", None).len(), 12);

        let p1172_fiat = index.lookup_code("P1172", Some("fiat")).unwrap();
        assert_eq!(p1172_fiat.brand.as_deref(), Some("fiat"));
        assert_eq!(
            p1172_fiat.description,
            "Fator Multiplicativo da Mistura Banco 1 FIAT"
        );
        assert_eq!(p1172_fiat.source, SOURCE_LUCASVENENO_MERGED);

        let p1685_chevy = index.lookup_code("P1685", Some("chevy")).unwrap();
        assert_eq!(p1685_chevy.brand.as_deref(), Some("chevrolet"));
        assert_eq!(p1685_chevy.description, "Driver 5 Line 5");
        assert_eq!(p1685_chevy, index.lookup_code("P1685", Some("chevorlet")).unwrap());
        assert_eq!(p1685_chevy, index.lookup_code("P1685", Some("CHEVROLET")).unwrap());
        assert_eq!(index.lookup_code_all("P1685", None).len(), 16);

        // Caruspex brand-specific + metadata from lower sources.
        let b1004_vag = index.lookup_code("B1004", Some("vag")).unwrap();
        assert_eq!(b1004_vag.description, "Passenger head airbag circuit");
        assert_eq!(b1004_vag.source, SOURCE_CARUSPEX_BRAND);
        assert_eq!(b1004_vag.system.as_deref(), Some("airbag"));
        assert_eq!(b1004_vag.severity.as_deref(), Some("high"));
        assert_eq!(b1004_vag.tier.as_deref(), Some("single"));

        let b1004_fiat = index.lookup_code("B1004", Some("fiat")).unwrap();
        assert_eq!(b1004_fiat.brand.as_deref(), Some("fiat"));
        assert_eq!(b1004_fiat.source, SOURCE_LUCASVENENO_MERGED);
        assert!(b1004_fiat
            .aliases
            .iter()
            .any(|a| a == "Tailgate release button"));
        assert!(b1004_fiat
            .sources
            .contains(&SOURCE_CARUSPEX_BRAND.to_string()));

        // Merged alias/cross-source merge on B0003 (generic).
        let b0003 = index.lookup_code("B0003", None).unwrap();
        assert_eq!(b0003.description, "Driver Frontal Stage 3 Deployment Control");
        assert_eq!(b0003.source, SOURCE_LUCASVENENO_MERGED);
        assert!(b0003
            .aliases
            .iter()
            .any(|a| a == "Driver frontal stage %1 deployment control"));
        assert_eq!(
            b0003.sources,
            vec![
                SOURCE_LUCASVENENO_MERGED.to_string(),
                SOURCE_LUCASVENENO_GENERIC.to_string(),
                SOURCE_CARUSPEX_EXTENDED.to_string(),
                SOURCE_WAL33D.to_string()
            ]
        );
        assert_eq!(b0003.tier.as_deref(), Some("single"));

        // Generic fallback for missing brand; no cross-brand leakage.
        let p0301_bmw = index.lookup_code("P0301", Some("bmw")).unwrap();
        assert_eq!(p0301_bmw.brand, None);
        assert_eq!(p0301_bmw.code, "P0301");
        assert_eq!(index.lookup_code_all("P0301", None).len(), 2);
        assert!(index.lookup_code("P9999", None).is_none());
        assert!(index.lookup_code("P0301", Some("no-such-brand")).is_some());
        assert!(index.lookup_code_all("P0301", Some("vag")).is_empty());

        // Search: exact code ranking, brand filter, multi-term AND, limit.
        let exact = index.search_codes("P0301", None, 10);
        assert_eq!(exact.len(), 2);
        assert_eq!(exact[0].code, "P0301");
        assert_eq!(exact[0].brand, None);
        assert_eq!(exact[1].brand.as_deref(), Some("audi"));
        assert_eq!(index.search_codes("p0301", None, 1).len(), 1);
        assert!(index.search_codes("P0301", None, 0).is_empty());
        assert!(index.search_codes("", None, 10).is_empty());

        let airbag_vag = index.search_codes("airbag", Some("vag"), 5);
        assert_eq!(airbag_vag.len(), 5);
        let codes: Vec<&str> = airbag_vag.iter().map(|e| e.code.as_str()).collect();
        assert_eq!(codes, vec!["B1000", "B1004", "B100A", "B100B", "B1016"]);
        assert!(airbag_vag.iter().all(|e| e.brand.as_deref() == Some("vag")));

        let multi = index.search_codes("airbag resistance", Some("vag"), 5);
        assert!(!multi.is_empty());
        assert!(multi.iter().all(|e| e.code == "B1000"));
        let generic_airbag = index.search_codes("airbag", Some("generic"), 5);
        assert!(!generic_airbag.is_empty());
        assert!(generic_airbag.iter().all(|e| e.brand.is_none()));
        let ford_fuel = index.search_codes("fuel", Some("ford"), 5);
        assert!(!ford_fuel.is_empty());
        assert!(ford_fuel.iter().all(|e| e.brand.as_deref() == Some("ford")));
        let misfire = index.search_codes("misfire", None, 5);
        assert!(!misfire.is_empty());
        assert!(misfire.iter().any(|e| e.code.starts_with("P030")));

        // Real-data deterministic summary JSON.
        let summary = json::stringify(&index.summary_json());
        assert_eq!(summary, json::stringify(&index.summary_json()));
        assert!(summary.contains("\"total\":28492"));
        assert!(summary.contains("\"deduped\":66085"));
        assert!(summary.contains("\"by_brand\":{"));
        assert!(json::parse(&summary).is_ok());
        let lookup_json = json::stringify(&index.lookup_json("B1004", Some("vag")));
        assert!(lookup_json.contains("\"code\":\"B1004\""));
        assert!(lookup_json.contains("\"brand\":\"vag\""));
        assert!(json::parse(&lookup_json).is_ok());
        let search_json = json::stringify(&index.search_json("P0301", None, 1));
        assert!(search_json.starts_with("[{\"code\":\"P0301\""));
        assert!(json::parse(&search_json).is_ok());
    }

    #[test]
    fn simulator_smoke_pairs_obd_stored_dtcs_with_bulk_lookup() {
        let Some(index) = real_index() else {
            return;
        };
        // The bulk DTC text sources contain fault-code tables only (no CAN
        // request/response IDs or DIDs). This smoke test therefore does not
        // invent any CAN ID or DID: it uses the existing simulator brand pack
        // (`brands::by_id("ford")`, grounded in the crate's own topology) and
        // standard SAE J1979 Mode 03 over `sim::MockTransport`, then resolves
        // the simulated stored DTCs through the real parsed bulk index.
        let brand = crate::brands::by_id("ford").expect("ford brand pack");
        let mut mock = crate::sim::MockTransport::new(brand);
        let mut obd = crate::obd::ObdClient::new(&mut mock, crate::transport::SafetyMode::RealReadOnly);
        let stored = obd.stored_dtcs().expect("simulated Mode 03 stored DTCs");
        assert_eq!(stored, vec!["P0420".to_string(), "C1234".to_string()]);
        for code in &stored {
            let entry = index
                .lookup_code(code, Some(brand.id))
                .unwrap_or_else(|| panic!("bulk DTC lookup failed for simulated {code}"));
            assert_eq!(&entry.code, code);
            assert!(!entry.description.trim().is_empty());
            assert!(!entry.sources.is_empty());
        }
        // Ford has no P0420-specific entry in the bulk sources; the documented
        // brand lookup falls back to the generic P0420 entry.
        let p0420 = index.lookup_code("P0420", Some(brand.id)).unwrap();
        assert_eq!(p0420.brand, None);
        let c1234 = index.lookup_code("C1234", Some(brand.id)).unwrap();
        assert_eq!(c1234.brand, None);
        assert!(!c1234.description.is_empty());
    }

    #[test]
    fn bmw_numbers_parse_compose_lookup_search_and_reject_malformed() {
        let input = "\
# comment line
01D89A;APM;Message from the hybrid master control module;;message missing;-;medium;network;lost_comm;single;10147975
023000;EPS;Energy saving mode active;;;-;low;steering;;single;10164001
140110;DME;Misfire in cylinder %1;1;;-;high;ignition;misfire;confirmed;10148055,10212786
B7F6E3;;Head up display;;Lost communication;:;low;network;lost_comm;confirmed;10135041,10148373
";
        let catalog = parse_bmw_numbers_catalog(input).unwrap();
        assert_eq!(catalog.len(), 4);
        assert!(!catalog.is_empty());
        let first = catalog.lookup("01d89a").expect("lowercase lookup");
        assert_eq!(first.number, "01D89A");
        assert_eq!(first.unit.as_deref(), Some("APM"));
        assert_eq!(first.part, "Message from the hybrid master control module");
        assert!(first.args.is_empty());
        assert_eq!(first.fault.as_deref(), Some("message missing"));
        assert_eq!(first.form, '-');
        assert_eq!(
            first.description(),
            "Message from the hybrid master control module - message missing"
        );
        assert_eq!(first.source, "10147975");
        assert_eq!(first.sources, vec!["10147975"]);
        assert!(!first.is_confirmed());
        assert!(!first.is_lead_form());

        let part_only = catalog.lookup("023000").unwrap();
        assert_eq!(part_only.fault, None);
        assert_eq!(part_only.description(), "Energy saving mode active");
        let lead = catalog.lookup("B7F6E3").unwrap();
        assert_eq!(lead.unit, None);
        assert_eq!(lead.form, ':');
        assert!(lead.is_confirmed());
        assert!(lead.is_lead_form());
        assert_eq!(lead.description(), "Lost communication: Head up display");
        assert_eq!(lead.sources, vec!["10135041", "10148373"]);
        let filled = catalog.lookup("140110").unwrap();
        assert_eq!(filled.args, vec!["1"]);
        assert_eq!(filled.filled_part(), "Misfire in cylinder 1");
        assert_eq!(filled.description(), "Misfire in cylinder 1");

        assert_eq!(catalog.lookup_by_unit("dme").len(), 1);
        assert_eq!(catalog.lookup("FFFFFF"), None, "unknown number is not fabricated");
        assert_eq!(catalog.search("hybrid master", 10).len(), 1);
        assert_eq!(catalog.search("01D8", 10)[0].number, "01D89A");
        assert_eq!(catalog.search("", 10).len(), 0);
        assert_eq!(catalog.search("bmw", 0).len(), 0);

        let summary = catalog.summary_json();
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("part_only").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("with_fault").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("with_args").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("lead_form").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("unique_source_refs").and_then(Json::as_u32), Some(6));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        let entry_json = json::stringify(&first.to_json());
        assert!(entry_json.contains("\"description\":\"Message from the hybrid master control module - message missing\""));
        assert!(entry_json.contains("\"source\":\"10147975\""));
        assert_eq!(catalog.to_json().as_array().unwrap().len(), 4);

        let prefix = "01D89A;APM;Message from the hybrid master control module;;message missing;-;medium;network;lost_comm;single;10147975\n";
        assert!(parse_bmw_numbers_csv("").unwrap().is_empty());
        assert!(parse_bmw_numbers_csv("01D89A;too;few\n").is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace("01D89A", "01d89a")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace("01D89A", "01D89")).is_err());
        assert!(parse_bmw_numbers_csv(&format!("{prefix}{prefix}")).is_err());
        assert!(parse_bmw_numbers_csv(&format!(
            "{prefix}000001;DME;A;;;-;low;engine;;single;10147975\n"
        ))
        .is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace(";single;", ";bogus;")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace(";single;", ";confirmed;")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace(";medium;", ";fatal;")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace(";network;", ";warp;")).is_err());
        assert!(parse_bmw_numbers_csv(
            "01D89A;APM;;;message missing;-;medium;network;lost_comm;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(
            "000001;DME;Part;;;:;low;engine;;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(
            "01D89A;APM;Part;;fault;x;medium;network;;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace("10147975", "1014797")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace("10147975", "1014797a")).is_err());
        assert!(parse_bmw_numbers_csv(&prefix.replace("10147975", "10147975,10147975")).is_err());
        assert!(parse_bmw_numbers_csv(
            "000001;DME;Misfire %1;;;-;low;engine;;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(
            "000001;DME;No placeholder;1;;-;low;engine;;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(
            "000001;DME;Bad arg %1;toolong;;-;low;engine;;single;10147975\n"
        )
        .is_err());
        assert!(parse_bmw_numbers_csv(
            "01D89A;APM;Message from the hybrid master control module;;message missing;-;medium;network;lost_comm;single;10147975\n\
01D89A;APM;Message from the hybrid master control module;;message missing;-;medium;network;lost_comm;single;10147975\n"
        )
        .is_err());
    }

    #[test]
    fn bmw_numbers_real_smoke_1144_rows_and_samples() {
        for base in [
            "../../data/global/sensei-caruspex/tools/dtc",
            "data/global/sensei-caruspex/tools/dtc",
            "../../data",
            "data",
        ] {
            let path = Path::new(base);
            if !path.exists() {
                continue;
            }
            let catalog = load_bmw_numbers(base).expect("load real bmw numbers");
            assert_eq!(catalog.len(), 1144);
            let first = catalog.lookup("01D89A").unwrap();
            assert_eq!(first.unit.as_deref(), Some("APM"));
            assert_eq!(
                first.description(),
                "Message from the hybrid master control module - message missing"
            );
            assert_eq!(first.source, "10147975");
            assert_eq!(first.system, "network");
            let part_only = catalog.lookup("023000").unwrap();
            assert_eq!(part_only.fault, None);
            assert_eq!(part_only.description(), "Energy saving mode active");
            assert_eq!(part_only.unit.as_deref(), Some("EPS"));
            let lead = catalog.lookup("B7F6E3").unwrap();
            assert_eq!(lead.description(), "Lost communication: Head up display");
            assert_eq!(lead.source, "10135041,10148373");
            assert!(lead.is_confirmed());
            let args = catalog.lookup("140110").unwrap();
            assert_eq!(args.args, vec!["1"]);
            assert_eq!(args.description(), "Misfire in cylinder 1");
            assert_eq!(args.source, "10148055,10212786");
            let no_unit = catalog.lookup("030E10").unwrap();
            assert_eq!(no_unit.unit, None);
            assert_eq!(no_unit.tier, "single");
            assert_eq!(
                no_unit.description(),
                "Remote software upgrade temporarily not available"
            );
            assert_eq!(catalog.lookup("FFFFFF"), None);
            assert!(catalog.lookup_by_unit("DME").len() > 1);

            let summary = catalog.summary_json();
            assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(1144));
            assert_eq!(summary.get("part_only").and_then(Json::as_u32), Some(95));
            assert_eq!(summary.get("with_fault").and_then(Json::as_u32), Some(1049));
            assert_eq!(summary.get("with_unit").and_then(Json::as_u32), Some(900));
            assert_eq!(summary.get("with_args").and_then(Json::as_u32), Some(196));
            assert_eq!(summary.get("lead_form").and_then(Json::as_u32), Some(9));
            assert_eq!(
                summary.get("unique_source_refs").and_then(Json::as_u32),
                Some(542)
            );
            let tiers = summary.get("tiers").unwrap();
            assert_eq!(tiers.get("confirmed").and_then(Json::as_u32), Some(170));
            assert_eq!(tiers.get("single").and_then(Json::as_u32), Some(974));
            let systems = summary.get("systems").unwrap().as_object().unwrap();
            assert_eq!(systems.len(), 25);
            let severities = summary.get("severities").unwrap();
            assert_eq!(severities.get("medium").and_then(Json::as_u32), Some(582));
            assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
            let text = json::stringify(&summary);
            assert!(text.contains("\"entries\":1144"));

            let again = load_bmw_numbers(base).expect("reload real bmw numbers");
            assert_eq!(catalog, again);
            return;
        }
        eprintln!("bmw numbers real-data smoke skipped: data/ symlink missing");
    }
}
