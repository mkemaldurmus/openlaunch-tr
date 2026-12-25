//! Caruspex ECU address CSV parser (read-only local corpus).
//!
//! Parses the Caruspex ECU address tables found under the local `data/`
//! mirror (65 CSV files across `data/{global,ev,ford,gm,rising,stellantis,
//! toyota,bmw,honda,hyundai,mercedes,mitsubishi,nissan}/caruspex/.../ecus`
//! plus `data/ev/caruspex/*-ecus.csv` and the mirrored
//! `data/global/sensei-caruspex/data/ecus` copies) and exposes a
//! deterministic catalog with lookup and summary helpers.
//!
//! Supported CSV shape (header after optional `#` comment lines, optional
//! UTF-8 BOM, comma-separated RFC 4180 quoting with commas/quotes/newlines):
//!
//! ```text
//! family,kind,request,response,bits,name_de,name_en,note[,scan][,alarm]
//! ```
//!
//! The real corpus has three header variants: with `note`, with
//! `note,scan`, and with `note,alarm,scan`. Column order after `note` is
//! accepted freely; every other header must name only the documented
//! columns and contain all required ones. Malformed rows, bad column counts,
//! invalid hex addresses, unsupported `bits` values and unterminated quotes
//! are reported as [`Error::Protocol`] errors with row numbers.
//!
//! All records are descriptive metadata only (`vehicle_verified: false`);
//! nothing in this module sends frames, writes files or modifies the local
//! corpus. Provenance is the relative CSV path stored on each entry.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Brand directories searched by [`load_caruspex_ecus`].
///
/// `renault` and `vag` are intentionally outside this list: their Caruspex
/// ECU CSVs belong to other lanes and would change the 65-file count.
pub const CARUSPEX_ECU_ROOTS: &[&str] = &[
    "global",
    "ev",
    "ford",
    "gm",
    "rising",
    "stellantis",
    "toyota",
    "bmw",
    "honda",
    "hyundai",
    "mercedes",
    "mitsubishi",
    "nissan",
];

/// Required ECU CSV columns (order-independent except shown by the source).
pub const CARUSPEX_ECU_REQUIRED_COLUMNS: &[&str] = &[
    "family", "kind", "request", "response", "bits", "name_de", "name_en", "note",
];

/// Optional ECU CSV columns (`scan` and `alarm` occur in newer files).
pub const CARUSPEX_ECU_OPTIONAL_COLUMNS: &[&str] = &["scan", "alarm"];

/// All records are unverified local metadata (`vehicle_verified: false`).
pub const VEHICLE_VERIFIED: bool = false;

/// Bus/addressing scheme recorded in the `bits` column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaruspexBits {
    /// 11-bit CAN ids (`11`).
    Can11,
    /// 29-bit CAN ids (`29`).
    Can29,
    /// Extended/addressed diagnostic frames (`ext`, e.g. BMW 6F1 framing).
    Extended,
}

impl CaruspexBits {
    /// Parse the `bits` column.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "11" => Some(Self::Can11),
            "29" => Some(Self::Can29),
            "ext" => Some(Self::Extended),
            _ => None,
        }
    }

    /// Canonical label (`11`, `29`, `ext`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Can11 => "11",
            Self::Can29 => "29",
            Self::Extended => "ext",
        }
    }
}

/// One parsed Caruspex ECU address row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CaruspexEcu {
    /// CSV path relative to the `data` root (or caller-supplied source).
    pub source: String,
    /// Brand/family label as written (`BMW`, `FORD`, `NISSAN`, ...).
    pub family: String,
    /// Functional kind (`engine`, `gearbox`, `body`, ...).
    pub kind: String,
    /// Request CAN id/frame in uppercase hex (`6F1`, `18DA98F1`).
    pub request: String,
    /// Response CAN id/frame in uppercase hex (`612`, `18DAF198`).
    pub response: String,
    /// Bus/addressing scheme.
    pub bits: CaruspexBits,
    /// German unit name.
    pub name_de: String,
    /// English unit name.
    pub name_en: String,
    /// Free-form provenance/notes.
    pub note: String,
    /// `scan` column when the header carries it (`Some("no")` for listed-only
    /// units in a few files); `None` when the column is absent or empty.
    pub scan: Option<String>,
    /// `alarm` column when the header carries it (`Some("yes")` for the two
    /// MG rows the OVMS manual warns about); absent or empty otherwise.
    pub alarm: Option<String>,
}

