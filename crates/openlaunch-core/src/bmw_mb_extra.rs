//! WP9 lane `wp9-bmw-mb`: extra BMW + Mercedes data parsers.
//!
//! Only local, text-based sources under `data/` are read (std-only Rust, no
//! network, no binary/SQLite parsing):
//!
//! * `bmw/gtsulaia-bimmercode/data/{codes,data}.json` — BimmerCode DTC JSON
//!   with `en`/`ru`/`ka` titles, descriptions, solutions and per-code
//!   metadata (models, engine codes, category, severity, optional `software`
//!   and `pCodes`). `codes.json` has 74 entries and `data.json` has 9,876;
//!   44 codes appear in both files (9,950 entries, 9,906 unique codes).
//!   Duplicates are preserved; [`load_bimmercode_dir`] reads `codes.json`
//!   first, so singular [`lookup_bimmercode`] returns the curated `codes.json`
//!   record for an overlapping P/OBD code while [`lookup_bimmercode_all`]
//!   exposes every record.
//! * `bmw/bmw-pid-data/*_pid_data.csv` — six BMW engine PID tables (`B48`,
//!   `B58`, `N55`, `N63`, `S55`, `S63`; 1,996 rows total) with columns
//!   `PID,Description,Units,Data Type,Multiply,Divide,Add`.
//! * `bmw/ms42_can_wiki.txt` and `bmw/ms43_can_wiki.txt` — MS4X wiki CAN
//!   message tables (`ARBID 0x...`) and per-frame byte documentation.
//! * `mercedes/mbux-port/204/*.txt` — W204 bus logs (EIS/EZS style frame and
//!   signal catalogue: 4 bus files, 1,005 valid frames, 5,082 signals,
//!   5,859 raw values). One source line has an invalid frame id
//!   (`SD_RS_CRCM (0x0haben)`) and is kept as a recoverable issue in the
//!   lenient parser; [`parse_w204_bus_strict`] rejects it.
//! * `staged/google_sheets/mercedes_w203_can__*.csv` — seven W203 CAN bus
//!   spreadsheet tabs (645 CSV rows) loaded with quote/newline-aware CSV
//!   parsing.
//! * `mercedes/w203-canbus/` — C++/Arduino source tree; CAN identifiers are
//!   extracted literally from `#define` macros and `can_id == / = 0x...`
//!   expressions (skipping `.git`, build/dump artifacts and the binary
//!   `.zip`).
//!
//! Binary `.prg`/`.ipo` files from `bmw-advanced-tools` are intentionally
//! out of scope and never read. All lookup/search ordering and JSON output
//! is deterministic. These sources contain DTC / CAN frame / PID data only
//! (no UDS DIDs or request/response pairs), so the simulator smoke test
//! uses the crate's existing BMW brand simulator pack over `MockTransport`
//! and pairs the simulated stored DTCs with parsed BimmerCode entries; it
//! does not invent any CAN ID or DID.

use crate::equation::split_csv_line;
use crate::json::Json;
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Shared small helpers
// ---------------------------------------------------------------------------

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

fn string_array_json(items: &[String]) -> Json {
    Json::Array(items.iter().cloned().map(Json::String).collect())
}

fn count_map_json(map: &BTreeMap<String, usize>) -> Json {
    Json::Object(
        map.iter()
            .map(|(key, count)| (key.clone(), Json::Number(*count as f64)))
            .collect(),
    )
}

fn req_str(value: &Json, key: &str, ctx: &str) -> Result<String> {
    value
        .get(key)
        .and_then(Json::as_str)
        .map(str::to_string)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected string field `{key}`")))
}

fn req_string_array(value: &Json, key: &str, ctx: &str) -> Result<Vec<String>> {
    let field = value
        .get(key)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing array field `{key}`")))?;
    parse_string_array(field, &format!("{ctx}.{key}"))
}

fn opt_string_array(value: &Json, key: &str, ctx: &str) -> Result<Vec<String>> {
    match value.get(key) {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(field) => parse_string_array(field, &format!("{ctx}.{key}")),
    }
}

fn parse_string_array(value: &Json, ctx: &str) -> Result<Vec<String>> {
    let items = value
        .as_array()
        .ok_or_else(|| Error::Protocol(format!("{ctx}: expected array of strings")))?;
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let text = item
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{ctx}[{index}]: expected string")))?;
        out.push(text.to_string());
    }
    Ok(out)
}

fn parse_hex_u32(raw: &str) -> std::result::Result<u32, String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid hex value `{raw}`"));
    }
    u32::from_str_radix(hex, 16).map_err(|_| format!("invalid hex value `{raw}`"))
}

// A local JSON parser for large UTF-8 documents.
//
// `crate::json::parse` is fine for small inputs, but its string reader calls
// `str::from_utf8` on the entire remaining input for every non-ASCII
// character, which is quadratic on the 19 MB BimmerCode JSON full of
// Russian/Georgian text. This parser emits the same `crate::json::Json` tree
// with a linear UTF-8 string scan and a nesting-depth cap.

struct FastJsonParser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> FastJsonParser<'a> {
    fn err(&self, msg: &str) -> Error {
        Error::Protocol(format!("json at byte {}: {msg}", self.pos))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<()> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", byte as char)))
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Json> {
        if depth > 128 {
            return Err(self.err("maximum nesting depth exceeded"));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => Ok(Json::String(self.parse_string()?)),
            Some(b't') => {
                self.parse_literal(b"true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.parse_literal(b"false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.parse_literal(b"null")?;
                Ok(Json::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.err("unexpected character")),
            None => Err(self.err("unexpected end of input")),
        }
    }

    fn parse_literal(&mut self, literal: &[u8]) -> Result<()> {
        if self.bytes.len() >= self.pos + literal.len()
            && &self.bytes[self.pos..self.pos + literal.len()] == literal
        {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(self.err("invalid literal"))
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Json> {
        self.expect(b'{')?;
        self.skip_ws();
        let mut out = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(out));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.err("expected string key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect(b':')?;
            let value = self.parse_value(depth)?;
            out.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err(self.err("expected ',' or '}'")),
            }
        }
        Ok(Json::Object(out))
    }

    fn parse_array(&mut self, depth: usize) -> Result<Json> {
        self.expect(b'[')?;
        self.skip_ws();
        let mut out = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(out));
        }
        loop {
            out.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => break,
                _ => return Err(self.err("expected ',' or ']'")),
            }
        }
        Ok(Json::Array(out))
    }

    fn parse_string(&mut self) -> Result<String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let byte = self.bytes[self.pos];
            match byte {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(escape) = self.bump() else {
                        return Err(self.err("truncated escape"));
                    };
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            let ch = if (0xD800..=0xDBFF).contains(&code) {
                                if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                                    return Err(self.err("bad unicode surrogate pair"));
                                }
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(self.err("bad low surrogate"));
                                }
                                let cp = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                char::from_u32(cp)
                                    .ok_or_else(|| self.err("invalid unicode"))?
                            } else {
                                char::from_u32(code as u32)
                                    .ok_or_else(|| self.err("invalid unicode"))?
                            };
                            out.push(ch);
                        }
                        _ => return Err(self.err("unknown escape sequence")),
                    }
                }
                0x00..=0x1F => return Err(self.err("control character in string")),
                0x20..=0x7F => {
                    out.push(byte as char);
                    self.pos += 1;
                }
                _ => {
                    let rest = &self.input[self.pos..];
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| self.err("invalid utf-8"))?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err(self.err("unterminated string"))
    }

    fn parse_hex4(&mut self) -> Result<u16> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let Some(byte) = self.bump() else {
                return Err(self.err("truncated unicode escape"));
            };
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(self.err("invalid unicode escape")),
            };
            value = (value << 4) | digit as u16;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Json> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(self.err("invalid number"));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let fraction_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == fraction_start {
                return Err(self.err("invalid number fraction"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exponent_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exponent_start {
                return Err(self.err("invalid number exponent"));
            }
        }
        let raw = &self.input[start..self.pos];
        let number: f64 = raw.parse().map_err(|_| self.err("invalid number"))?;
        Ok(Json::Number(number))
    }
}

fn parse_json_fast(input: &str) -> Result<Json> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut parser = FastJsonParser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(parser.err("trailing characters after JSON value"));
    }
    Ok(value)
}

// ---------------------------------------------------------------------------
// BimmerCode DTC JSON
// ---------------------------------------------------------------------------

/// Localized text fields preserved exactly as stored in BimmerCode JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalizedText {
    pub en: String,
    pub ru: String,
    pub ka: String,
}

impl LocalizedText {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("en".into(), Json::String(self.en.clone())),
            ("ru".into(), Json::String(self.ru.clone())),
            ("ka".into(), Json::String(self.ka.clone())),
        ])
    }

    pub fn is_complete(&self) -> bool {
        !self.en.trim().is_empty() && !self.ru.trim().is_empty() && !self.ka.trim().is_empty()
    }
}

/// Localized solution lists (`en`, `ru`, `ka`) preserved from the JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalizedSolutions {
    pub en: Vec<String>,
    pub ru: Vec<String>,
    pub ka: Vec<String>,
}

impl LocalizedSolutions {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("en".into(), string_array_json(&self.en)),
            ("ru".into(), string_array_json(&self.ru)),
            ("ka".into(), string_array_json(&self.ka)),
        ])
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty() && self.ru.is_empty() && self.ka.is_empty()
    }
}

/// One BimmerCode diagnostic trouble code record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BimmerCodeEntry {
    pub code: String,
    pub title: LocalizedText,
    pub description: LocalizedText,
    pub solutions: LocalizedSolutions,
    pub applicable_models: Vec<String>,
    pub engine_codes: Vec<String>,
    pub category: String,
    pub severity: String,
    pub software: Vec<String>,
    pub p_codes: Vec<String>,
    /// Source file label supplied by the loader (`codes.json` / `data.json`);
    /// empty for direct [`parse_bimmercode_json`] calls.
    pub source: String,
}

impl BimmerCodeEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("title".into(), self.title.to_json()),
            ("description".into(), self.description.to_json()),
            ("solutions".into(), self.solutions.to_json()),
            (
                "applicable_models".into(),
                string_array_json(&self.applicable_models),
            ),
            ("engine_codes".into(), string_array_json(&self.engine_codes)),
            ("category".into(), Json::String(self.category.clone())),
            ("severity".into(), Json::String(self.severity.clone())),
            ("software".into(), string_array_json(&self.software)),
            ("p_codes".into(), string_array_json(&self.p_codes)),
            ("source".into(), Json::String(self.source.clone())),
        ])
    }
}

/// Parsed BimmerCode JSON (one file or a directory merge).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BimmerCodeDataset {
    pub entries: Vec<BimmerCodeEntry>,
}

impl BimmerCodeDataset {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn unique_code_count(&self) -> usize {
        let unique: BTreeSet<String> = self
            .entries
            .iter()
            .map(|entry| normalize_bimmer_code(&entry.code))
            .collect();
        unique.len()
    }

    /// Deterministic summary JSON with exact entry/source/label counts.
    pub fn summary_json(&self) -> Json {
        let mut sources: BTreeMap<String, usize> = BTreeMap::new();
        let mut categories: BTreeMap<String, usize> = BTreeMap::new();
        let mut severities: BTreeMap<String, usize> = BTreeMap::new();
        let mut models: BTreeSet<String> = BTreeSet::new();
        let mut engines: BTreeSet<String> = BTreeSet::new();
        for entry in &self.entries {
            let source = if entry.source.is_empty() {
                "<inline>"
            } else {
                entry.source.as_str()
            };
            *sources.entry(source.to_string()).or_insert(0) += 1;
            *categories
                .entry(entry.category.clone())
                .or_insert(0) += 1;
            *severities
                .entry(entry.severity.clone())
                .or_insert(0) += 1;
            models.extend(entry.applicable_models.iter().cloned());
            engines.extend(entry.engine_codes.iter().cloned());
        }
        let unique = self.unique_code_count();
        Json::Object(vec![
            ("entries".into(), Json::Number(self.entries.len() as f64)),
            ("unique_codes".into(), Json::Number(unique as f64)),
            (
                "duplicate_entries".into(),
                Json::Number(self.entries.len().saturating_sub(unique) as f64),
            ),
            ("sources".into(), count_map_json(&sources)),
            ("by_category".into(), count_map_json(&categories)),
            ("by_severity".into(), count_map_json(&severities)),
            ("models".into(), Json::Number(models.len() as f64)),
            ("engine_codes".into(), Json::Number(engines.len() as f64)),
        ])
    }

    /// Deterministic JSON for one lookup, or `null` when absent.
    pub fn lookup_json(&self, code: &str) -> Json {
        lookup_bimmercode(self, code)
            .map(BimmerCodeEntry::to_json)
            .unwrap_or(Json::Null)
    }

    /// Deterministic JSON array for a search.
    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            search_bimmercode(self, query, limit)
                .into_iter()
                .map(BimmerCodeEntry::to_json)
                .collect(),
        )
    }
}

fn parse_localized_text(value: &Json, field: &str, ctx: &str) -> Result<LocalizedText> {
    let obj = value
        .get(field)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing `{field}` object")))?;
    let subctx = format!("{ctx}.{field}");
    Ok(LocalizedText {
        en: req_str(obj, "en", &subctx)?,
        ru: req_str(obj, "ru", &subctx)?,
        ka: req_str(obj, "ka", &subctx)?,
    })
}

fn parse_localized_solutions(value: &Json, ctx: &str) -> Result<LocalizedSolutions> {
    let obj = value
        .get("solutions")
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing `solutions` object")))?;
    let subctx = format!("{ctx}.solutions");
    Ok(LocalizedSolutions {
        en: req_string_array(obj, "en", &subctx)?,
        ru: req_string_array(obj, "ru", &subctx)?,
        ka: req_string_array(obj, "ka", &subctx)?,
    })
}

/// Normalize a code for case-insensitive lookup; accepts an optional `0x`
/// prefix for hex DTCs (e.g. `0x102613` -> `102613`).
pub fn normalize_bimmer_code(raw: &str) -> String {
    let trimmed = raw.trim();
    let upper = trimmed.to_ascii_uppercase();
    upper.strip_prefix("0X").unwrap_or(&upper).to_string()
}

/// Parse one BimmerCode JSON document (`{"codes":[...]}`).
///
/// Requires the root object with a `codes` array and every entry's `code`,
/// `title`/`description`/`solutions` (`en`/`ru`/`ka`), `applicableModels`,
/// `category` and `severity`. `engineCodes`, `software` and `pCodes` are
/// optional arrays. Malformed JSON or wrong field types return
/// `Error::Protocol` with the entry index in the message.
pub fn parse_bimmercode_json(input: &str) -> Result<BimmerCodeDataset> {
    parse_bimmercode_json_with_source(input, "")
}