impl CaruspexEcu {
    /// True when the row is marked as not part of the automatic scan list.
    pub fn scan_disabled(&self) -> bool {
        self.scan.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("no"))
    }

    /// True when the row carries the OVMS alarm warning.
    pub fn alarms_on_poll(&self) -> bool {
        self.alarm.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("yes"))
    }

    /// Deterministic JSON object for this row.
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("family".into(), Json::String(self.family.clone())),
            ("kind".into(), Json::String(self.kind.clone())),
            ("request".into(), Json::String(self.request.clone())),
            ("response".into(), Json::String(self.response.clone())),
            ("bits".into(), Json::String(self.bits.as_str().into())),
            ("name_de".into(), Json::String(self.name_de.clone())),
            ("name_en".into(), Json::String(self.name_en.clone())),
            ("note".into(), Json::String(self.note.clone())),
            (
                "scan".into(),
                self.scan
                    .as_ref()
                    .map_or(Json::Null, |v| Json::String(v.clone())),
            ),
            (
                "alarm".into(),
                self.alarm
                    .as_ref()
                    .map_or(Json::Null, |v| Json::String(v.clone())),
            ),
            ("vehicle_verified".into(), Json::Bool(VEHICLE_VERIFIED)),
        ])
    }
}

#[derive(Clone, Debug)]
struct CsvRecord {
    line: usize,
    fields: Vec<String>,
}

/// Remove whole-line `#` comments and blank lines from physical line starts
/// outside quoted fields, preserving line count by keeping a newline for each
/// skipped line. Comments or blank lines inside a quoted field are kept.
fn strip_comment_lines(text: &str) -> String {
    let mut filtered = String::new();
    let mut in_quotes = false;
    for raw in text.split_inclusive('\n') {
        let before = in_quotes;
        let content = raw.trim_end_matches(['\r', '\n']);
        if !before {
            let trimmed = content.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                filtered.push('\n');
                continue;
            }
        }
        let mut chars = content.chars().peekable();
        while let Some(ch) = chars.next() {
            if in_quotes {
                if ch == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                    } else {
                        in_quotes = false;
                    }
                }
            } else if ch == '"' {
                in_quotes = true;
            }
        }
        filtered.push_str(raw);
    }
    filtered
}

/// Parse RFC 4180-style CSV records with `delimiter`, skipping comment and
/// blank lines outside quoted fields. The text may start with a UTF-8 BOM.
fn parse_csv_records(input: &str, delimiter: char) -> Result<Vec<CsvRecord>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let filtered = strip_comment_lines(text);
    let mut records = Vec::new();
    let mut chars = filtered.chars().peekable();
    let mut line = 1usize;
    let mut record_line = 1usize;
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_quoted = false;
    let mut record_started = false;

    fn finish_field(fields: &mut Vec<String>, field: &mut String, quoted: &mut bool) {
        fields.push(std::mem::take(field));
        *quoted = false;
    }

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
                if ch == '\n' {
                    line += 1;
                }
                field.push(ch);
            }
            continue;
        }

        match ch {
            '"' if field.is_empty() && !field_quoted => {
                in_quotes = true;
                field_quoted = true;
                record_started = true;
            }
            '"' => {
                return Err(Error::Protocol(format!(
                    "csv line {line}: unexpected quote inside unquoted field"
                )));
            }
            c if c == delimiter => {
                record_started = true;
                finish_field(&mut fields, &mut field, &mut field_quoted);
            }
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if record_started || !fields.is_empty() || !field.is_empty() {
                    finish_field(&mut fields, &mut field, &mut field_quoted);
                    records.push(CsvRecord {
                        line: record_line,
                        fields: std::mem::take(&mut fields),
                    });
                }
                record_started = false;
                line += 1;
                record_line = line;
            }
            other => {
                if field_quoted {
                    return Err(Error::Protocol(format!(
                        "csv line {line}: unexpected character after closing quote"
                    )));
                }
                if !record_started {
                    record_started = true;
                }
                field.push(other);
            }
        }
    }
    if in_quotes {
        return Err(Error::Protocol(format!(
            "csv line {record_line}: unterminated quoted field"
        )));
    }
    if record_started || !fields.is_empty() || !field.is_empty() {
        finish_field(&mut fields, &mut field, &mut field_quoted);
        records.push(CsvRecord { line: record_line, fields });
    }
    Ok(records)
}