/// Like [`parse_bimmercode_json`], tagging each entry with a source label.
pub fn parse_bimmercode_json_with_source(
    input: &str,
    source: &str,
) -> Result<BimmerCodeDataset> {
    let root = parse_json_fast(input)?;

    let codes = root
        .get("codes")
        .and_then(Json::as_array)
        .ok_or_else(|| {
            Error::Protocol("bimmercode: expected root object with `codes` array".into())
        })?;
    let mut entries = Vec::with_capacity(codes.len());
    for (index, item) in codes.iter().enumerate() {
        let ctx = format!("bimmercode codes[{index}]");
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!("{ctx}: expected object")));
        }
        let code = req_str(item, "code", &ctx)?;
        if normalize_bimmer_code(&code).is_empty() {
            return Err(Error::Protocol(format!("{ctx}: empty `code`")));
        }
        let title = parse_localized_text(item, "title", &ctx)?;
        let description = parse_localized_text(item, "description", &ctx)?;
        let solutions = parse_localized_solutions(item, &ctx)?;
        let applicable_models = req_string_array(item, "applicableModels", &ctx)?;
        let engine_codes = opt_string_array(item, "engineCodes", &ctx)?;
        let category = req_str(item, "category", &ctx)?;
        let severity = req_str(item, "severity", &ctx)?;
        let software = opt_string_array(item, "software", &ctx)?;
        let p_codes = opt_string_array(item, "pCodes", &ctx)?;
        entries.push(BimmerCodeEntry {
            code,
            title,
            description,
            solutions,
            applicable_models,
            engine_codes,
            category,
            severity,
            software,
            p_codes,
            source: source.to_string(),
        });
    }
    Ok(BimmerCodeDataset { entries })
}

/// Load a single BimmerCode JSON file and tag entries with its file name.
pub fn load_bimmercode_file(path: &str) -> Result<BimmerCodeDataset> {
    let path = Path::new(path);
    let text = read_text(path)?;
    let label = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    parse_bimmercode_json_with_source(&text, &label)
        .map_err(|err| Error::Protocol(format!("{}: {err}", path.display())))
}

/// Load the BimmerCode data directory (`codes.json` then `data.json`).
///
/// Either file may be absent, but at least one must exist. Entries from
/// `codes.json` come first so singular lookup prefers them on duplicate
/// P/OBD codes.
pub fn load_bimmercode_dir(dir: &str) -> Result<BimmerCodeDataset> {
    let dir = Path::new(dir);
    let mut entries = Vec::new();
    let mut loaded_any = false;
    for name in ["codes.json", "data.json"] {
        let path = dir.join(name);
        if !path.is_file() {
            continue;
        }
        let dataset = load_bimmercode_file(&path.to_string_lossy())?;
        entries.extend(dataset.entries);
        loaded_any = true;
    }
    if !loaded_any {
        return Err(Error::Io(format!(
            "{}: no codes.json or data.json found",
            dir.display()
        )));
    }
    Ok(BimmerCodeDataset { entries })
}

fn bimmer_entry_contains(entry: &BimmerCodeEntry, needle_lower: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(needle_lower);
    contains(&entry.code)
        || contains(&entry.title.en)
        || contains(&entry.title.ru)
        || contains(&entry.title.ka)
        || contains(&entry.description.en)
        || contains(&entry.description.ru)
        || contains(&entry.description.ka)
        || contains(&entry.category)
        || contains(&entry.severity)
        || entry
            .solutions
            .en
            .iter()
            .chain(entry.solutions.ru.iter())
            .chain(entry.solutions.ka.iter())
            .any(|solution| contains(solution))
        || entry
            .applicable_models
            .iter()
            .chain(entry.engine_codes.iter())
            .chain(entry.software.iter())
            .chain(entry.p_codes.iter())
            .any(|value| contains(value))
}

/// Look up one exact code (case-insensitive, optional `0x` prefix). Returns
/// the first record in dataset order.
pub fn lookup_bimmercode<'a>(
    dataset: &'a BimmerCodeDataset,
    code: &str,
) -> Option<&'a BimmerCodeEntry> {
    let target = normalize_bimmer_code(code);
    if target.is_empty() {
        return None;
    }
    dataset
        .entries
        .iter()
        .find(|entry| normalize_bimmer_code(&entry.code) == target)
}

/// Return every record matching an exact code (duplicates across files).
pub fn lookup_bimmercode_all<'a>(
    dataset: &'a BimmerCodeDataset,
    code: &str,
) -> Vec<&'a BimmerCodeEntry> {
    let target = normalize_bimmer_code(code);
    if target.is_empty() {
        return Vec::new();
    }
    dataset
        .entries
        .iter()
        .filter(|entry| normalize_bimmer_code(&entry.code) == target)
        .collect()
}

/// Case-insensitive search over code, localized titles/descriptions,
/// solutions and metadata. Deterministic ranking: exact code, code prefix,
/// code substring, title substring, other field substring; ties by code,
/// source label and original order.
pub fn search_bimmercode<'a>(
    dataset: &'a BimmerCodeDataset,
    query: &str,
    limit: usize,
) -> Vec<&'a BimmerCodeEntry> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut hits: Vec<(u8, &BimmerCodeEntry, usize)> = Vec::new();
    for (index, entry) in dataset.entries.iter().enumerate() {
        let code = normalize_bimmer_code(&entry.code).to_lowercase();
        let rank = if code == needle {
            Some(0)
        } else if code.starts_with(&needle) {
            Some(1)
        } else if code.contains(&needle) {
            Some(2)
        } else if [&entry.title.en, &entry.title.ru, &entry.title.ka]
            .iter()
            .any(|title| title.to_lowercase().contains(&needle))
        {
            Some(3)
        } else if bimmer_entry_contains(entry, &needle) {
            Some(4)
        } else {
            None
        };
        if let Some(rank) = rank {
            hits.push((rank, entry, index));
        }
    }
    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.code.cmp(&b.1.code))
            .then_with(|| a.1.source.cmp(&b.1.source))
            .then_with(|| a.2.cmp(&b.2))
    });
    hits.into_iter().take(limit).map(|(_, entry, _)| entry).collect()
}

// ---------------------------------------------------------------------------
// BMW engine PID CSV tables
// ---------------------------------------------------------------------------

/// One row of a BMW PID table (`PID,Description,Units,Data Type,Multiply,
/// Divide,Add`).
#[derive(Clone, Debug, PartialEq)]
pub struct BmwPidRow {
    pub pid: u16,
    pub pid_hex: String,
    pub description: String,
    pub units: String,
    pub data_type: String,
    pub multiply: f64,
    pub divide: f64,
    pub add: f64,
}

impl BmwPidRow {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("pid".into(), Json::Number(self.pid as f64)),
            ("pid_hex".into(), Json::String(self.pid_hex.clone())),
            ("description".into(), Json::String(self.description.clone())),
            ("units".into(), Json::String(self.units.clone())),
            ("data_type".into(), Json::String(self.data_type.clone())),
            ("multiply".into(), Json::Number(self.multiply)),
            ("divide".into(), Json::Number(self.divide)),
            ("add".into(), Json::Number(self.add)),
        ])
    }

    /// Apply the CSV scaling formula: `raw * multiply / divide + add`.
    pub fn apply_raw(&self, raw: f64) -> Result<f64> {
        if self.divide == 0.0 {
            return Err(Error::Protocol(format!(
                "bmw pid {}: divide is zero",
                self.pid_hex
            )));
        }
        let value = raw * self.multiply / self.divide + self.add;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(Error::Protocol(format!(
                "bmw pid {}: non-finite scaled value",
                self.pid_hex
            )))
        }
    }
}

/// One engine's parsed PID table.
#[derive(Clone, Debug, PartialEq)]
pub struct BmwPidTable {
    pub engine: String,
    pub rows: Vec<BmwPidRow>,
}

impl BmwPidTable {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("engine".into(), Json::String(self.engine.clone())),
            ("rows".into(), Json::Number(self.rows.len() as f64)),
        ])
    }
}

/// All parsed BMW PID tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BmwPidDataset {
    pub tables: Vec<BmwPidTable>,
}

impl BmwPidDataset {
    pub fn total_rows(&self) -> usize {
        self.tables.iter().map(|table| table.rows.len()).sum()
    }

    pub fn summary_json(&self) -> Json {
        let mut by_engine: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_data_type: BTreeMap<String, usize> = BTreeMap::new();
        for table in &self.tables {
            *by_engine.entry(table.engine.clone()).or_insert(0) += table.rows.len();
            for row in &table.rows {
                *by_data_type.entry(row.data_type.clone()).or_insert(0) += 1;
            }
        }
        Json::Object(vec![
            (
                "engines".into(),
                Json::Number(self.tables.len() as f64),
            ),
            ("rows".into(), Json::Number(self.total_rows() as f64)),
            ("by_engine".into(), count_map_json(&by_engine)),
            ("by_data_type".into(), count_map_json(&by_data_type)),
        ])
    }

    pub fn lookup_json(&self, engine: &str, pid: u16) -> Json {
        match lookup_bmw_pid(self, engine, pid) {
            Some((table, row)) => pid_json(&table.engine, row),
            None => Json::Null,
        }
    }

    pub fn search_json(&self, query: &str, engine: Option<&str>, limit: usize) -> Json {
        Json::Array(
            search_bmw_pids(self, query, engine, limit)
                .into_iter()
                .map(|(table, row)| pid_json(&table.engine, row))
                .collect(),
        )
    }
}

fn pid_json(engine: &str, row: &BmwPidRow) -> Json {
    let mut fields = vec![("engine".to_string(), Json::String(engine.to_string()))];
    if let Json::Object(entries) = row.to_json() {
        fields.extend(entries);
    }
    Json::Object(fields)
}

/// Parse a hex PID token such as `0x4002` or `4002` into a `u16`.
pub fn parse_bmw_pid_hex(raw: &str) -> Result<u16> {
    let value = parse_hex_u32(raw).map_err(Error::Protocol)?;
    u16::try_from(value).map_err(|_| Error::Protocol(format!("bmw pid out of range: `{raw}`")))
}

fn parse_pid_number(raw: &str, field: &str, line_no: usize, engine: &str) -> Result<f64> {
    let value: f64 = raw.trim().parse().map_err(|_| {
        Error::Protocol(format!(
            "bmw pid {engine} line {line_no}: invalid {field} `{raw}`"
        ))
    })?;
    if !value.is_finite() {
        return Err(Error::Protocol(format!(
            "bmw pid {engine} line {line_no}: non-finite {field} `{raw}`"
        )));
    }
    Ok(value)
}

/// Parse one BMW PID CSV table. Expects the exact header
/// `PID,Description,Units,Data Type,Multiply,Divide,Add` and exactly seven
/// fields per data row. Blank lines are skipped.
pub fn parse_bmw_pid_csv(engine: &str, input: &str) -> Result<BmwPidTable> {
    let engine = engine.trim();
    if engine.is_empty() {
        return Err(Error::Protocol("bmw pid: empty engine name".into()));
    }
    let expected_header = [
        "pid",
        "description",
        "units",
        "data type",
        "multiply",
        "divide",
        "add",
    ];
    let mut header_seen = false;
    let mut rows = Vec::new();
    for (index, raw_line) in input.lines().enumerate() {
        let line_no = index + 1;
        let line = if index == 0 {
            raw_line.trim_start_matches('\u{feff}')
        } else {
            raw_line
        };
        if line.trim().is_empty() {
            continue;
        }
        let fields = split_csv_line(line).map_err(|err| {
            Error::Protocol(format!("bmw pid {engine} line {line_no}: {err}"))
        })?;
        if !header_seen {
            let normalized: Vec<String> = fields
                .iter()
                .map(|field| field.trim().to_ascii_lowercase())
                .collect();
            if normalized.len() != expected_header.len()
                || normalized
                    .iter()
                    .zip(expected_header.iter())
                    .any(|(a, b)| a != b)
            {
                return Err(Error::Protocol(format!(
                    "bmw pid {engine} line {line_no}: unexpected header `{line}`"
                )));
            }
            header_seen = true;
            continue;
        }
        if fields.len() != 7 {
            return Err(Error::Protocol(format!(
                "bmw pid {engine} line {line_no}: expected 7 columns, got {}",
                fields.len()
            )));
        }
        let pid = parse_bmw_pid_hex(&fields[0]).map_err(|err| {
            Error::Protocol(format!("bmw pid {engine} line {line_no}: {err}"))
        })?;
        let multiply = parse_pid_number(&fields[4], "multiply", line_no, engine)?;
        let divide = parse_pid_number(&fields[5], "divide", line_no, engine)?;
        let add = parse_pid_number(&fields[6], "add", line_no, engine)?;
        rows.push(BmwPidRow {
            pid,
            pid_hex: format!("0x{pid:04X}"),
            description: fields[1].clone(),
            units: fields[2].clone(),
            data_type: fields[3].clone(),
            multiply,
            divide,
            add,
        });
    }
    if !header_seen {
        return Err(Error::Protocol(format!(
            "bmw pid {engine}: empty CSV (missing header)"
        )));
    }
    Ok(BmwPidTable {
        engine: engine.to_string(),
        rows,
    })
}

/// Load one PID CSV file; the engine name is derived from the filename
/// (`b48_pid_data.csv` -> `B48`).
pub fn load_bmw_pid_csv_file(path: &str) -> Result<BmwPidTable> {
    let path = Path::new(path);
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| Error::Io(format!("{}: missing file name", path.display())))?;
    let lower = file_name.to_ascii_lowercase();
    let suffix = "_pid_data.csv";
    let engine = if lower.ends_with(suffix) {
        file_name[..file_name.len() - suffix.len()].to_ascii_uppercase()
    } else {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default()
    };
    let text = read_text(path)?;
    parse_bmw_pid_csv(&engine, &text)
        .map_err(|err| Error::Protocol(format!("{}: {err}", path.display())))
}

/// Load all `*_pid_data.csv` tables in a directory, sorted by file name.
pub fn load_bmw_pid_dir(dir: &str) -> Result<BmwPidDataset> {
    let dir_path = Path::new(dir);
    let read_dir = fs::read_dir(dir_path)
        .map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with("_pid_data.csv") {
            files.push((name, path));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.is_empty() {
        return Err(Error::Io(format!(
            "{}: no *_pid_data.csv files found",
            dir_path.display()
        )));
    }
    let mut tables = Vec::with_capacity(files.len());
    for (_, path) in files {
        tables.push(load_bmw_pid_csv_file(&path.to_string_lossy())?);
    }
    Ok(BmwPidDataset { tables })
}

/// Look up one PID by numeric value for an engine (case-insensitive).
pub fn lookup_bmw_pid<'a>(
    dataset: &'a BmwPidDataset,
    engine: &str,
    pid: u16,
) -> Option<(&'a BmwPidTable, &'a BmwPidRow)> {
    let table = dataset
        .tables
        .iter()
        .find(|table| table.engine.eq_ignore_ascii_case(engine.trim()))?;
    let row = table.rows.iter().find(|row| row.pid == pid)?;
    Some((table, row))
}

/// Look up one PID by hex string (e.g. `0x4002`) for an engine.
pub fn lookup_bmw_pid_hex<'a>(
    dataset: &'a BmwPidDataset,
    engine: &str,
    pid_hex: &str,
) -> Option<(&'a BmwPidTable, &'a BmwPidRow)> {
    let pid = parse_bmw_pid_hex(pid_hex).ok()?;
    lookup_bmw_pid(dataset, engine, pid)
}