#[derive(Clone, Copy, Debug)]
struct ColumnMap {
    len: usize,
    family: usize,
    kind: usize,
    request: usize,
    response: usize,
    bits: usize,
    name_de: usize,
    name_en: usize,
    note: usize,
    scan: Option<usize>,
    alarm: Option<usize>,
}

fn header_column_map(record: &CsvRecord) -> Result<ColumnMap> {
    let names: Vec<String> = record
        .fields
        .iter()
        .map(|f| f.trim().to_ascii_lowercase())
        .collect();
    let mut seen = BTreeSet::new();
    for name in &names {
        if !seen.insert(name.as_str()) {
            return Err(Error::Protocol(format!(
                "csv header line {}: duplicate column '{name}'",
                record.line
            )));
        }
        if !CARUSPEX_ECU_REQUIRED_COLUMNS.contains(&name.as_str())
            && !CARUSPEX_ECU_OPTIONAL_COLUMNS.contains(&name.as_str())
        {
            return Err(Error::Protocol(format!(
                "csv header line {}: unknown column '{name}'",
                record.line
            )));
        }
    }
    let find = |name: &str| {
        names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| {
                Error::Protocol(format!(
                    "csv header line {}: missing required column '{name}'",
                    record.line
                ))
            })
    };
    let map = ColumnMap {
        len: names.len(),
        family: find("family")?,
        kind: find("kind")?,
        request: find("request")?,
        response: find("response")?,
        bits: find("bits")?,
        name_de: find("name_de")?,
        name_en: find("name_en")?,
        note: find("note")?,
        scan: names.iter().position(|n| n == "scan"),
        alarm: names.iter().position(|n| n == "alarm"),
    };
    Ok(map)
}

fn is_hex_address(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty() && s.len() <= 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalize_required(raw: &str, column: &str, line: usize) -> Result<String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(Error::Protocol(format!(
            "csv line {line}: empty required column '{column}'"
        )));
    }
    Ok(value.to_string())
}

fn optional_cell(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Parse one Caruspex ECU CSV text. The returned entries have an empty
/// `source`; use [`parse_caruspex_ecu_csv_source`] or [`load_caruspex_ecus`]
/// to attach provenance.
pub fn parse_caruspex_ecu_csv(input: &str) -> Result<Vec<CaruspexEcu>> {
    parse_caruspex_ecu_csv_source(input, "")
}

/// Parse one Caruspex ECU CSV text and attach `source` to every entry.
pub fn parse_caruspex_ecu_csv_source(input: &str, source: &str) -> Result<Vec<CaruspexEcu>> {
    let records = parse_csv_records(input, ',')?;
    let mut iter = records.into_iter();
    let header = iter.next().ok_or_else(|| {
        Error::Protocol("caruspex ecu csv: missing header after comments".into())
    })?;
    let columns = header_column_map(&header)?;
    let mut entries = Vec::new();
    for record in iter {
        let row_no = record.line;
        if record.fields.len() != columns.len {
            return Err(Error::Protocol(format!(
                "csv line {row_no}: expected {} columns, got {}",
                columns.len,
                record.fields.len()
            )));
        }
        let family = normalize_required(&record.fields[columns.family], "family", row_no)?
            .to_ascii_uppercase();
        let kind = normalize_required(&record.fields[columns.kind], "kind", row_no)?
            .to_ascii_lowercase();
        let request = normalize_required(&record.fields[columns.request], "request", row_no)?
            .to_ascii_uppercase();
        let response = normalize_required(&record.fields[columns.response], "response", row_no)?
            .to_ascii_uppercase();
        if !is_hex_address(&request) {
            return Err(Error::Protocol(format!(
                "csv line {row_no}: invalid hex request '{request}'"
            )));
        }
        if !is_hex_address(&response) {
            return Err(Error::Protocol(format!(
                "csv line {row_no}: invalid hex response '{response}'"
            )));
        }
        let bits_raw = normalize_required(&record.fields[columns.bits], "bits", row_no)?;
        let bits = CaruspexBits::parse(&bits_raw).ok_or_else(|| {
            Error::Protocol(format!(
                "csv line {row_no}: unsupported bits '{bits_raw}' (expected 11, 29 or ext)"
            ))
        })?;
        let name_de = normalize_required(&record.fields[columns.name_de], "name_de", row_no)?;
        let name_en = normalize_required(&record.fields[columns.name_en], "name_en", row_no)?;
        let note = normalize_required(&record.fields[columns.note], "note", row_no)?;
        let scan = columns
            .scan
            .and_then(|idx| optional_cell(&record.fields[idx]));
        let alarm = columns
            .alarm
            .and_then(|idx| optional_cell(&record.fields[idx]));
        entries.push(CaruspexEcu {
            source: source.to_string(),
            family,
            kind,
            request,
            response,
            bits,
            name_de,
            name_en,
            note,
            scan,
            alarm,
        });
    }
    Ok(entries)
}

fn looks_like_ecu_csv(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        return lower.starts_with("family,kind,request,response,bits,name_de,name_en,note");
    }
    false
}

fn collect_csv_paths(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?
        .map(|entry| {
            entry
                .map(|e| e.path())
                .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))
        })
        .collect::<Result<Vec<_>>>()?;
    entries.sort();
    for path in entries {
        let meta = fs::metadata(&path)
            .map_err(|e| Error::Io(format!("stat {}: {e}", path.display())))?;
        if meta.is_dir() {
            collect_csv_paths(&path, out)?;
        } else if meta.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn decode_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path)
        .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}

/// Catalog over all parsed Caruspex ECU CSV rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaruspexEcuCatalog {
    entries: Vec<CaruspexEcu>,
}

impl CaruspexEcuCatalog {
    /// Build a catalog from pre-parsed rows.
    pub fn from_entries(entries: Vec<CaruspexEcu>) -> Self {
        Self { entries }
    }

    /// All raw rows in deterministic file/row order (duplicates preserved).
    pub fn entries(&self) -> &[CaruspexEcu] {
        &self.entries
    }

    /// Total parsed rows across all files (raw, duplicates preserved).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no rows were loaded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Distinct source CSV paths, sorted.
    pub fn sources(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|e| e.source.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Rows deduplicated by full record content (ignoring `source`), first
    /// occurrence wins. The local mirror contains exact copies of five global
    /// CSVs under both `global/caruspex` and `global/sensei-caruspex`.
    pub fn unique_rows(&self) -> Vec<&CaruspexEcu> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for entry in &self.entries {
            let key = (
                entry.family.as_str(),
                entry.kind.as_str(),
                entry.request.as_str(),
                entry.response.as_str(),
                entry.bits,
                entry.name_de.as_str(),
                entry.name_en.as_str(),
                entry.note.as_str(),
                entry.scan.as_deref(),
                entry.alarm.as_deref(),
            );
            if seen.insert(key) {
                out.push(entry);
            }
        }
        out
    }

    /// Number of distinct rows ignoring `source`.
    pub fn unique_count(&self) -> usize {
        self.unique_rows().len()
    }

    /// Filter rows by any combination of family, kind, request and response.
    /// Comparisons are case-insensitive; request/response hex text is
    /// normalized to uppercase.
    pub fn lookup(
        &self,
        family: Option<&str>,
        kind: Option<&str>,
        request: Option<&str>,
        response: Option<&str>,
    ) -> Vec<&CaruspexEcu> {
        let family = family.map(str::trim).filter(|s| !s.is_empty());
        let kind = kind.map(str::trim).filter(|s| !s.is_empty());
        let request = request.map(str::trim).filter(|s| !s.is_empty());
        let response = response.map(str::trim).filter(|s| !s.is_empty());
        self.entries
            .iter()
            .filter(|e| {
                family.is_none_or(|f| e.family.eq_ignore_ascii_case(f))
                    && kind.is_none_or(|k| e.kind.eq_ignore_ascii_case(k))
                    && request.is_none_or(|r| e.request.eq_ignore_ascii_case(r))
                    && response.is_none_or(|r| e.response.eq_ignore_ascii_case(r))
            })
            .collect()
    }

    /// Rows for one family label (case-insensitive).
    pub fn lookup_family(&self, family: &str) -> Vec<&CaruspexEcu> {
        self.lookup(Some(family), None, None, None)
    }

    /// Rows for one functional kind (case-insensitive).
    pub fn lookup_kind(&self, kind: &str) -> Vec<&CaruspexEcu> {
        self.lookup(None, Some(kind), None, None)
    }

    /// Rows with the given request/response address pair (hex,
    /// case-insensitive).
    pub fn lookup_address(&self, request: &str, response: &str) -> Vec<&CaruspexEcu> {
        self.lookup(None, None, Some(request), Some(response))
    }