/// Case-insensitive search over PID hex, description, units and data type.
pub fn search_bmw_pids<'a>(
    dataset: &'a BmwPidDataset,
    query: &str,
    engine: Option<&str>,
    limit: usize,
) -> Vec<(&'a BmwPidTable, &'a BmwPidRow)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for table in &dataset.tables {
        if let Some(filter) = engine {
            if !table.engine.eq_ignore_ascii_case(filter.trim()) {
                continue;
            }
        }
        for row in &table.rows {
            let haystack = format!(
                "{} {} {} {}",
                row.pid_hex, row.description, row.units, row.data_type
            )
            .to_lowercase();
            if haystack.contains(&needle) {
                out.push((table, row));
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// MS42 / MS43 CAN wiki tables
// ---------------------------------------------------------------------------

/// Direction/role of an MS4x CAN message in the wiki table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsCanDirection {
    Read,
    Send,
    Passive,
}

impl MsCanDirection {
    pub fn as_str(self) -> &'static str {
        match self {
            MsCanDirection::Read => "read",
            MsCanDirection::Send => "send",
            MsCanDirection::Passive => "passive",
        }
    }
}

/// One `ARBID 0x...` entry from an MS42/MS43 wiki page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsCanMessage {
    pub message_box: Option<String>,
    pub arb_id: u32,
    pub arb_id_hex: String,
    pub name: String,
    pub description: String,
    pub direction: MsCanDirection,
}

impl MsCanMessage {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            (
                "message_box".into(),
                self.message_box
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            ("arb_id".into(), Json::Number(self.arb_id as f64)),
            ("arb_id_hex".into(), Json::String(self.arb_id_hex.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("description".into(), Json::String(self.description.clone())),
            (
                "direction".into(),
                Json::String(self.direction.as_str().to_string()),
            ),
        ])
    }
}

/// One `Byte N` block inside an MS4x frame definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsCanByteDef {
    pub index: u8,
    pub label: String,
    pub details: Vec<String>,
}

impl MsCanByteDef {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("index".into(), Json::Number(self.index as f64)),
            ("label".into(), Json::String(self.label.clone())),
            ("details".into(), string_array_json(&self.details)),
        ])
    }
}

/// One frame byte-layout section such as `DME1 0x316`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsCanFrameDef {
    pub name: String,
    pub arb_id: u32,
    pub arb_id_hex: String,
    pub refresh_rate: Option<String>,
    pub bytes: Vec<MsCanByteDef>,
}

impl MsCanFrameDef {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("arb_id".into(), Json::Number(self.arb_id as f64)),
            ("arb_id_hex".into(), Json::String(self.arb_id_hex.clone())),
            (
                "refresh_rate".into(),
                self.refresh_rate
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "bytes".into(),
                Json::Array(self.bytes.iter().map(MsCanByteDef::to_json).collect()),
            ),
        ])
    }
}

/// Parsed MS4x CAN wiki page (MS42 or MS43).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MsCanWiki {
    pub ecu: String,
    pub source: String,
    pub messages: Vec<MsCanMessage>,
    pub frame_defs: Vec<MsCanFrameDef>,
}

impl MsCanWiki {
    pub fn count_direction(&self, direction: MsCanDirection) -> usize {
        self.messages
            .iter()
            .filter(|message| message.direction == direction)
            .count()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("source".into(), Json::String(self.source.clone())),
            (
                "messages".into(),
                Json::Number(self.messages.len() as f64),
            ),
            (
                "read".into(),
                Json::Number(self.count_direction(MsCanDirection::Read) as f64),
            ),
            (
                "send".into(),
                Json::Number(self.count_direction(MsCanDirection::Send) as f64),
            ),
            (
                "passive".into(),
                Json::Number(self.count_direction(MsCanDirection::Passive) as f64),
            ),
            (
                "frames".into(),
                Json::Number(self.frame_defs.len() as f64),
            ),
            (
                "frame_ids".into(),
                Json::Array(
                    self.frame_defs
                        .iter()
                        .map(|frame| Json::String(frame.arb_id_hex.clone()))
                        .collect(),
                ),
            ),
        ])
    }

    pub fn lookup_messages(&self, id: u32) -> Vec<&MsCanMessage> {
        self.messages
            .iter()
            .filter(|message| message.arb_id == id)
            .collect()
    }

    pub fn lookup_frames(&self, id: u32) -> Vec<&MsCanFrameDef> {
        self.frame_defs
            .iter()
            .filter(|frame| frame.arb_id == id)
            .collect()
    }

    pub fn search_messages(&self, query: &str, limit: usize) -> Vec<&MsCanMessage> {
        search_ms_messages_in(self, query, limit)
    }
}

/// Combined MS42 + MS43 wiki dataset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ms4xCanDataset {
    pub tables: Vec<MsCanWiki>,
}

impl Ms4xCanDataset {
    pub fn summary_json(&self) -> Json {
        let messages: usize = self.tables.iter().map(|t| t.messages.len()).sum();
        let frames: usize = self.tables.iter().map(|t| t.frame_defs.len()).sum();
        let read: usize = self
            .tables
            .iter()
            .map(|t| t.count_direction(MsCanDirection::Read))
            .sum();
        let send: usize = self
            .tables
            .iter()
            .map(|t| t.count_direction(MsCanDirection::Send))
            .sum();
        let passive: usize = self
            .tables
            .iter()
            .map(|t| t.count_direction(MsCanDirection::Passive))
            .sum();
        Json::Object(vec![
            ("tables".into(), Json::Number(self.tables.len() as f64)),
            ("messages".into(), Json::Number(messages as f64)),
            ("read".into(), Json::Number(read as f64)),
            ("send".into(), Json::Number(send as f64)),
            ("passive".into(), Json::Number(passive as f64)),
            ("frames".into(), Json::Number(frames as f64)),
            (
                "table_list".into(),
                Json::Array(
                    self.tables
                        .iter()
                        .map(MsCanWiki::summary_json)
                        .collect(),
                ),
            ),
        ])
    }

    pub fn lookup_messages(&self, id: u32) -> Vec<(&MsCanWiki, &MsCanMessage)> {
        let mut out = Vec::new();
        for table in &self.tables {
            for message in table.lookup_messages(id) {
                out.push((table, message));
            }
        }
        out
    }

    pub fn lookup_frames(&self, id: u32) -> Vec<(&MsCanWiki, &MsCanFrameDef)> {
        let mut out = Vec::new();
        for table in &self.tables {
            for frame in table.lookup_frames(id) {
                out.push((table, frame));
            }
        }
        out
    }

    pub fn search_messages(&self, query: &str, limit: usize) -> Vec<(&MsCanWiki, &MsCanMessage)> {
        let mut out = Vec::new();
        if limit == 0 {
            return out;
        }
        for table in &self.tables {
            for message in table.search_messages(query, limit - out.len()) {
                out.push((table, message));
                if out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn lookup_messages_json(&self, id: u32) -> Json {
        Json::Array(
            self.lookup_messages(id)
                .into_iter()
                .map(|(table, message)| {
                    let mut fields = vec![
                        ("ecu".to_string(), Json::String(table.ecu.clone())),
                        ("source".to_string(), Json::String(table.source.clone())),
                    ];
                    if let Json::Object(entries) = message.to_json() {
                        fields.extend(entries);
                    }
                    Json::Object(fields)
                })
                .collect(),
        )
    }

    pub fn lookup_frames_json(&self, id: u32) -> Json {
        Json::Array(
            self.lookup_frames(id)
                .into_iter()
                .map(|(table, frame)| {
                    let mut fields = vec![
                        ("ecu".to_string(), Json::String(table.ecu.clone())),
                        ("source".to_string(), Json::String(table.source.clone())),
                    ];
                    if let Json::Object(entries) = frame.to_json() {
                        fields.extend(entries);
                    }
                    Json::Object(fields)
                })
                .collect(),
        )
    }

    pub fn search_messages_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search_messages(query, limit)
                .into_iter()
                .map(|(table, message)| {
                    let mut fields = vec![
                        ("ecu".to_string(), Json::String(table.ecu.clone())),
                        ("source".to_string(), Json::String(table.source.clone())),
                    ];
                    if let Json::Object(entries) = message.to_json() {
                        fields.extend(entries);
                    }
                    Json::Object(fields)
                })
                .collect(),
        )
    }
}

fn parse_ms_frame_heading(line: &str) -> Option<(String, u32)> {
    let trimmed = line.trim();
    let mut parts = trimmed.split_whitespace();
    let name = parts.next()?;
    let id_token = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let mut chars = name.chars();
    let first = chars.next()?;
    if !first.is_ascii_uppercase() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        return None;
    }
    if !(id_token.starts_with("0x") || id_token.starts_with("0X")) {
        return None;
    }
    let id = parse_hex_u32(id_token).ok()?;
    Some((name.to_string(), id))
}

/// Parse one MS4X wiki CAN page (`ms42_can_wiki.txt` / `ms43_can_wiki.txt`).
///
/// Extracts every `ARBID` entry with its message box, direction (read/send/
/// passive) and description, plus every frame heading (`DME1 0x316`, ...)
/// with refresh rate and byte-section labels/details. Fails with
/// `Error::Protocol` on a missing/unknown header, an `ARBID` line without
/// section context or malformed hex.
pub fn parse_ms_can_wiki(input: &str) -> Result<MsCanWiki> {
    let mut lines = input.lines();
    let header = loop {
        match lines.next() {
            Some(line) if line.trim().is_empty() => continue,
            Some(line) => break line,
            None => return Err(Error::Protocol("ms4x: empty input".into())),
        }
    };
    let header_trimmed = header.trim();
    let rest = header_trimmed.strip_prefix("Siemens ").ok_or_else(|| {
        Error::Protocol(format!(
            "ms4x: expected `Siemens MSxx CAN Bus` header, got `{header_trimmed}`"
        ))
    })?;
    let ecu = rest.split_whitespace().next().unwrap_or("").to_string();
    if ecu.is_empty() || !ecu.starts_with("MS") {
        return Err(Error::Protocol(format!(
            "ms4x: could not extract MS ECU name from `{header_trimmed}`"
        )));
    }

    let mut direction: Option<MsCanDirection> = None;
    let mut last_box: Option<String> = None;
    let mut saw_visualised = false;
    let mut messages = Vec::new();
    let mut frame_defs = Vec::new();
    let mut current_frame: Option<MsCanFrameDef> = None;

    for (offset, raw_line) in lines.enumerate() {
        let line_no = offset + 2;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("Retrieved from") {
            break;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("reads the following messages") {
            direction = Some(MsCanDirection::Read);
            last_box = None;
            continue;
        }
        if lower.contains("sends the following messages") {
            direction = Some(MsCanDirection::Send);
            last_box = None;
            continue;
        }
        if lower.contains("not used by the ecu") || lower.contains("present on the can bus") {
            direction = Some(MsCanDirection::Passive);
            last_box = None;
            continue;
        }
        if lower.contains("visualised in tuner pro") || lower.contains("visualized in tuner pro") {
            saw_visualised = true;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Messagebox ") {
            let label = rest.trim().trim_end_matches(':').trim();
            if !label.is_empty() {
                last_box = Some(label.to_string());
                continue;
            }
        }
        if let Some(rest) = trimmed.strip_prefix("ARBID ") {
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            if tokens.len() < 3 {
                return Err(Error::Protocol(format!(
                    "ms4x line {line_no}: malformed ARBID entry `{trimmed}`"
                )));
            }
            let arb_id = parse_hex_u32(tokens[0]).map_err(|err| {
                Error::Protocol(format!("ms4x line {line_no}: {err}"))
            })?;
            if arb_id > 0x1FFF_FFFF {
                return Err(Error::Protocol(format!(
                    "ms4x line {line_no}: CAN id out of range `{trimmed}`"
                )));
            }
            let dir = direction.ok_or_else(|| {
                Error::Protocol(format!(
                    "ms4x line {line_no}: ARBID before read/send/passive section"
                ))
            })?;
            let message_box = match dir {
                MsCanDirection::Read | MsCanDirection::Send => last_box.take(),
                MsCanDirection::Passive => None,
            };
            messages.push(MsCanMessage {
                message_box,
                arb_id,
                arb_id_hex: format!("0x{arb_id:03X}"),
                name: tokens[1].to_string(),
                description: tokens[2..].join(" "),
                direction: dir,
            });
            continue;
        }
        if saw_visualised {
            if let Some((name, arb_id)) = parse_ms_frame_heading(trimmed) {
                if let Some(frame) = current_frame.take() {
                    frame_defs.push(frame);
                }
                current_frame = Some(MsCanFrameDef {
                    name,
                    arb_id,
                    arb_id_hex: format!("0x{arb_id:03X}"),
                    refresh_rate: None,
                    bytes: Vec::new(),
                });
                continue;
            }
        }
        if let Some(frame) = current_frame.as_mut() {
            if let Some(rate) = trimmed.strip_prefix("Refresh Rate:") {
                frame.refresh_rate = Some(rate.trim().to_string());
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("Byte ") {
                let mut parts = rest.splitn(2, char::is_whitespace);
                let index_raw = parts.next().unwrap_or("");
                let after = parts.next().unwrap_or("").trim();
                let index: u8 = index_raw.parse().map_err(|_| {
                    Error::Protocol(format!(
                        "ms4x line {line_no}: invalid byte index in `{trimmed}`"
                    ))
                })?;
                if index > 7 {
                    return Err(Error::Protocol(format!(
                        "ms4x line {line_no}: byte index {index} out of range"
                    )));
                }
                let label = if let Some(label) = after.strip_prefix('-') {
                    label.trim().to_string()
                } else {
                    after.to_string()
                };
                frame.bytes.push(MsCanByteDef {
                    index,
                    label,
                    details: Vec::new(),
                });
                continue;
            }
            if trimmed.starts_with("- ") {
                if let Some(byte) = frame.bytes.last_mut() {
                    if byte.label.is_empty() {
                        byte.label = trimmed[2..].trim().to_string();
                    } else {
                        byte.details.push(trimmed.to_string());
                    }
                } else {
                    return Err(Error::Protocol(format!(
                        "ms4x line {line_no}: byte continuation before any Byte line"
                    )));
                }
                continue;
            }
            if let Some(byte) = frame.bytes.last_mut() {
                byte.details.push(trimmed.to_string());
            }
        }
    }
    if let Some(frame) = current_frame.take() {
        frame_defs.push(frame);
    }
    if messages.is_empty() {
        return Err(Error::Protocol(format!(
            "ms4x {ecu}: no ARBID entries found"
        )));
    }
    Ok(MsCanWiki {
        ecu,
        source: String::new(),
        messages,
        frame_defs,
    })
}

/// Load one MS4x wiki text file and tag it with its file name.
pub fn load_ms_can_wiki_file(path: &str) -> Result<MsCanWiki> {
    let path = Path::new(path);
    let text = read_text(path)?;
    let label = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut wiki = parse_ms_can_wiki(&text)
        .map_err(|err| Error::Protocol(format!("{}: {err}", path.display())))?;
    wiki.source = label;
    Ok(wiki)
}

/// Load `ms42_can_wiki.txt` and `ms43_can_wiki.txt` from a directory
/// (normally `data/bmw`), sorted by file name.
pub fn load_ms4x_can_dir(dir: &str) -> Result<Ms4xCanDataset> {
    let dir_path = Path::new(dir);
    let read_dir = fs::read_dir(dir_path)
        .map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if lower == "ms42_can_wiki.txt" || lower == "ms43_can_wiki.txt" {
            files.push((name, path));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.is_empty() {
        return Err(Error::Io(format!(
            "{}: no ms42/ms43 CAN wiki files found",
            dir_path.display()
        )));
    }
    let mut tables = Vec::with_capacity(files.len());
    for (_, path) in files {
        tables.push(load_ms_can_wiki_file(&path.to_string_lossy())?);
    }
    Ok(Ms4xCanDataset { tables })
}

fn search_ms_messages_in<'a>(
    wiki: &'a MsCanWiki,
    query: &str,
    limit: usize,
) -> Vec<&'a MsCanMessage> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let numeric_id = parse_hex_u32(needle.strip_prefix("0x").unwrap_or(&needle)).ok();
    wiki.messages
        .iter()
        .filter(|message| {
            numeric_id == Some(message.arb_id)
                || message.name.to_lowercase().contains(&needle)
                || message.description.to_lowercase().contains(&needle)
                || message.arb_id_hex.to_lowercase().contains(&needle)
                || message
                    .message_box
                    .as_deref()
                    .is_some_and(|box_label| box_label.to_lowercase().contains(&needle))
                || message.direction.as_str().contains(&needle)
        })
        .take(limit)
        .collect()
}

// ---------------------------------------------------------------------------
// Mercedes W203 Google Sheets CSV tabs
// ---------------------------------------------------------------------------

/// One W203 CSV spreadsheet tab, preserving all rows/cells verbatim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W203Tab {
    pub name: String,
    pub source: String,
    pub rows: Vec<Vec<String>>,
}

impl W203Tab {
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn max_columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub fn non_empty_rows(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.iter().any(|cell| !cell.trim().is_empty()))
            .count()
    }

    pub fn non_empty_cells(&self) -> usize {
        self.rows
            .iter()
            .map(|row| {
                row.iter()
                    .filter(|cell| !cell.trim().is_empty())
                    .count()
            })
            .sum()
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("source".into(), Json::String(self.source.clone())),
            ("rows".into(), Json::Number(self.row_count() as f64)),
            (
                "non_empty_rows".into(),
                Json::Number(self.non_empty_rows() as f64),
            ),
            (
                "non_empty_cells".into(),
                Json::Number(self.non_empty_cells() as f64),
            ),
            (
                "max_columns".into(),
                Json::Number(self.max_columns() as f64),
            ),
        ])
    }

    pub fn lookup_cell(&self, row: usize, column: usize) -> Option<&str> {
        self.rows
            .get(row)
            .and_then(|cells| cells.get(column))
            .map(String::as_str)
    }
}

/// All loaded W203 CSV tabs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct W203Dataset {
    pub tabs: Vec<W203Tab>,
}

impl W203Dataset {
    pub fn total_rows(&self) -> usize {
        self.tabs.iter().map(W203Tab::row_count).sum()
    }

    pub fn total_non_empty_rows(&self) -> usize {
        self.tabs.iter().map(W203Tab::non_empty_rows).sum()
    }

    pub fn total_non_empty_cells(&self) -> usize {
        self.tabs.iter().map(W203Tab::non_empty_cells).sum()
    }

    pub fn tab(&self, name: &str) -> Option<&W203Tab> {
        self.tabs
            .iter()
            .find(|tab| tab.name.eq_ignore_ascii_case(name.trim()))
    }

    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("tabs".into(), Json::Number(self.tabs.len() as f64)),
            ("rows".into(), Json::Number(self.total_rows() as f64)),
            (
                "non_empty_rows".into(),
                Json::Number(self.total_non_empty_rows() as f64),
            ),
            (
                "non_empty_cells".into(),
                Json::Number(self.total_non_empty_cells() as f64),
            ),
            (
                "tab_list".into(),
                Json::Array(self.tabs.iter().map(W203Tab::summary_json).collect()),
            ),
        ])
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            search_w203(self, query, limit)
                .into_iter()
                .map(|hit| {
                    Json::Object(vec![
                        ("tab".into(), Json::String(hit.tab)),
                        ("row".into(), Json::Number(hit.row as f64)),
                        ("column".into(), Json::Number(hit.column as f64)),
                        ("value".into(), Json::String(hit.value)),
                    ])
                })
                .collect(),
        )
    }
}

/// One cell search hit inside a W203 tab (0-based row/column indices).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W203CellMatch {
    pub tab: String,
    pub row: usize,
    pub column: usize,
    pub value: String,
}

fn parse_csv_records(input: &str) -> Result<Vec<Vec<String>>> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut just_closed_quote = false;
    let mut field_started = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                    just_closed_quote = true;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        if just_closed_quote && !matches!(ch, ',' | '\r' | '\n') {
            return Err(Error::Protocol(
                "w203 csv: unexpected character after closing quote".into(),
            ));
        }
        match ch {
            '"' => {
                if field.is_empty() && !field_started {
                    in_quotes = true;
                    field_started = true;
                } else {
                    return Err(Error::Protocol(
                        "w203 csv: unexpected quote inside unquoted field".into(),
                    ));
                }
            }
            ',' => {
                just_closed_quote = false;
                row.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                just_closed_quote = false;
                row.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut row));
                field_started = false;
            }
            '\n' => {
                just_closed_quote = false;
                row.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut row));
                field_started = false;
            }
            other => {
                field.push(other);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err(Error::Protocol(
            "w203 csv: unterminated quoted field".into(),
        ));
    }
    if field_started || !field.is_empty() || !row.is_empty() {
        row.push(field);
        records.push(row);
    }
    Ok(records)
}

/// Parse one W203 CSV document into a tab. Supports CRLF/LF, quoted fields,
/// doubled quotes and embedded newlines. Fails with `Error::Protocol` on an
/// empty input, unterminated quote or stray quote in an unquoted field.
pub fn parse_w203_csv(tab_name: &str, input: &str) -> Result<W203Tab> {
    let name = tab_name.trim();
    if name.is_empty() {
        return Err(Error::Protocol("w203 csv: empty tab name".into()));
    }
    if input.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "w203 csv {name}: empty input"
        )));
    }
    let rows = parse_csv_records(input)
        .map_err(|err| Error::Protocol(format!("w203 csv {name}: {err}")))?;
    if rows.is_empty() {
        return Err(Error::Protocol(format!(
            "w203 csv {name}: no CSV rows parsed"
        )));
    }
    Ok(W203Tab {
        name: name.to_string(),
        source: name.to_string(),
        rows,
    })
}

fn w203_tab_name_from_file(file_name: &str) -> String {
    let stem = file_name
        .strip_suffix(".csv")
        .or_else(|| file_name.strip_suffix(".CSV"))
        .unwrap_or(file_name);
    stem.strip_prefix("mercedes_w203_can__")
        .unwrap_or(stem)
        .to_string()
}

/// Load one W203 CSV file, deriving its tab name from the filename.
pub fn load_w203_csv_file(path: &str) -> Result<W203Tab> {
    let path = Path::new(path);
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| Error::Io(format!("{}: missing file name", path.display())))?;
    let tab_name = w203_tab_name_from_file(&file_name);
    let text = read_text(path)?;
    let mut tab = parse_w203_csv(&tab_name, &text)
        .map_err(|err| Error::Protocol(format!("{}: {err}", path.display())))?;
    tab.source = file_name;
    Ok(tab)
}

/// Load the seven `mercedes_w203_can__*.csv` tabs from a directory, sorted
/// by file name. The unprefixed base sheet and non-`__` files are ignored.
pub fn load_w203_csv_dir(dir: &str) -> Result<W203Dataset> {
    let dir_path = Path::new(dir);
    let read_dir = fs::read_dir(dir_path)
        .map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("mercedes_w203_can__")
            && (name.ends_with(".csv") || name.ends_with(".CSV"))
        {
            files.push((name, path));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.is_empty() {
        return Err(Error::Io(format!(
            "{}: no mercedes_w203_can__*.csv files found",
            dir_path.display()
        )));
    }
    let mut tabs = Vec::with_capacity(files.len());
    for (_, path) in files {
        tabs.push(load_w203_csv_file(&path.to_string_lossy())?);
    }
    Ok(W203Dataset { tabs })
}

/// Case-insensitive substring search across all W203 CSV cells. Results are
/// ordered by tab order, row, then column (all deterministic).
pub fn search_w203(dataset: &W203Dataset, query: &str, limit: usize) -> Vec<W203CellMatch> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for tab in &dataset.tabs {
        for (row_index, row) in tab.rows.iter().enumerate() {
            for (column_index, cell) in row.iter().enumerate() {
                if cell.to_lowercase().contains(&needle) {
                    out.push(W203CellMatch {
                        tab: tab.name.clone(),
                        row: row_index,
                        column: column_index,
                        value: cell.clone(),
                    });
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Mercedes W203 C++/Arduino CAN identifier extraction
// ---------------------------------------------------------------------------

/// One CAN identifier literal extracted from W203 C++/Arduino source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W203CanbusId {
    /// Path relative to the `w203-canbus` directory (or caller's label).
    pub source: String,
    /// 1-based source line number.
    pub line: usize,
    pub id: u32,
    pub id_hex: String,
    /// `"define"`, `"comparison"` or `"assignment"`.
    pub kind: String,
    /// Macro name or matched `can_id` expression.
    pub label: String,
    /// Trimmed source line as stored.
    pub text: String,
}

impl W203CanbusId {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("source".into(), Json::String(self.source.clone())),
            ("line".into(), Json::Number(self.line as f64)),
            ("id".into(), Json::Number(self.id as f64)),
            ("id_hex".into(), Json::String(self.id_hex.clone())),
            ("kind".into(), Json::String(self.kind.clone())),
            ("label".into(), Json::String(self.label.clone())),
            ("text".into(), Json::String(self.text.clone())),
        ])
    }
}

/// Extracted W203 source identifiers with deterministic summary/search JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct W203CanbusCatalog {
    pub entries: Vec<W203CanbusId>,
}

impl W203CanbusCatalog {
    pub fn unique_ids(&self) -> Vec<u32> {
        let ids: BTreeSet<u32> = self.entries.iter().map(|entry| entry.id).collect();
        ids.into_iter().collect()
    }

    pub fn summary_json(&self) -> Json {
        let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
        let mut sources: BTreeSet<String> = BTreeSet::new();
        for entry in &self.entries {
            *by_kind.entry(entry.kind.clone()).or_insert(0) += 1;
            sources.insert(entry.source.clone());
        }
        Json::Object(vec![
            ("entries".into(), Json::Number(self.entries.len() as f64)),
            (
                "unique_ids".into(),
                Json::Number(self.unique_ids().len() as f64),
            ),
            ("sources".into(), Json::Number(sources.len() as f64)),
            ("by_kind".into(), count_map_json(&by_kind)),
            (
                "id_list".into(),
                Json::Array(
                    self.unique_ids()
                        .into_iter()
                        .map(|id| Json::String(format!("0x{id:03X}")))
                        .collect(),
                ),
            ),
        ])
    }

    pub fn lookup_id(&self, id: u32) -> Vec<&W203CanbusId> {
        self.entries.iter().filter(|entry| entry.id == id).collect()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&W203CanbusId> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() || limit == 0 {
            return Vec::new();
        }
        let numeric = parse_hex_u32(needle.strip_prefix("0x").unwrap_or(&needle)).ok();
        self.entries
            .iter()
            .filter(|entry| {
                numeric == Some(entry.id)
                    || entry.id_hex.to_lowercase().contains(&needle)
                    || entry.label.to_lowercase().contains(&needle)
                    || entry.source.to_lowercase().contains(&needle)
                    || entry.text.to_lowercase().contains(&needle)
            })
            .take(limit)
            .collect()
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search(query, limit)
                .into_iter()
                .map(W203CanbusId::to_json)
                .collect(),
        )
    }
}

fn strip_c_comments_for_scan(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut in_block = false;
    while let Some(ch) = chars.next() {
        if in_block {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block = false;
            }
            continue;
        }
        if ch == '/' {
            match chars.peek() {
                Some('/') => break,
                Some('*') => {
                    chars.next();
                    in_block = true;
                    continue;
                }
                _ => {}
            }
        }
        out.push(ch);
    }
    out
}

fn parse_prefixed_hex_token(token: &str) -> Option<u32> {
    let lower = token.trim();
    let hex = lower
        .strip_prefix("0x")
        .or_else(|| lower.strip_prefix("0X"))?;
    let digits: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if digits.is_empty() {
        return None;
    }
    u32::from_str_radix(&digits, 16).ok()
}

/// Extract grounded CAN identifiers from one W203 C++/Arduino source file.
///
/// Only literal patterns are emitted: `#define <NAME> 0x...` where the macro
/// name contains `ID` (masks/flags excluded) and `can_id == 0x...` /
/// `can_id = 0x...` expressions after stripping comments. Standard 11-bit
/// CAN ids (`<= 0x7FF`) are kept; zero-valued assignments used as buffer
/// initialization are skipped.
pub fn parse_w203_canbus_source(source: &str, input: &str) -> Vec<W203CanbusId> {
    let mut out = Vec::new();
    for (index, raw_line) in input.lines().enumerate() {
        let line_no = index + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#define") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                let upper_name = name.to_ascii_uppercase();
                if upper_name.contains("ID")
                    && !upper_name.contains("MASK")
                    && !upper_name.contains("FLAG")
                {
                    if let Some(id) = parse_prefixed_hex_token(value) {
                        if id <= 0x7FF {
                            out.push(W203CanbusId {
                                source: source.to_string(),
                                line: line_no,
                                id,
                                id_hex: format!("0x{id:04X}"),
                                kind: "define".to_string(),
                                label: name.to_string(),
                                text: trimmed.to_string(),
                            });
                        }
                    }
                }
            }
            continue;
        }
        let scanned = strip_c_comments_for_scan(trimmed);
        let bytes = scanned.as_bytes();
        let mut search_from = 0usize;
        while let Some(found) = scanned[search_from..].find("can_id") {
            let start = search_from + found;
            let end = start + "can_id".len();
            let boundary_ok = |boundary: Option<u8>| match boundary {
                Some(byte) => !(byte.is_ascii_alphanumeric() || byte == b'_'),
                None => true,
            };
            if !boundary_ok(if start > 0 { Some(bytes[start - 1]) } else { None })
                || !boundary_ok(bytes.get(end).copied())
            {
                search_from = end;
                continue;
            }
            let mut rest = scanned[end..].trim_start();
            let (kind, operator) = if let Some(after) = rest.strip_prefix("==") {
                ("comparison", after)
            } else if let Some(after) = rest.strip_prefix("!=") {
                let _ = after;
                search_from = end;
                continue;
            } else if let Some(after) = rest.strip_prefix('=') {
                ("assignment", after)
            } else {
                search_from = end;
                continue;
            };
            rest = operator.trim_start();
            if rest.starts_with("0x") || rest.starts_with("0X") {
                if let Some(id) = parse_prefixed_hex_token(rest) {
                    if id <= 0x7FF && !(kind == "assignment" && id == 0) {
                        let label = if kind == "comparison" {
                            format!("can_id == {}", &rest[..2 + id_hex_len(rest)])
                        } else {
                            format!("can_id = {}", &rest[..2 + id_hex_len(rest)])
                        };
                        out.push(W203CanbusId {
                            source: source.to_string(),
                            line: line_no,
                            id,
                            id_hex: format!("0x{id:04X}"),
                            kind: kind.to_string(),
                            label,
                            text: trimmed.to_string(),
                        });
                    }
                }
            }
            search_from = end;
        }
    }
    out
}