    /// Free-text search across family, kind, request, response, names, note
    /// and scan/alarm flags. All whitespace-separated query tokens must
    /// match; `limit == 0` or an empty query returns no rows.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&CaruspexEcu> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .collect();
        if tokens.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut out: Vec<&CaruspexEcu> = self
            .entries
            .iter()
            .filter(|entry| {
                let haystack = format!(
                    "{} {} {} {} {} {} {} {} {} {}",
                    entry.source,
                    entry.family,
                    entry.kind,
                    entry.request,
                    entry.response,
                    entry.bits.as_str(),
                    entry.name_de,
                    entry.name_en,
                    entry.note,
                    entry.scan.as_deref().unwrap_or(""),
                )
                .to_ascii_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .collect();
        out.sort_by(|a, b| {
            a.family
                .cmp(&b.family)
                .then_with(|| a.kind.cmp(&b.kind))
                .then_with(|| a.request.cmp(&b.request))
                .then_with(|| a.response.cmp(&b.response))
                .then_with(|| a.source.cmp(&b.source))
        });
        out.truncate(limit);
        out
    }

    /// Deterministic summary JSON (counts by family, kind, bits, source and
    /// flags).
    pub fn summary_json(&self) -> Json {
        let mut families: BTreeMap<String, usize> = BTreeMap::new();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut bits: BTreeMap<String, usize> = BTreeMap::new();
        let mut sources: BTreeMap<String, usize> = BTreeMap::new();
        let mut scan_no = 0usize;
        let mut alarm_yes = 0usize;
        for entry in &self.entries {
            *families.entry(entry.family.clone()).or_insert(0) += 1;
            *kinds.entry(entry.kind.clone()).or_insert(0) += 1;
            *bits
                .entry(entry.bits.as_str().to_string())
                .or_insert(0) += 1;
            *sources.entry(entry.source.clone()).or_insert(0) += 1;
            if entry.scan_disabled() {
                scan_no += 1;
            }
            if entry.alarms_on_poll() {
                alarm_yes += 1;
            }
        }
        let map_json = |map: BTreeMap<String, usize>| {
            Json::Object(
                map.into_iter()
                    .map(|(k, v)| (k, Json::Number(v as f64)))
                    .collect(),
            )
        };
        let unique = self.unique_count();
        Json::Object(vec![
            ("files".into(), Json::Number(sources.len() as f64)),
            ("entries".into(), Json::Number(self.entries.len() as f64)),
            ("unique_entries".into(), Json::Number(unique as f64)),
            (
                "duplicate_entries".into(),
                Json::Number((self.entries.len() - unique) as f64),
            ),
            ("families".into(), map_json(families)),
            ("kinds".into(), map_json(kinds)),
            ("bits".into(), map_json(bits)),
            ("sources".into(), map_json(sources)),
            ("scan_no".into(), Json::Number(scan_no as f64)),
            ("alarm_yes".into(), Json::Number(alarm_yes as f64)),
            ("vehicle_verified".into(), Json::Bool(VEHICLE_VERIFIED)),
            ("read_only".into(), Json::Bool(true)),
        ])
    }
}

/// Load all Caruspex ECU CSV files under the 13 documented brand roots of
/// `data_root` (a `data` directory). Returns an error if `data_root` is not a
/// directory or no ECU CSV files are found. Files with unrelated CSV headers
/// under the Caruspex trees are ignored.
pub fn load_caruspex_ecus(data_root: &str) -> Result<CaruspexEcuCatalog> {
    let root = Path::new(data_root);
    let meta = fs::metadata(root)
        .map_err(|e| Error::Io(format!("stat {data_root}: {e}")))?;
    if !meta.is_dir() {
        return Err(Error::Io(format!("{data_root}: not a directory")));
    }
    let mut paths = Vec::new();
    for brand in CARUSPEX_ECU_ROOTS {
        let brand_dir = root.join(brand);
        if !brand_dir.is_dir() {
            continue;
        }
        let mut children: Vec<PathBuf> = fs::read_dir(&brand_dir)
            .map_err(|e| Error::Io(format!("read_dir {}: {e}", brand_dir.display())))?
            .map(|entry| {
                entry
                    .map(|e| e.path())
                    .map_err(|e| Error::Io(format!("read_dir {}: {e}", brand_dir.display())))
            })
            .collect::<Result<Vec<_>>>()?;
        children.sort();
        for child in children {
            let is_caruspex = child
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.ends_with("caruspex"));
            if is_caruspex && child.is_dir() {
                collect_csv_paths(&child, &mut paths)?;
            }
        }
    }
    paths.sort();
    let mut entries = Vec::new();
    for path in paths {
        let text = decode_text(&path)?;
        if !looks_like_ecu_csv(&text) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let rows = parse_caruspex_ecu_csv_source(&text, &rel).map_err(|e| match e {
            Error::Protocol(msg) => Error::Protocol(format!("{rel}: {msg}")),
            other => other,
        })?;
        entries.extend(rows);
    }
    if entries.is_empty() {
        return Err(Error::Protocol(format!(
            "caruspex ecus: no ECU CSV rows under {data_root}"
        )));
    }
    Ok(CaruspexEcuCatalog { entries })
}