fn id_hex_len(rest: &str) -> usize {
    rest.chars()
        .skip(2)
        .take_while(|c| c.is_ascii_hexdigit())
        .count()
}

fn collect_w203_source_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == ".github" {
            continue;
        }
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        if file_type.is_dir() {
            collect_w203_source_files(&path, out)?;
        } else if file_type.is_file() {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".h") || lower.ends_with(".cpp") || lower.ends_with(".ino") {
                out.push(path);
            }
        }
    }
    Ok(())
}

/// Recursively load CAN identifiers from the `w203-canbus` source tree.
/// Skips `.git`/`.github` and all non-source artifacts (including `.zip`).
pub fn load_w203_canbus_dir(dir: &str) -> Result<W203CanbusCatalog> {
    let root = Path::new(dir);
    let mut paths = Vec::new();
    collect_w203_source_files(root, &mut paths)?;
    paths.sort();
    if paths.is_empty() {
        return Err(Error::Io(format!(
            "{}: no .h/.cpp/.ino source files found",
            root.display()
        )));
    }
    let mut entries = Vec::new();
    for path in paths {
        let text = fs::read(&path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        entries.extend(parse_w203_canbus_source(&rel, &text));
    }
    entries.sort_by(|a, b| {
        a.source
            .cmp(&b.source)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.id.cmp(&b.id))
    });
    if entries.is_empty() {
        return Err(Error::Protocol(format!(
            "{}: no CAN identifiers found in W203 sources",
            root.display()
        )));
    }
    Ok(W203CanbusCatalog { entries })
}

// ---------------------------------------------------------------------------
// Mercedes W204 MBUX-Port bus text logs
// ---------------------------------------------------------------------------

/// One `RAW: <value> - <text>` enumeration entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W204RawValue {
    pub value: String,
    pub numeric: Option<u32>,
    pub text: String,
}

impl W204RawValue {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("value".into(), Json::String(self.value.clone())),
            (
                "numeric".into(),
                self.numeric
                    .map(|value| Json::Number(value as f64))
                    .unwrap_or(Json::Null),
            ),
            ("text".into(), Json::String(self.text.clone())),
        ])
    }
}

/// One `E:`/`B:`/`I:` signal inside a W204 frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W204Signal {
    pub kind: char,
    pub name: String,
    pub offset: u32,
    pub len: u32,
    pub description: String,
    pub raw_values: Vec<W204RawValue>,
}

impl W204Signal {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("kind".into(), Json::String(self.kind.to_string())),
            ("name".into(), Json::String(self.name.clone())),
            ("offset".into(), Json::Number(self.offset as f64)),
            ("len".into(), Json::Number(self.len as f64)),
            ("description".into(), Json::String(self.description.clone())),
            (
                "raw_values".into(),
                Json::Array(self.raw_values.iter().map(W204RawValue::to_json).collect()),
            ),
        ])
    }
}

/// One `FRAME <name> (0x<hex>)` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W204Frame {
    pub ecu: String,
    pub name: String,
    pub id: u32,
    pub id_hex: String,
    pub signals: Vec<W204Signal>,
}

impl W204Frame {
    pub fn raw_value_count(&self) -> usize {
        self.signals.iter().map(|signal| signal.raw_values.len()).sum()
    }

    pub fn to_json_with_bus(&self, bus: &str) -> Json {
        Json::Object(vec![
            ("bus".into(), Json::String(bus.to_string())),
            ("ecu".into(), Json::String(self.ecu.clone())),
            ("name".into(), Json::String(self.name.clone())),
            ("id".into(), Json::Number(self.id as f64)),
            ("id_hex".into(), Json::String(self.id_hex.clone())),
            (
                "signals".into(),
                Json::Array(self.signals.iter().map(W204Signal::to_json).collect()),
            ),
        ])
    }
}

/// A recoverable malformed/ignored line reported by the lenient W204 parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W204Issue {
    pub line: usize,
    pub text: String,
    pub reason: String,
}

impl W204Issue {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("line".into(), Json::Number(self.line as f64)),
            ("text".into(), Json::String(self.text.clone())),
            ("reason".into(), Json::String(self.reason.clone())),
        ])
    }
}

/// One parsed W204 bus log file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct W204Bus {
    pub name: String,
    pub source: String,
    pub ecus: Vec<String>,
    pub frames: Vec<W204Frame>,
    pub issues: Vec<W204Issue>,
}

impl W204Bus {
    pub fn signal_count(&self) -> usize {
        self.frames.iter().map(|frame| frame.signals.len()).sum()
    }

    pub fn raw_value_count(&self) -> usize {
        self.frames.iter().map(W204Frame::raw_value_count).sum()
    }

    pub fn signal_kind_counts(&self) -> BTreeMap<char, usize> {
        let mut counts = BTreeMap::new();
        for frame in &self.frames {
            for signal in &frame.signals {
                *counts.entry(signal.kind).or_insert(0) += 1;
            }
        }
        counts
    }

    pub fn summary_json(&self) -> Json {
        let by_kind: BTreeMap<String, usize> = self
            .signal_kind_counts()
            .into_iter()
            .map(|(kind, count)| (kind.to_string(), count))
            .collect();
        Json::Object(vec![
            ("name".into(), Json::String(self.name.clone())),
            ("source".into(), Json::String(self.source.clone())),
            ("ecus".into(), Json::Number(self.ecus.len() as f64)),
            ("frames".into(), Json::Number(self.frames.len() as f64)),
            (
                "signals".into(),
                Json::Number(self.signal_count() as f64),
            ),
            (
                "raw_values".into(),
                Json::Number(self.raw_value_count() as f64),
            ),
            ("issues".into(), Json::Number(self.issues.len() as f64)),
            ("by_kind".into(), count_map_json(&by_kind)),
        ])
    }

    pub fn lookup_frame(&self, id: u32) -> Vec<&W204Frame> {
        self.frames.iter().filter(|frame| frame.id == id).collect()
    }
}

/// All parsed W204 bus logs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct W204Dataset {
    pub buses: Vec<W204Bus>,
}

impl W204Dataset {
    pub fn total_ecus(&self) -> usize {
        self.buses.iter().map(|bus| bus.ecus.len()).sum()
    }

    pub fn total_frames(&self) -> usize {
        self.buses.iter().map(|bus| bus.frames.len()).sum()
    }

    pub fn total_signals(&self) -> usize {
        self.buses.iter().map(W204Bus::signal_count).sum()
    }

    pub fn total_raw_values(&self) -> usize {
        self.buses.iter().map(W204Bus::raw_value_count).sum()
    }

    pub fn total_issues(&self) -> usize {
        self.buses.iter().map(|bus| bus.issues.len()).sum()
    }

    pub fn summary_json(&self) -> Json {
        let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
        for bus in &self.buses {
            for (kind, count) in bus.signal_kind_counts() {
                *by_kind.entry(kind.to_string()).or_insert(0) += count;
            }
        }
        Json::Object(vec![
            ("buses".into(), Json::Number(self.buses.len() as f64)),
            ("ecus".into(), Json::Number(self.total_ecus() as f64)),
            ("frames".into(), Json::Number(self.total_frames() as f64)),
            ("signals".into(), Json::Number(self.total_signals() as f64)),
            (
                "raw_values".into(),
                Json::Number(self.total_raw_values() as f64),
            ),
            ("issues".into(), Json::Number(self.total_issues() as f64)),
            ("by_kind".into(), count_map_json(&by_kind)),
            (
                "bus_list".into(),
                Json::Array(
                    self.buses
                        .iter()
                        .map(W204Bus::summary_json)
                        .collect(),
                ),
            ),
        ])
    }

    pub fn lookup_json(&self, id: u32) -> Json {
        Json::Array(
            lookup_w204_frame(self, id)
                .into_iter()
                .map(|(bus, frame)| frame.to_json_with_bus(&bus.name))
                .collect(),
        )
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            search_w204_frames(self, query, limit)
                .into_iter()
                .map(|(bus, frame)| frame.to_json_with_bus(&bus.name))
                .collect(),
        )
    }

    pub fn bus(&self, name: &str) -> Option<&W204Bus> {
        self.buses
            .iter()
            .find(|bus| bus.name.eq_ignore_ascii_case(name.trim()))
    }
}

fn parse_w204_frame_line(trimmed: &str) -> std::result::Result<(String, u32), String> {
    let rest = trimmed
        .strip_prefix("FRAME ")
        .ok_or_else(|| "not a FRAME line".to_string())?
        .trim();
    let open = rest
        .rfind('(')
        .ok_or_else(|| "missing `(` in FRAME line".to_string())?;
    if !rest.ends_with(')') {
        return Err("missing `)` in FRAME line".into());
    }
    let name = rest[..open]
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{200B}' || c == '\u{FEFF}')
        .to_string();
    if name.is_empty() {
        return Err("empty FRAME name".into());
    }
    let id_part = rest[open + 1..rest.len() - 1].trim();
    let valid_hex = id_part
        .strip_prefix("0x")
        .or_else(|| id_part.strip_prefix("0X"))
        .map(|hex| !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or(false);
    if !valid_hex {
        return Err(format!("invalid frame id `{id_part}`"));
    }
    let id = parse_hex_u32(id_part)?;
    if id > 0x1FFF_FFFF {
        return Err(format!("frame id out of range `{id_part}`"));
    }
    Ok((name, id))
}

fn parse_w204_signal(trimmed: &str) -> std::result::Result<W204Signal, String> {
    let mut chars = trimmed.chars();
    let kind = chars
        .next()
        .ok_or_else(|| "empty signal line".to_string())?;
    if !kind.is_ascii_uppercase() {
        return Err(format!("invalid signal kind `{kind}`"));
    }
    if chars.next() != Some(':') {
        return Err("expected `:` after signal kind".into());
    }
    let rest = chars.as_str().trim_start();
    let (name_raw, after_offset) = rest
        .split_once(", OFFSET ")
        .ok_or_else(|| "missing `, OFFSET `".to_string())?;
    let name = name_raw.trim();
    if name.is_empty() {
        return Err("empty signal name".into());
    }
    let (offset_raw, after_len) = after_offset
        .split_once(" LEN ")
        .ok_or_else(|| "missing ` LEN `".to_string())?;
    let offset: u32 = offset_raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid offset `{offset_raw}`"))?;
    let (len_raw, description) = after_len
        .split_once(" - ")
        .ok_or_else(|| "missing ` - ` before description".to_string())?;
    let len: u32 = len_raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid length `{len_raw}`"))?;
    Ok(W204Signal {
        kind,
        name: name.to_string(),
        offset,
        len,
        description: description.trim().to_string(),
        raw_values: Vec::new(),
    })
}

fn parse_w204_raw(trimmed: &str) -> std::result::Result<W204RawValue, String> {
    let rest = trimmed
        .strip_prefix("RAW:")
        .ok_or_else(|| "not a RAW line".to_string())?
        .trim_start();
    let (value_raw, text) = rest
        .split_once(" - ")
        .ok_or_else(|| "missing ` - ` in RAW line".to_string())?;
    let value = value_raw.trim().to_string();
    if value.is_empty() {
        return Err("empty RAW value".into());
    }
    let numeric = value.parse::<u32>().ok();
    Ok(W204RawValue {
        value,
        numeric,
        text: text.trim().to_string(),
    })
}

fn push_w204_issue(
    bus: &mut W204Bus,
    strict: bool,
    line_no: usize,
    text: &str,
    reason: &str,
) -> Result<()> {
    if strict {
        return Err(Error::Protocol(format!(
            "w204 {} line {line_no}: {reason}",
            bus.name
        )));
    }
    bus.issues.push(W204Issue {
        line: line_no,
        text: text.to_string(),
        reason: reason.to_string(),
    });
    Ok(())
}

fn parse_w204_bus_impl(
    name: &str,
    source: &str,
    input: &str,
    strict: bool,
) -> Result<W204Bus> {
    if input.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "w204 {name}: empty bus document"
        )));
    }
    let mut bus = W204Bus {
        name: name.to_string(),
        source: source.to_string(),
        ecus: Vec::new(),
        frames: Vec::new(),
        issues: Vec::new(),
    };
    let mut current_ecu: Option<String> = None;
    let mut current_frame: Option<W204Frame> = None;
    let mut current_signal: Option<W204Signal> = None;

    for (index, raw_line) in input.lines().enumerate() {
        let line_no = index + 1;
        if raw_line.trim().is_empty() {
            continue;
        }
        let trimmed = raw_line.trim();
        let indent = raw_line
            .chars()
            .take_while(|c| *c == '\t' || *c == ' ')
            .count();
        if indent == 0 {
            if let (Some(frame), Some(signal)) =
                (current_frame.as_mut(), current_signal.take())
            {
                frame.signals.push(signal);
            }
            if let Some(frame) = current_frame.take() {
                bus.frames.push(frame);
            }
            let ecu = trimmed.to_string();
            bus.ecus.push(ecu.clone());
            current_ecu = Some(ecu);
            current_signal = None;
            continue;
        }
        if trimmed.starts_with("FRAME ") {
            if let (Some(frame), Some(signal)) =
                (current_frame.as_mut(), current_signal.take())
            {
                frame.signals.push(signal);
            }
            if let Some(frame) = current_frame.take() {
                bus.frames.push(frame);
            }
            current_frame = None;
            match parse_w204_frame_line(trimmed) {
                Ok((frame_name, id)) => {
                    let Some(ecu) = current_ecu.clone() else {
                        push_w204_issue(
                            &mut bus,
                            strict,
                            line_no,
                            raw_line,
                            "FRAME before any ECU header",
                        )?;
                        continue;
                    };
                    current_frame = Some(W204Frame {
                        ecu,
                        name: frame_name,
                        id,
                        id_hex: format!("0x{id:04X}"),
                        signals: Vec::new(),
                    });
                }
                Err(reason) => {
                    push_w204_issue(&mut bus, strict, line_no, raw_line, &reason)?;
                }
            }
            continue;
        }
        if trimmed.starts_with("RAW:") {
            match parse_w204_raw(trimmed) {
                Ok(raw) => {
                    if let Some(signal) = current_signal.as_mut() {
                        signal.raw_values.push(raw);
                    } else {
                        push_w204_issue(
                            &mut bus,
                            strict,
                            line_no,
                            raw_line,
                            "RAW value outside any signal",
                        )?;
                    }
                }
                Err(reason) => {
                    push_w204_issue(&mut bus, strict, line_no, raw_line, &reason)?;
                }
            }
            continue;
        }
        let bytes = trimmed.as_bytes();
        let is_signal = bytes.len() >= 2
            && bytes[0].is_ascii_uppercase()
            && bytes[1] == b':'
            && trimmed[1..].starts_with(|c: char| c != ' ');
        if is_signal {
            if let (Some(frame), Some(signal)) = (current_frame.as_mut(), current_signal.take())
            {
                frame.signals.push(signal);
            }
            if current_frame.is_none() {
                // Signal belonging to a skipped malformed frame: keep the
                // diagnostic honest rather than attaching it elsewhere.
                push_w204_issue(
                    &mut bus,
                    strict,
                    line_no,
                    raw_line,
                    "signal outside any FRAME (or after a malformed FRAME)",
                )?;
                continue;
            }
            match parse_w204_signal(trimmed) {
                Ok(signal) => current_signal = Some(signal),
                Err(reason) => {
                    push_w204_issue(&mut bus, strict, line_no, raw_line, &reason)?;
                }
            }
            continue;
        }
        push_w204_issue(
            &mut bus,
            strict,
            line_no,
            raw_line,
            "unrecognized W204 line",
        )?;
    }
    if let (Some(frame), Some(signal)) = (current_frame.as_mut(), current_signal.take()) {
        frame.signals.push(signal);
    }
    if let Some(frame) = current_frame.take() {
        bus.frames.push(frame);
    }
    if bus.frames.is_empty() {
        return Err(Error::Protocol(format!(
            "w204 {name}: no valid FRAME entries found"
        )));
    }
    Ok(bus)
}

/// Parse one W204 bus log leniently: malformed lines are recorded in
/// [`W204Bus::issues`] and skipped (the real `BODY_BUS.txt` contains one
/// invalid frame id and one orphan signal). Fails on empty input or when no
/// valid frames remain.
pub fn parse_w204_bus(name: &str, input: &str) -> Result<W204Bus> {
    parse_w204_bus_impl(name, name, input, false)
}

/// Strict W204 parser: any malformed/ignored line returns `Error::Protocol`
/// with its line number.
pub fn parse_w204_bus_strict(name: &str, input: &str) -> Result<W204Bus> {
    parse_w204_bus_impl(name, name, input, true)
}

/// Load one W204 bus text file (bus name from the filename without `.txt`).
pub fn load_w204_bus_file(path: &str) -> Result<W204Bus> {
    let path = Path::new(path);
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| Error::Io(format!("{}: missing file name", path.display())))?;
    let name = file_name
        .strip_suffix(".txt")
        .or_else(|| file_name.strip_suffix(".TXT"))
        .unwrap_or(&file_name)
        .to_string();
    let text = read_text(path)?;
    parse_w204_bus_impl(&name, &file_name, &text, false)
        .map_err(|err| Error::Protocol(format!("{}: {err}", path.display())))
}

/// Load all `.txt` bus logs from `data/mercedes/mbux-port/204` (sorted by
/// filename; the binary `204.zip` is ignored).
pub fn load_w204_dir(dir: &str) -> Result<W204Dataset> {
    let dir_path = Path::new(dir);
    let read_dir = fs::read_dir(dir_path)
        .map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in read_dir {
        let entry = entry.map_err(|e| Error::Io(format!("{}: {e}", dir_path.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".txt") || name.ends_with(".TXT") {
            files.push((name, path));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.is_empty() {
        return Err(Error::Io(format!(
            "{}: no W204 bus .txt files found",
            dir_path.display()
        )));
    }
    let mut buses = Vec::with_capacity(files.len());
    for (_, path) in files {
        buses.push(load_w204_bus_file(&path.to_string_lossy())?);
    }
    Ok(W204Dataset { buses })
}

/// Look up all frames with the given 11/29-bit CAN id across buses.
pub fn lookup_w204_frame<'a>(
    dataset: &'a W204Dataset,
    id: u32,
) -> Vec<(&'a W204Bus, &'a W204Frame)> {
    let mut out = Vec::new();
    for bus in &dataset.buses {
        for frame in bus.lookup_frame(id) {
            out.push((bus, frame));
        }
    }
    out
}

/// Case-insensitive frame search over bus/ECU/frame names, hex id and all
/// signal names/descriptions/raw enumerations. Deterministic bus/source
/// order.
pub fn search_w204_frames<'a>(
    dataset: &'a W204Dataset,
    query: &str,
    limit: usize,
) -> Vec<(&'a W204Bus, &'a W204Frame)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() || limit == 0 {
        return Vec::new();
    }
    let matches = |frame: &W204Frame, bus: &W204Bus| {
        bus.name.to_lowercase().contains(&needle)
            || frame.ecu.to_lowercase().contains(&needle)
            || frame.name.to_lowercase().contains(&needle)
            || frame.id_hex.to_lowercase().contains(&needle)
            || frame.signals.iter().any(|signal| {
                signal.name.to_lowercase().contains(&needle)
                    || signal.description.to_lowercase().contains(&needle)
                    || signal.raw_values.iter().any(|raw| {
                        raw.value.to_lowercase().contains(&needle)
                            || raw.text.to_lowercase().contains(&needle)
                    })
            })
    };
    let mut out = Vec::new();
    for bus in &dataset.buses {
        for frame in &bus.frames {
            if matches(frame, bus) {
                out.push((bus, frame));
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    use std::sync::OnceLock;

    fn data_root() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for candidate in [
            manifest.join("../../data"),
            PathBuf::from("data"),
            PathBuf::from("../../../data"),
        ] {
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
        None
    }

    fn real_bimmer() -> Option<&'static BimmerCodeDataset> {
        let root = data_root()?;
        static CACHE: OnceLock<BimmerCodeDataset> = OnceLock::new();
        Some(CACHE.get_or_init(|| {
            let dir = root.join("bmw/gtsulaia-bimmercode/data");
            load_bimmercode_dir(&dir.to_string_lossy()).expect("load real BimmerCode data")
        }))
    }

    #[test]
    fn bimmercode_real_counts_lookup_search_and_summary() {
        let Some(dataset) = real_bimmer() else {
            return;
        };
        assert_eq!(dataset.entries.len(), 9_950);
        assert_eq!(dataset.unique_code_count(), 9_906);

        let summary = dataset.summary_json();
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(9_950));
        assert_eq!(summary.get("unique_codes").and_then(Json::as_u32), Some(9_906));
        assert_eq!(
            summary.get("duplicate_entries").and_then(Json::as_u32),
            Some(44)
        );
        assert_eq!(
            summary
                .get("sources")
                .and_then(|value| value.get("codes.json"))
                .and_then(Json::as_u32),
            Some(74)
        );
        assert_eq!(
            summary
                .get("sources")
                .and_then(|value| value.get("data.json"))
                .and_then(Json::as_u32),
            Some(9_876)
        );
        assert_eq!(
            summary
                .get("by_category")
                .and_then(|value| value.get("Engine"))
                .and_then(Json::as_u32),
            Some(85)
        );
        assert_eq!(
            summary
                .get("by_severity")
                .and_then(|value| value.get("Medium"))
                .and_then(Json::as_u32),
            Some(168)
        );
        assert_eq!(summary.get("models").and_then(Json::as_u32), Some(65));
        assert_eq!(
            summary.get("engine_codes").and_then(Json::as_u32),
            Some(34)
        );

        let bmw_code = lookup_bimmercode(dataset, "102613").expect("lookup 102613");
        assert_eq!(bmw_code.code, "102613");
        assert_eq!(bmw_code.source, "data.json");
        assert!(bmw_code
            .title
            .en
            .contains("Hot film air mass meter, signal: Short circuit to B+"));
        assert!(bmw_code
            .title
            .ru
            .contains("Датчик массового расхода воздуха"));
        assert!(bmw_code.title.ka.contains("ცხელი ფილმის"));
        assert_eq!(bmw_code.category, "Engine");
        assert_eq!(bmw_code.severity, "Medium");
        assert!(bmw_code.applicable_models.contains(&"G20".to_string()));
        assert!(bmw_code.engine_codes.contains(&"B48".to_string()));
        assert_eq!(bmw_code.solutions.en.len(), 4);
        assert_eq!(bmw_code.solutions.ru.len(), 4);
        assert_eq!(bmw_code.solutions.ka.len(), 4);
        // Optional 0x prefix and lowercase lookup are accepted.
        assert_eq!(
            lookup_bimmercode(dataset, "0x102613").map(|entry| entry.code.as_str()),
            Some("102613")
        );

        let p0100 = lookup_bimmercode(dataset, "P0100").expect("lookup P0100");
        assert_eq!(p0100.source, "codes.json");
        assert_eq!(
            p0100.title.en,
            "Mass Air Flow (MAF) Sensor Circuit Malfunction"
        );
        assert_eq!(
            p0100.title.ru,
            "Неисправность цепи датчика расхода воздуха"
        );
        assert!(p0100.title.ka.contains("მასის საჰაერო ნაკადის"));
        assert_eq!(p0100.software, vec!["INPA", "ISTA", "Carly"]);
        assert_eq!(lookup_bimmercode_all(dataset, "p0100").len(), 2);

        let hits = search_bimmercode(dataset, "P0100", 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].code, "P0100");
        assert_eq!(hits[0].source, "codes.json");

        let maf_hits = search_bimmercode(dataset, "MAF", 3);
        assert_eq!(maf_hits.len(), 3);
        assert!(maf_hits.iter().all(|entry| normalize_bimmer_code(&entry.code)
            .to_lowercase()
            .contains("maf")
            || bimmer_entry_contains(entry, "maf")));

        let ru_hits = search_bimmercode(dataset, "Турбо", 2);
        assert_eq!(ru_hits.len(), 2);
        assert!(search_bimmercode(dataset, "სენსორ", 1).len() == 1);
        assert!(search_bimmercode(dataset, "   ", 5).is_empty());
        assert!(search_bimmercode(dataset, "MAF", 0).is_empty());

        let summary_text = json::stringify(&summary);
        assert_eq!(summary_text, json::stringify(&dataset.summary_json()));
        assert!(json::parse(&summary_text).is_ok());
        let lookup_text = json::stringify(&dataset.lookup_json("P0100"));
        assert!(lookup_text.contains("\"code\":\"P0100\""));
        assert!(json::parse(&lookup_text).is_ok());
        let search_text = json::stringify(&dataset.search_json("102613", 1));
        assert!(search_text.contains("\"code\":\"102613\""));
        assert_eq!(search_text, json::stringify(&dataset.search_json("102613", 1)));
        assert!(json::parse(&search_text).is_ok());
        assert_eq!(dataset.lookup_json("no-such-code"), Json::Null);
    }

    #[test]
    fn bimmercode_malformed_inputs_return_errors() {
        assert!(parse_bimmercode_json("").is_err());
        assert!(parse_bimmercode_json("{not json").is_err());
        assert!(parse_bimmercode_json("[]").is_err());
        assert!(parse_bimmercode_json(r#"{"other":[]}"#).is_err());
        assert!(parse_bimmercode_json(r#"{"codes":[{"code":"P1"}]}"#).is_err());
        assert!(parse_bimmercode_json(
            r#"{"codes":[{"code":"P1","title":{"en":"a","ru":"b"},"description":{"en":"d","ru":"r","ka":"k"},"solutions":{"en":[],"ru":[],"ka":[]},"applicableModels":[],"category":"Engine","severity":"Low"}]}"#
        )
        .is_err());
        assert!(parse_bimmercode_json(
            r#"{"codes":[{"code":"P1","title":{"en":"a","ru":"b","ka":"c"},"description":{"en":"d","ru":"r","ka":"k"},"solutions":{"en":["x"],"ru":[],"ka":[]},"applicableModels":["E90"],"engineCodes":"N52","category":"Engine","severity":"Low"}]}"#
        )
        .is_err());
        let minimal = parse_bimmercode_json(
            r#"{"codes":[{"code":"P1","title":{"en":"a","ru":"b","ka":"c"},"description":{"en":"d","ru":"r","ka":"k"},"solutions":{"en":["x"],"ru":[],"ka":[]},"applicableModels":["E90"],"category":"Engine","severity":"Low"}]}"#,
        )
        .unwrap();
        assert_eq!(minimal.entries.len(), 1);
        assert!(minimal.entries[0].engine_codes.is_empty());
        assert_eq!(minimal.entries[0].solutions.en, vec!["x"]);
    }

    #[test]
    fn bmw_pid_real_counts_rows_lookup_and_summary() {
        let Some(root) = data_root() else {
            return;
        };
        let dir = root.join("bmw/bmw-pid-data");
        let dataset = load_bmw_pid_dir(&dir.to_string_lossy()).expect("load BMW PID dir");
        assert_eq!(dataset.tables.len(), 6);
        let engines: Vec<&str> = dataset
            .tables
            .iter()
            .map(|table| table.engine.as_str())
            .collect();
        assert_eq!(engines, vec!["B48", "B58", "N55", "N63", "S55", "S63"]);
        let counts: Vec<usize> = dataset
            .tables
            .iter()
            .map(|table| table.rows.len())
            .collect();
        assert_eq!(counts, vec![326, 543, 313, 247, 319, 248]);
        assert_eq!(dataset.total_rows(), 1_996);

        let (b48, first) = lookup_bmw_pid(&dataset, "b48", 0x4002).expect("B48 0x4002");
        assert_eq!(b48.engine, "B48");
        assert_eq!(first.pid_hex, "0x4002");
        assert_eq!(first.description, "Status switching states 1");
        assert_eq!(first.units, "Bit");
        assert_eq!(first.data_type, "BITFIELD");
        assert_eq!(first.multiply, 1.0);
        assert_eq!(first.divide, 1.0);
        assert_eq!(first.add, 0.0);

        let (_, b48_ambient) = lookup_bmw_pid_hex(&dataset, "B48", "0x4201").expect("0x4201");
        assert_eq!(b48_ambient.description, "Ambient pressure");
        assert_eq!(b48_ambient.units, "hPa");
        assert_eq!(b48_ambient.data_type, "unsigned int");
        assert_eq!(b48_ambient.apply_raw(256.0).unwrap(), 10.0);

        // Quoted comma in the B48 CSV is preserved as one description field.
        let (_, iat) =
            lookup_bmw_pid_hex(&dataset, "B48", "0x59D4").expect("B48 0x59D4");
        assert_eq!(
            iat.description,
            "Intake air temperature before throttle valve, measured"
        );
        assert_eq!(iat.data_type, "unsigned int");
        assert_eq!(iat.multiply, 0.0234375);
        assert_eq!(iat.divide, 1.0);
        assert_eq!(iat.add, -273.15);
        assert!((iat.apply_raw(12800.0).unwrap() - 26.85).abs() < 1e-9);

        let (b58, b58_ambient) = lookup_bmw_pid(&dataset, "B58", 0x4201).expect("B58 0x4201");
        assert_eq!(b58.engine, "B58");
        assert_eq!(b58_ambient.multiply, 10.0);
        assert_eq!(b58_ambient.divide, 256.0);
        assert!(dataset
            .tables
            .iter()
            .all(|table| table.rows.iter().all(|row| row.pid_hex.len() == 6)));

        let hits = search_bmw_pids(&dataset, "ambient pressure", Some("B48"), 10);
        assert_eq!(hits.len(), 4);
        assert!(hits.iter().all(|(table, _)| table.engine == "B48"));
        assert_eq!(search_bmw_pids(&dataset, "turbo", None, 100).len(), 4);
        assert_eq!(search_bmw_pids(&dataset, "intake air temperature", Some("B48"), 1).len(), 1);
        assert!(search_bmw_pids(&dataset, "", None, 10).is_empty());

        let summary = dataset.summary_json();
        assert_eq!(summary.get("engines").and_then(Json::as_u32), Some(6));
        assert_eq!(summary.get("rows").and_then(Json::as_u32), Some(1_996));
        assert_eq!(
            summary
                .get("by_engine")
                .and_then(|value| value.get("B48"))
                .and_then(Json::as_u32),
            Some(326)
        );
        let lookup_text = json::stringify(&dataset.lookup_json("B48", 0x4002));
        assert!(lookup_text.contains("\"engine\":\"B48\""));
        assert!(lookup_text.contains("\"pid_hex\":\"0x4002\""));
        assert!(json::parse(&lookup_text).is_ok());
        let search_text = json::stringify(&dataset.search_json("0x4201", Some("B48"), 1));
        assert!(search_text.contains("\"description\":\"Ambient pressure\""));
        assert!(json::parse(&search_text).is_ok());
    }

    #[test]
    fn bmw_pid_malformed_inputs_return_errors() {
        assert!(parse_bmw_pid_csv("", "PID,Description\n").is_err());
        assert!(parse_bmw_pid_csv("B48", "").is_err());
        assert!(parse_bmw_pid_csv("B48", "Bad,Header\n1,2\n").is_err());
        let header = "PID,Description,Units,Data Type,Multiply,Divide,Add\n";
        assert!(parse_bmw_pid_csv("B48", &format!("{header}0xZZZZ,Bad,u,int,1,1,0\n")).is_err());
        assert!(parse_bmw_pid_csv("B48", &format!("{header}0x4002,Too,short\n")).is_err());
        assert!(parse_bmw_pid_csv(
            "B48",
            &format!("{header}0x4002,Bad number,u,int,x,1,0\n")
        )
        .is_err());
        assert!(parse_bmw_pid_hex("0x10000").is_err());
        let row = BmwPidRow {
            pid: 0x4002,
            pid_hex: "0x4002".into(),
            description: "x".into(),
            units: "u".into(),
            data_type: "int".into(),
            multiply: 1.0,
            divide: 0.0,
            add: 0.0,
        };
        assert!(row.apply_raw(1.0).is_err());
    }

    #[test]
    fn ms4x_real_tables_counts_lookup_search_and_summary() {
        let Some(root) = data_root() else {
            return;
        };
        let dataset =
            load_ms4x_can_dir(&root.join("bmw").to_string_lossy()).expect("load MS4x CAN dir");
        assert_eq!(dataset.tables.len(), 2);
        let ms42 = dataset
            .tables
            .iter()
            .find(|table| table.ecu == "MS42")
            .expect("MS42 table");
        let ms43 = dataset
            .tables
            .iter()
            .find(|table| table.ecu == "MS43")
            .expect("MS43 table");
        assert_eq!(ms42.source, "ms42_can_wiki.txt");
        assert_eq!(ms43.source, "ms43_can_wiki.txt");

        assert_eq!(ms42.messages.len(), 8);
        assert_eq!(ms42.count_direction(MsCanDirection::Read), 5);
        assert_eq!(ms42.count_direction(MsCanDirection::Send), 3);
        assert_eq!(ms42.count_direction(MsCanDirection::Passive), 0);
        assert_eq!(ms42.frame_defs.len(), 3);

        assert_eq!(ms42.messages[0].message_box.as_deref(), Some("1"));
        assert_eq!(ms42.messages[0].arb_id, 0x43F);
        assert_eq!(ms42.messages[0].arb_id_hex, "0x43F");
        assert_eq!(ms42.messages[0].name, "EGS1");
        assert_eq!(ms42.messages[0].description, "Automatic Transmission");
        assert_eq!(ms42.messages[0].direction, MsCanDirection::Read);
        assert_eq!(ms42.messages[4].arb_id, 0x1F3);
        assert_eq!(ms42.messages[4].message_box.as_deref(), Some("5"));
        assert_eq!(ms42.messages[5].arb_id, 0x545);
        assert_eq!(ms42.messages[5].message_box.as_deref(), Some("C"));
        assert_eq!(ms42.messages[5].direction, MsCanDirection::Send);
        assert_eq!(ms42.messages[5].name, "DME4");
        assert_eq!(ms42.messages[5].description, "Engine Control Unit");

        let dme1 = ms42
            .frame_defs
            .iter()
            .find(|frame| frame.name == "DME1")
            .expect("MS42 DME1");
        assert_eq!(dme1.arb_id, 0x316);
        assert_eq!(dme1.refresh_rate.as_deref(), Some("10ms"));
        assert_eq!(dme1.bytes.len(), 8);
        assert_eq!(dme1.bytes[2].label, "N_ENG [LSB]");
        assert_eq!(dme1.bytes[3].label, "N_ENG [MSB]");
        assert!(dme1.bytes[3]
            .details
            .iter()
            .any(|line| line.contains("Engine Speed in rpm")));
        let dme4 = ms42
            .frame_defs
            .iter()
            .find(|frame| frame.name == "DME4")
            .expect("MS42 DME4");
        assert_eq!(dme4.arb_id, 0x545);
        assert_eq!(dme4.bytes[1].label, "FCO - Fuel Consumption LSB");
        assert_eq!(dme4.bytes[4].label, "Unused");
        assert!(ms42.frame_defs.iter().all(|frame| frame.bytes.len() == 8));

        assert_eq!(ms43.messages.len(), 15);
        assert_eq!(ms43.count_direction(MsCanDirection::Read), 7);
        assert_eq!(ms43.count_direction(MsCanDirection::Send), 4);
        assert_eq!(ms43.count_direction(MsCanDirection::Passive), 4);
        assert_eq!(ms43.frame_defs.len(), 4);
        assert_eq!(ms43.messages[6].arb_id, 0x1F5);
        assert_eq!(ms43.messages[6].name, "LWS1");
        assert_eq!(ms43.messages[6].description, "Steering Angle Sensor");
        assert_eq!(ms43.messages[7].message_box.as_deref(), Some("B"));
        assert_eq!(ms43.messages[7].arb_id, 0x338);
        assert_eq!(ms43.messages[7].name, "DME3");
        assert_eq!(ms43.messages[7].direction, MsCanDirection::Send);
        let passive: Vec<(u32, &str)> = ms43
            .messages
            .iter()
            .filter(|message| message.direction == MsCanDirection::Passive)
            .map(|message| (message.arb_id, message.name.as_str()))
            .collect();
        assert_eq!(
            passive,
            vec![
                (0x1F0, "ASC2"),
                (0x1F8, "ASC4"),
                (0x445, "TXU1"),
                (0x610, "ICL1")
            ]
        );
        assert!(ms43
            .messages
            .iter()
            .filter(|message| message.direction == MsCanDirection::Passive)
            .all(|message| message.message_box.is_none()));

        let dme3 = ms43
            .frame_defs
            .iter()
            .find(|frame| frame.name == "DME3")
            .expect("MS43 DME3");
        assert_eq!(dme3.arb_id, 0x338);
        assert_eq!(
            dme3.refresh_rate.as_deref(),
            Some("1000ms and at signal change")
        );
        assert_eq!(dme3.bytes.len(), 8);
        assert_eq!(dme3.bytes[2].label, "STATE_SOF_CAN");
        assert!(dme3.bytes[2]
            .details
            .iter()
            .any(|line| line.contains("Sport Button Status")));
        let ms43_dme4 = ms43
            .frame_defs
            .iter()
            .find(|frame| frame.name == "DME4")
            .expect("MS43 DME4");
        assert_eq!(ms43_dme4.bytes[4].label, "TOIL_CAN");
        assert!(ms43_dme4.bytes[4]
            .details
            .iter()
            .any(|line| line == "Calculation = HEX - 48°C"));
        assert_eq!(ms43_dme4.bytes[6].label, "Oil Level (MSS54HP only)");

        let lookup = dataset.lookup_messages(0x316);
        assert_eq!(lookup.len(), 2);
        assert!(lookup.iter().any(|(wiki, message)| wiki.ecu == "MS42"
            && message.name == "DME1"
            && message.direction == MsCanDirection::Send));
        assert!(lookup.iter().any(|(wiki, message)| wiki.ecu == "MS43"
            && message.name == "DME1"));
        assert_eq!(dataset.lookup_messages(0x338).len(), 1);
        assert_eq!(dataset.lookup_frames(0x338).len(), 1);
        assert!(dataset.lookup_messages(0x7FF).is_empty());

        let traction = dataset.search_messages("Traction Control", 10);
        assert_eq!(traction.len(), 6);
        assert_eq!(dataset.search_messages("Traction Control", 2).len(), 2);
        assert_eq!(dataset.search_messages("0x338", 5).len(), 1);
        assert_eq!(dataset.search_messages("LWS1", 5).len(), 1);
        assert!(dataset.search_messages("", 5).is_empty());

        let summary = dataset.summary_json();
        assert_eq!(summary.get("tables").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("messages").and_then(Json::as_u32), Some(23));
        assert_eq!(summary.get("read").and_then(Json::as_u32), Some(12));
        assert_eq!(summary.get("send").and_then(Json::as_u32), Some(7));
        assert_eq!(summary.get("passive").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("frames").and_then(Json::as_u32), Some(7));
        let lookup_text = json::stringify(&dataset.lookup_messages_json(0x316));
        assert!(lookup_text.contains("\"ecu\":\"MS42\""));
        assert!(lookup_text.contains("\"arb_id_hex\":\"0x316\""));
        assert!(json::parse(&lookup_text).is_ok());
        let frame_text = json::stringify(&dataset.lookup_frames_json(0x316));
        assert!(frame_text.contains("\"name\":\"DME1\""));
        assert!(frame_text.contains("\"refresh_rate\":\"10ms\""));
        assert!(json::parse(&frame_text).is_ok());
        let search_text = json::stringify(&dataset.search_messages_json("Tradition", 1));
        assert_eq!(search_text, "[]");
        assert_eq!(
            json::stringify(&dataset.search_messages_json("Traction Control", 1)),
            json::stringify(&dataset.search_messages_json("Traction Control", 1))
        );
    }

    #[test]
    fn ms4x_malformed_inputs_return_errors() {
        assert!(parse_ms_can_wiki("").is_err());
        assert!(parse_ms_can_wiki("garbage text\nARBID 0x123 X Y\n").is_err());
        assert!(parse_ms_can_wiki("Siemens MS42 CAN Bus\nARBID 0x123 X Y\n").is_err());
        assert!(parse_ms_can_wiki(
            "Siemens MS42 CAN Bus\nreads the following messages:\nARBID 0xZZZ X Y\n"
        )
        .is_err());
        assert!(parse_ms_can_wiki(
            "Siemens MS42 CAN Bus\nreads the following messages:\nARBID 0x123 X\n"
        )
        .is_err());
        assert!(parse_ms_can_wiki("Siemens MS42 CAN Bus\nVisualised in Tuner Pro\nByte 1 - X\n")
            .is_err());
        let minimal = parse_ms_can_wiki(
            "Siemens MS42 CAN Bus\nreads the following messages:\nMessagebox 1:\nARBID 0x123 TEST Test message\nVisualised in Tuner Pro\nTEST 0x123\nRefresh Rate: 20ms\nByte 0 - Value\nCalculation = HEX\n",
        )
        .unwrap();
        assert_eq!(minimal.ecu, "MS42");
        assert_eq!(minimal.messages.len(), 1);
        assert_eq!(minimal.frame_defs.len(), 1);
        assert_eq!(minimal.frame_defs[0].bytes[0].label, "Value");
        assert_eq!(
            minimal.frame_defs[0].bytes[0].details,
            vec!["Calculation = HEX"]
        );
    }

    #[test]
    fn w203_real_csv_tabs_search_and_summary() {
        let Some(root) = data_root() else {
            return;
        };
        let dir = root.join("staged/google_sheets");
        let dataset = load_w203_csv_dir(&dir.to_string_lossy()).expect("load W203 CSV dir");
        assert_eq!(dataset.tabs.len(), 7);
        let names: Vec<&str> = dataset.tabs.iter().map(|tab| tab.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "AGW_packet_teardown",
                "Escape_sequencing",
                "IC_-_AGW_protocol",
                "IC_Display",
                "IC_Display_Character_chart",
                "Init_sequence",
                "NAVI_PAGE"
            ]
        );
        let row_counts: Vec<usize> = dataset.tabs.iter().map(W203Tab::row_count).collect();
        assert_eq!(row_counts, vec![96, 14, 25, 265, 65, 62, 118]);
        assert_eq!(dataset.total_rows(), 645);
        assert_eq!(dataset.total_non_empty_rows(), 644);

        let escape = dataset.tab("Escape_sequencing").expect("Escape_sequencing tab");
        assert_eq!(escape.row_count(), 14);
        assert_eq!(escape.lookup_cell(0, 0), Some("~L"));
        assert_eq!(escape.lookup_cell(0, 1), Some("New line"));
        assert_eq!(escape.non_empty_rows(), 14);

        let init = dataset.tab("Init_sequence").expect("Init_sequence tab");
        assert_eq!(init.row_count(), 62);
        assert!(init
            .rows
            .iter()
            .flatten()
            .any(|cell| cell == "0x01A4"));
        assert!(init
            .rows
            .iter()
            .flatten()
            .any(|cell| cell == "B01A4"));

        let agw = dataset.tab("AGW_packet_teardown").expect("AGW tab");
        assert_eq!(agw.row_count(), 96);
        assert!(agw.rows[1]
            .iter()
            .any(|cell| cell == "ISO 15765-2 PROTOCOL"));

        let hits = search_w203(&dataset, "~L", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].tab, "Escape_sequencing");
        assert_eq!((hits[0].row, hits[0].column), (0, 0));
        assert_eq!(hits[0].value, "~L");

        let packet_hits = search_w203(&dataset, "B01A4", 500);
        assert!(!packet_hits.is_empty());
        assert!(packet_hits.iter().any(|hit| hit.tab == "Init_sequence"));
        assert!(packet_hits.iter().all(|hit| hit.value.contains("B01A4")));
        assert_eq!(search_w203(&dataset, "B01A4", 2).len(), 2);
        assert_eq!(search_w203(&dataset, "AGW", 3).len(), 3);
        assert!(search_w203(&dataset, "", 3).is_empty());

        let expected_example = dataset.tabs[0].lookup_cell(0, 0);
        assert!(expected_example.is_some());
        assert_eq!(dataset.total_non_empty_cells(), 9_393);
        let summary = dataset.summary_json();
        assert_eq!(summary.get("tabs").and_then(Json::as_u32), Some(7));
        assert_eq!(summary.get("rows").and_then(Json::as_u32), Some(645));
        assert_eq!(
            summary.get("non_empty_rows").and_then(Json::as_u32),
            Some(644)
        );
        assert_eq!(
            summary.get("non_empty_cells").and_then(Json::as_u32),
            Some(9_393)
        );
        assert_eq!(
            summary
                .get("tab_list")
                .and_then(Json::as_array)
                .map(|tabs| tabs.len()),
            Some(7)
        );
        let summary_text = json::stringify(&summary);
        assert_eq!(summary_text, json::stringify(&dataset.summary_json()));
        assert!(json::parse(&summary_text).is_ok());
        let search_text = json::stringify(&dataset.search_json("AGW Sends package 26", 1));
        assert!(search_text.contains("\"tab\":\"Init_sequence\""));
        assert!(json::parse(&search_text).is_ok());
    }

    #[test]
    fn w203_csv_malformed_inputs_and_quoted_newlines() {
        assert!(parse_w203_csv("", "a,b\n").is_err());
        assert!(parse_w203_csv("tab", "").is_err());
        assert!(parse_w203_csv("tab", "\"unterminated").is_err());
        assert!(parse_w203_csv("tab", "a,\"bad\"quote\n").is_err());
        let parsed = parse_w203_csv("tab", "\u{feff}a,\"b,c\"\r\n\"multi\nline\",\"x\"\"y\"\r\n")
            .unwrap();
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0], vec!["a", "b,c"]);
        assert_eq!(parsed.rows[1], vec!["multi\nline", "x\"y"]);
        assert_eq!(parsed.lookup_cell(1, 0), Some("multi\nline"));
    }

    #[test]
    fn w203_canbus_source_real_extraction_and_summary() {
        let Some(root) = data_root() else {
            return;
        };
        let dir = root.join("mercedes/w203-canbus");
        let catalog = load_w203_canbus_dir(&dir.to_string_lossy()).expect("load W203 canbus dir");
        let define = |source_suffix: &str, label: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| {
                    entry.kind == "define"
                        && entry.label == label
                        && entry.source.ends_with(source_suffix)
                })
                .unwrap_or_else(|| panic!("missing define {label} in {source_suffix}"))
        };
        assert_eq!(define("ARDUINO_CODE/ic_display.h", "SEND_CAN_ID").id, 0x1A4);
        assert_eq!(define("ARDUINO_CODE/ic_display.h", "RECEIVE_CAN_ID").id, 0x1D0);
        assert_eq!(define("IC_CUSTOM_TEXT/ic.h", "IC_DISPLAY_ID").id, 0x1A4);
        assert_eq!(define("MEGA_CODE/ICDisplay.h", "SEND_CID").id, 0x1A4);
        assert_eq!(define("MEGA_CODE/ICDisplay.h", "RESP_CID").id, 0x1D0);
        assert_eq!(define("MEGA_CODE/Kombi.h", "CID_KOMBI_A1").id, 0x000C);
        assert_eq!(define("MEGA_CODE/Kombi.h", "CID_KOMBI_A5").id, 0x01CA);

        assert!(catalog
            .entries
            .iter()
            .any(|entry| entry.kind == "comparison"
                && entry.source.ends_with("IC_CUSTOM_TEXT/Car.cpp")
                && entry.id == 0x0002
                && entry.label == "can_id == 0x0002"));
        assert!(catalog
            .entries
            .iter()
            .any(|entry| entry.kind == "assignment"
                && entry.source.ends_with("IC_CUSTOM_TEXT/mirror_controls.cpp")
                && entry.id == 0x2CC));
        // Zero-valued buffer initialization is intentionally not emitted as
        // an assignment, while the real `can_id == 0x0000` comparison stays.
        assert!(!catalog
            .entries
            .iter()
            .any(|entry| entry.kind == "assignment" && entry.id == 0));
        assert!(catalog
            .entries
            .iter()
            .any(|entry| entry.kind == "comparison" && entry.id == 0));
        // Commented-out `0x1D0` in the `0x1CA` comparison line is ignored.
        assert!(!catalog.entries.iter().any(|entry| entry.source.ends_with("IC_CUSTOM_TEXT/Car.cpp")
            && entry.line == 31
            && entry.id == 0x1D0));
        assert_eq!(catalog.entries.len(), 36);
        assert_eq!(catalog.unique_ids().len(), 17);
        assert!(catalog.lookup_id(0x1A4).len() >= 4);
        assert_eq!(catalog.search("SEND_CAN_ID", 5).len(), 1);
        assert!(catalog.search("0x1D0", 20).len() >= 2);

        let summary = catalog.summary_json();
        assert_eq!(
            summary.get("entries").and_then(Json::as_u32),
            Some(catalog.entries.len() as u32)
        );
        assert!(summary
            .get("by_kind")
            .and_then(|value| value.get("define"))
            .and_then(Json::as_u32)
            .unwrap_or(0)
            >= 7);
        assert!(json::parse(&json::stringify(&summary)).is_ok());
        let search_text = json::stringify(&catalog.search_json("RECEIVE_CAN_ID", 1));
        assert!(search_text.contains("0x01D0"));
        assert!(json::parse(&search_text).is_ok());
    }

    #[test]
    fn w204_real_bus_logs_counts_lookup_search_and_summary() {
        let Some(root) = data_root() else {
            return;
        };
        let dir = root.join("mercedes/mbux-port/204");
        let dataset = load_w204_dir(&dir.to_string_lossy()).expect("load W204 bus logs");
        assert_eq!(dataset.buses.len(), 4);
        let names: Vec<&str> = dataset.buses.iter().map(|bus| bus.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["BODY_BUS", "CHASSIS_BUS", "HEADUNIT_BUS", "POWERTRAIN"]
        );
        assert_eq!(dataset.total_ecus(), 44);
        assert_eq!(dataset.total_frames(), 1_005);
        assert_eq!(dataset.total_signals(), 5_082);
        assert_eq!(dataset.total_raw_values(), 5_859);
        assert_eq!(dataset.total_issues(), 2);

        let body = dataset.bus("BODY_BUS").expect("BODY_BUS");
        assert_eq!(body.ecus.len(), 22);
        assert_eq!(body.frames.len(), 428);
        assert_eq!(body.signal_count(), 2_210);
        assert_eq!(body.raw_value_count(), 2_407);
        assert_eq!(body.issues.len(), 2);
        assert!(body.issues.iter().any(|issue| issue.text.contains("0x0haben")));
        let chassis = dataset.bus("CHASSIS_BUS").expect("CHASSIS_BUS");
        assert_eq!(chassis.ecus.len(), 11);
        assert_eq!(chassis.frames.len(), 351);
        assert_eq!(chassis.signal_count(), 1_751);
        assert_eq!(chassis.raw_value_count(), 2_053);
        assert!(chassis.issues.is_empty());
        let headunit = dataset.bus("HEADUNIT_BUS").expect("HEADUNIT_BUS");
        assert_eq!(headunit.ecus.len(), 7);
        assert_eq!(headunit.frames.len(), 97);
        assert_eq!(headunit.signal_count(), 310);
        assert_eq!(headunit.raw_value_count(), 336);
        let powertrain = dataset.bus("POWERTRAIN").expect("POWERTRAIN");
        assert_eq!(powertrain.ecus.len(), 4);
        assert_eq!(powertrain.frames.len(), 129);
        assert_eq!(powertrain.signal_count(), 811);
        assert_eq!(powertrain.raw_value_count(), 1_063);

        // EIS_A1 0x0001 in BODY_BUS: signal offsets/raw enumerations preserved.
        let eis_frames = body.lookup_frame(0x0001);
        assert_eq!(eis_frames.len(), 1);
        let eis = eis_frames[0];
        assert_eq!(eis.ecu, "EIS");
        assert_eq!(eis.name, "EIS_A1");
        assert_eq!(eis.id_hex, "0x0001");
        let isw = eis
            .signals
            .iter()
            .find(|signal| signal.name == "ISw_Stat")
            .expect("ISw_Stat");
        assert_eq!(isw.kind, 'E');
        assert_eq!(isw.offset, 5);
        assert_eq!(isw.len, 3);
        assert_eq!(isw.description, "Ignition switch state / terminal status");
        let raw4 = isw
            .raw_values
            .iter()
            .find(|raw| raw.value == "4")
            .expect("raw 4");
        assert_eq!(raw4.numeric, Some(4));
        assert_eq!(raw4.text, "Ignition on (15) / Kl 15");

        // HEADUNIT CONFIG_HU 0x035D: the log repeats the frame block twice;
        // both entries are preserved and the Turkish enumeration is present.
        let hu_frames = lookup_w204_frame(&dataset, 0x035D);
        assert_eq!(hu_frames.len(), 2);
        assert!(hu_frames
            .iter()
            .all(|(bus, frame)| bus.name == "HEADUNIT_BUS" && frame.name == "CONFIG_HU"));
        let config = hu_frames[0].1;
        assert_eq!(config.ecu, "TGW");
        assert_eq!(config.name, "CONFIG_HU");
        let language = config
            .signals
            .iter()
            .find(|signal| signal.name == "Language_Rq")
            .expect("Language_Rq");
        assert_eq!(language.kind, 'E');
        assert_eq!(language.offset, 16);
        assert_eq!(language.len, 5);
        let turkish = language
            .raw_values
            .iter()
            .find(|raw| raw.value == "10")
            .expect("raw 10");
        assert_eq!(turkish.text, "Turkish / TURKISH");

        // Zero-width space before the id in APPL_SG_PTS (0x069D) is trimmed.
        let appl = lookup_w204_frame(&dataset, 0x069D);
        assert_eq!(appl.len(), 1);
        assert_eq!(appl[0].1.name, "APPL_SG_PTS");
        assert_eq!(appl[0].1.ecu, "RVC");

        let by_name = search_w204_frames(&dataset, "Language_Rq", 5);
        assert!(!by_name.is_empty());
        assert!(by_name
            .iter()
            .any(|(bus, frame)| bus.name == "HEADUNIT_BUS" && frame.name == "CONFIG_HU"));
        assert!(search_w204_frames(&dataset, "ignition switch state", 5).len() >= 1);
        assert!(search_w204_frames(&dataset, "0x035D", 1).len() == 1);
        assert!(search_w204_frames(&dataset, "   ", 5).is_empty());
        assert!(search_w204_frames(&dataset, "CONFIG_HU", 0).is_empty());

        let summary = dataset.summary_json();
        assert_eq!(summary.get("buses").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("ecus").and_then(Json::as_u32), Some(44));
        assert_eq!(summary.get("frames").and_then(Json::as_u32), Some(1_005));
        assert_eq!(summary.get("signals").and_then(Json::as_u32), Some(5_082));
        assert_eq!(
            summary.get("raw_values").and_then(Json::as_u32),
            Some(5_859)
        );
        assert_eq!(summary.get("issues").and_then(Json::as_u32), Some(2));
        assert_eq!(
            summary
                .get("by_kind")
                .and_then(|value| value.get("B"))
                .and_then(Json::as_u32),
            Some(2_300)
        );
        assert_eq!(
            summary
                .get("by_kind")
                .and_then(|value| value.get("E"))
                .and_then(Json::as_u32),
            Some(1_049)
        );
        assert_eq!(
            summary
                .get("by_kind")
                .and_then(|value| value.get("I"))
                .and_then(Json::as_u32),
            Some(1_733)
        );
        let summary_text = json::stringify(&summary);
        assert_eq!(summary_text, json::stringify(&dataset.summary_json()));
        assert!(json::parse(&summary_text).is_ok());
        let lookup_text = json::stringify(&dataset.lookup_json(0x035D));
        assert!(lookup_text.contains("\"name\":\"CONFIG_HU\""));
        assert!(lookup_text.contains("\"Turkish / TURKISH\""));
        assert!(json::parse(&lookup_text).is_ok());
        let search_text = json::stringify(&dataset.search_json("0x035D", 1));
        assert_eq!(search_text, json::stringify(&dataset.search_json("0x035D", 1)));
        assert!(json::parse(&search_text).is_ok());
    }

    #[test]
    fn w204_malformed_inputs_keys_and_strict_mode() {
        assert!(parse_w204_bus("X", "").is_err());
        assert!(parse_w204_bus("X", "not a bus\n").is_err());
        assert!(parse_w204_bus_strict(
            "X",
            "ECU\n\tFRAME BAD (0xZZ)\n\t\tB: Foo, OFFSET 0 LEN 1 - bad\n"
        )
        .is_err());
        let lenient = parse_w204_bus(
            "X",
            "ECU\n\tFRAME BAD (0xZZ)\n\t\tB: Foo, OFFSET 0 LEN 1 - bad\n\tFRAME OK (0x0010)\n\t\tB: Bar, OFFSET 1 LEN 2 - good\n\t\t\tRAW: 0 - off\n",
        )
        .unwrap();
        assert_eq!(lenient.frames.len(), 1);
        assert_eq!(lenient.frames[0].name, "OK");
        assert_eq!(lenient.issues.len(), 2);
        assert!(lenient.issues[0].reason.contains("invalid frame id"));
        assert!(parse_w204_bus_strict(
            "X",
            "ECU\n\tFRAME OK (0x0010)\n\t\tB: Broken, OFFSET x LEN 2 - bad\n"
        )
        .is_err());
        assert!(parse_w204_bus_strict(
            "X",
            "ECU\n\tFRAME OK (0x0010)\n\t\t\tRAW: 0 - outside\n"
        )
        .is_err());
        let minimal = parse_w204_bus_strict(
            "X",
            "ECU\n\tFRAME OK (0x0010)\n\t\tB: Bar, OFFSET 1 LEN 2 - good\n\t\t\tRAW: 2 - two\n",
        )
        .unwrap();
        assert_eq!(minimal.frames[0].signals[0].raw_values[0].numeric, Some(2));
    }

    #[test]
    fn simulator_smoke_pairs_bmw_obd_dtcs_with_bimmercode_lookup() {
        let Some(dataset) = real_bimmer() else {
            return;
        };
        // Honest simulator smoke: the parsed BimmerCode JSON and the other
        // WP9-BMW/MB sources contain DTC codes and CAN frame/PID tables only;
        // none carries a UDS DID or request/response pair suitable for
        // `simulate_read_did`. We therefore do not invent any CAN id or DID:
        // the test uses the crate's existing BMW brand simulator pack and
        // standard SAE J1979 Mode 03 over `sim::MockTransport`, then resolves
        // the simulated stored DTCs through the real parsed BimmerCode data.
        let brand = crate::brands::by_id("bmw").expect("bmw brand pack");
        let mut mock = crate::sim::MockTransport::new(brand);
        let mut obd =
            crate::obd::ObdClient::new(&mut mock, crate::transport::SafetyMode::RealReadOnly);
        let stored = obd.stored_dtcs().expect("simulated Mode 03 stored DTCs");
        assert_eq!(
            stored,
            vec!["P0301".to_string(), "P0011".to_string()]
        );
        for code in &stored {
            let entry = lookup_bimmercode(dataset, code)
                .unwrap_or_else(|| panic!("BimmerCode lookup failed for simulated {code}"));
            assert_eq!(entry.code, *code);
            assert_eq!(entry.source, "codes.json");
            assert!(entry.title.is_complete());
            assert!(!entry.description.en.trim().is_empty());
            assert!(!entry.solutions.en.is_empty());
            assert!(entry.title.ru.contains("цилиндр") || entry.title.ru.contains("распредвала"));
            assert!(!entry.title.ka.trim().is_empty());
        }
        let p0301 = lookup_bimmercode(dataset, "p0301").expect("P0301 entry");
        assert_eq!(p0301.title.en, "Cylinder 1 Misfire Detected");
        assert_eq!(p0301.category, "Engine");
        assert_eq!(p0301.severity, "High");
    }
}