/// Serialize a lookup result list to JSON.
pub fn lookup_json(rows: &[&CaruspexEcu]) -> Json {
    Json::Array(rows.iter().map(|row| row.to_json()).collect())
}

/// Stringify a [`CaruspexEcu`] row.
pub fn to_json_string(row: &CaruspexEcu) -> String {
    json::stringify(&row.to_json())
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
            "openlaunch-caruspex-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn real_data_root() -> Option<PathBuf> {
        for base in ["../../data", "data", "../data", "../../../data"] {
            let path = PathBuf::from(base);
            if path.join("bmw/caruspex/ecus/bmw.csv").is_file() {
                return Some(path);
            }
        }
        None
    }

    #[test]
    fn parses_quotes_comments_bom_and_optional_columns() {
        let input = "\u{feff}# header comment, with comma\r\n\
family,kind,request,response,bits,name_de,name_en,note,alarm,scan\r\n\
FORD,body,700,708,11,\"Steuergerät, vorn\",\"Body control, \"\"front\"\"\",\"note, with comma\",yes,no\r\n\
# another comment\r\n\
FORD,engine,7E0,7E8,11,Motor,\"Engine, main\",plain,,\r\n";
        let entries = parse_caruspex_ecu_csv_source(input, "ford/caruspex/ecus/ford.csv").unwrap();
        assert_eq!(entries.len(), 2);
        let first = &entries[0];
        assert_eq!(first.source, "ford/caruspex/ecus/ford.csv");
        assert_eq!(first.family, "FORD");
        assert_eq!(first.kind, "body");
        assert_eq!(first.request, "700");
        assert_eq!(first.response, "708");
        assert_eq!(first.bits, CaruspexBits::Can11);
        assert_eq!(first.name_de, "Steuergerät, vorn");
        assert_eq!(first.name_en, "Body control, \"front\"");
        assert_eq!(first.note, "note, with comma");
        assert_eq!(first.alarm.as_deref(), Some("yes"));
        assert_eq!(first.scan.as_deref(), Some("no"));
        assert!(first.scan_disabled());
        assert!(first.alarms_on_poll());
        let second = &entries[1];
        assert_eq!(second.kind, "engine");
        assert_eq!(second.name_en, "Engine, main");
        assert_eq!(second.alarm, None);
        assert_eq!(second.scan, None);
        assert!(!second.scan_disabled());
        assert!(!second.alarms_on_poll());

        // note-only header and CRLF/normalized values.
        let legacy = "family,kind,request,response,bits,name_de,name_en,note\n\
BMW,engine,6f1,612,ext,Motorsteuerung,Engine control,address 12; OBDb\n";
        let rows = parse_caruspex_ecu_csv(legacy).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].request, "6F1");
        assert_eq!(rows[0].response, "612");
        assert_eq!(rows[0].bits, CaruspexBits::Extended);
        assert_eq!(rows[0].bits.as_str(), "ext");
        assert_eq!(rows[0].source, "");

        // Quoted field with embedded newline and comma.
        let multiline = "family,kind,request,response,bits,name_de,name_en,note\n\
VAG,other,700,708,11,Name,English,\"line one,\nline two\"\n";
        let rows = parse_caruspex_ecu_csv(multiline).unwrap();
        assert_eq!(rows[0].note, "line one,\nline two");
    }

    #[test]
    fn rejects_malformed_csv_rows_and_headers() {
        // Missing header / only comments.
        assert!(parse_caruspex_ecu_csv("# only comment\n").is_err());
        assert!(parse_caruspex_ecu_csv("").is_err());
        // Unknown/missing/duplicate header columns.
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en\nBMW,engine,6F1,612,ext,A,B\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note,extra\nBMW,engine,6F1,612,ext,A,B,n,x\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note,note\nBMW,engine,6F1,612,ext,A,B,n,n\n"
        )
        .is_err());
        // Wrong column count.
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612,ext,A,B\n"
        )
        .is_err());
        // Empty required columns.
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\n,engine,6F1,612,ext,A,B,n\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612,ext,A,B,\n"
        )
        .is_err());
        // Invalid bits and hex addresses.
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612,8,A,B,n\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,XYZ,612,ext,A,B,n\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,6120,ext,A,B,n\n"
        )
        .is_ok());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612xyz,ext,A,B,n\n"
        )
        .is_err());
        // Unterminated quote and stray quote.
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612,ext,\"A,B,n\n"
        )
        .is_err());
        assert!(parse_caruspex_ecu_csv(
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1,612,ext,A\"B,B,n\n"
        )
        .is_err());
    }

    #[test]
    fn catalog_lookup_search_summary_and_json() {
        let rows = parse_caruspex_ecu_csv_source(
            "family,kind,request,response,bits,name_de,name_en,note,scan,alarm\n\
BMW,engine,6F1,612,ext,Motorsteuerung,Engine control,address 12,,\n\
BMW,brakes,6F1,629,ext,Fahrdynamik,Stability control,address 29,no,\n\
MG,body,740,748,11,Bordnetz,Body control,OVMS,,yes\n",
            "fixture.csv",
        )
        .unwrap();
        let catalog = CaruspexEcuCatalog::from_entries(rows);
        assert_eq!(catalog.len(), 3);
        assert!(!catalog.is_empty());
        assert_eq!(catalog.sources(), vec!["fixture.csv"]);
        assert_eq!(catalog.unique_count(), 3);
        assert_eq!(catalog.lookup_family("bmw").len(), 2);
        assert_eq!(catalog.lookup_kind("body").len(), 1);
        assert_eq!(catalog.lookup_address("6f1", "629").len(), 1);
        assert_eq!(
            catalog
                .lookup(Some("BMW"), Some("engine"), Some("6F1"), Some("612"))
                .len(),
            1
        );
        assert_eq!(catalog.lookup(Some("NOPE"), None, None, None).len(), 0);

        let hits = catalog.search("engine control", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].request, "6F1");
        assert_eq!(catalog.search("", 10).len(), 0);
        assert_eq!(catalog.search("bmw", 0).len(), 0);
        assert_eq!(catalog.search("bmw", 1).len(), 1);

        let summary = catalog.summary_json();
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("unique_entries").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("duplicate_entries").and_then(Json::as_u32), Some(0));
        assert_eq!(
            summary.get("scan_no").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(summary.get("alarm_yes").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("vehicle_verified"), Some(&Json::Bool(false)));
        let text = json::stringify(&summary);
        assert!(text.contains("\"BMW\":2"));
        assert!(text.contains("\"ext\":2"));
        let row_json = json::stringify(&catalog.entries()[0].to_json());
        assert!(row_json.contains("\"vehicle_verified\":false"));
        assert_eq!(to_json_string(&catalog.entries()[0]), row_json);
        assert_eq!(lookup_json(&catalog.lookup_family("MG")).as_array().unwrap().len(), 1);
    }

    #[test]
    fn loader_scans_documented_roots_and_temp_fixture() {
        let root = temp_root("loader");
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let header = "family,kind,request,response,bits,name_de,name_en,note\n";
        write(
            "global/caruspex/data/ecus/jlr.csv",
            &format!("{header}JLR,engine,7E0,7E8,11,Motor,Engine,a\n"),
        );
        write(
            "global/sensei-caruspex/data/ecus/jlr.csv",
            &format!("{header}JLR,engine,7E0,7E8,11,Motor,Engine,a\n"),
        );
        write(
            "ev/caruspex/nissan-ecus.csv",
            &format!("{header}NISSAN,battery,703,70B,11,Batterie,Battery,b\n"),
        );
        write(
            "ev/caruspex/not-ecu.csv",
            "pid,name\n123,Unrelated\n",
        );
        write(
            "renault/caruspex/renault.csv",
            &format!("{header}RENAULT,engine,7E0,7E8,11,Moteur,Engine,c\n"),
        );
        let catalog = load_caruspex_ecus(&root.to_string_lossy()).unwrap();
        assert_eq!(catalog.len(), 3);
        assert_eq!(catalog.unique_count(), 2);
        assert_eq!(catalog.sources().len(), 3);
        assert_eq!(catalog.lookup_family("RENAULT").len(), 0);
        assert_eq!(catalog.lookup_address("703", "70B").len(), 1);
        let summary = catalog.summary_json();
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("duplicate_entries").and_then(Json::as_u32), Some(1));

        // Malformed ECU file errors with path context; missing root errors.
        write(
            "bmw/caruspex/ecus/bmw.csv",
            "family,kind,request,response,bits,name_de,name_en,note\nBMW,engine,6F1\n",
        );
        assert!(load_caruspex_ecus(&root.to_string_lossy()).is_err());
        assert!(load_caruspex_ecus("/no-such-caruspex-data-root").is_err());
        let empty = temp_root("empty");
        assert!(load_caruspex_ecus(&empty.to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn real_data_smoke_65_files_1199_rows_and_samples() {
        let Some(root) = real_data_root() else {
            eprintln!("caruspex real-data smoke skipped: data/ symlink missing");
            return;
        };
        let catalog = load_caruspex_ecus(&root.to_string_lossy()).expect("load real caruspex ECUs");
        assert_eq!(catalog.len(), 1199, "raw rows across 65 CSV files");
        assert_eq!(catalog.sources().len(), 65);
        assert_eq!(catalog.unique_count(), 625);
        let summary = catalog.summary_json();
        assert_eq!(summary.get("files").and_then(Json::as_u32), Some(65));
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(1199));
        assert_eq!(
            summary.get("duplicate_entries").and_then(Json::as_u32),
            Some(574)
        );
        assert_eq!(summary.get("scan_no").and_then(Json::as_u32), Some(199));
        assert_eq!(summary.get("alarm_yes").and_then(Json::as_u32), Some(2));
        let family_count = summary
            .get("families")
            .and_then(Json::as_object)
            .map_or(0, |o| o.len());
        assert_eq!(family_count, 35);
        let kind_count = summary
            .get("kinds")
            .and_then(Json::as_object)
            .map_or(0, |o| o.len());
        assert_eq!(kind_count, 18);
        let bits = summary.get("bits").unwrap();
        assert_eq!(bits.get("11").and_then(Json::as_u32), Some(947));
        assert_eq!(bits.get("29").and_then(Json::as_u32), Some(180));
        assert_eq!(bits.get("ext").and_then(Json::as_u32), Some(72));

        let bmw = catalog
            .lookup(Some("BMW"), Some("engine"), Some("6F1"), Some("612"))
            .into_iter()
            .next()
            .expect("BMW DME row");
        assert_eq!(bmw.source, "bmw/caruspex/ecus/bmw.csv");
        assert_eq!(bmw.bits, CaruspexBits::Extended);
        assert_eq!(bmw.name_en, "Engine control (DME)");
        assert_eq!(bmw.note, "address 12; OBDb; evDash");
        assert_eq!(bmw.scan, None);

        let nissan = catalog
            .lookup(Some("NISSAN"), Some("engine"), Some("7E0"), Some("7E8"))
            .into_iter()
            .find(|e| e.name_en == "Engine control")
            .expect("Nissan engine row");
        assert_eq!(nissan.source, "ev/caruspex/nissan-ecus.csv");
        assert_eq!(nissan.bits, CaruspexBits::Can11);
        assert_eq!(nissan.request, "7E0");

        let mg_alarm = catalog
            .lookup_address("740", "748")
            .into_iter()
            .find(|e| e.alarms_on_poll())
            .expect("MG alarm row");
        assert_eq!(mg_alarm.source, "global/sensei-caruspex/data/ecus/mg.csv");

        let jlr_dups = catalog.lookup_family("JLR");
        assert_eq!(jlr_dups.len(), 88, "mirrored global copy preserves both rows");
        assert_eq!(jlr_dups[0].source, "global/caruspex/data/ecus/jlr.csv");
        assert!(!catalog.search("engine control", 5).is_empty());

        // Deterministic repeat load.
        let again =
            load_caruspex_ecus(&root.to_string_lossy()).expect("reload real caruspex ECUs");
        assert_eq!(catalog, again);
    }
}
