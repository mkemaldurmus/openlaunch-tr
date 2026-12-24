//! Community-maintained CAN / PID sheet importers (WP9 lane `wp9-sheets-community`).
//!
//! Offline, std-only parsers for the local spreadsheet / CSV corpus:
//!
//! * GMLAN Bible workbook (`data/staged/google_sheets/gm_gmlan_bible__*.csv`,
//!   31 tabs): 11-bit request headers, 29-bit arbitration IDs, 29-bit ECU ID
//!   ranges, 11-bit and 29-bit header layouts plus all example/payload tabs.
//! * Ford Fiesta Mk7 CAN trace (`ford_fiesta_mk7_can.csv`, 40,879 frames):
//!   per-message index with frame counts, first/last frame and per-byte min/max.
//! * Nissan Leaf / e-NV200 CAN workbooks (`nissan_can__*.csv`, 11 tabs):
//!   EV-CAN, CAR-CAN, QC-CAN, 370Z, chademo block requests, routing matrix,
//!   DBC-style TBC exports and byte-level frame notes, with cell search.
//! * Hyundai Elantra CN7 Torque CSV + Car Scanner UTF-16 JSON (`.csp`),
//!   Toyota GR Yaris Torque CSV, VW MEB UDS PID list (semicolon CSV),
//!   VW MQB Simos Torque CSV, VW e-Up Car Scanner CSV (semicolon) and the
//!   GoingElectric e-Up ECU header table.
//! * Supporting sources in the same lane: Hyundai Tiburon SIMK4x DBC and
//!   Volvo P3 Torque PID sheets.
//! * Summary / search JSON helpers for the future `community-sheets` CLI.
//!
//! Only the local files are read; no network access and no `.sqlite`/`.db`
//! binaries are touched. Deliberately out of scope for this lane:
//! `gon7187/techstream/docs/native-operations.json` and
//! `q8-flexray-dumps/*.logicdata` (never read here), and Mercedes W203 tabs
//! (owned by the `wp9-bmw-mb` lane).

use crate::equation::{parse_torque_pid_csv, TorquePid};
use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Text / CSV primitives
// ---------------------------------------------------------------------------

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Result<String> {
    if !bytes.len().is_multiple_of(2) {
        return Err(Error::Protocol(
            "utf-16 text has an odd number of bytes".to_string(),
        ));
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>().0.iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    let decoded = char::decode_utf16(units)
        .collect::<std::result::Result<String, _>>()
        .map_err(|e| Error::Protocol(format!("invalid utf-16 text: {e}")))?;
    Ok(decoded.strip_prefix('\u{feff}').unwrap_or(&decoded).to_string())
}

/// Decode UTF-8 (with optional BOM) or UTF-16LE/BE (with BOM) text.
fn decode_text(bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(bytes[3..].to_vec())
            .map_err(|e| Error::Protocol(format!("invalid utf-8 text: {e}")));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false);
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|e| Error::Protocol(format!("invalid utf-8 text: {e}")))
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
    decode_text(&bytes).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{}: {msg}", path.display())),
        other => other,
    })
}

/// Parse delimiter-separated text into trimmed records.
///
/// Handles a leading UTF-8 BOM, LF/CRLF/CR line endings, quoted fields with
/// doubled quotes and embedded newlines, leading whitespace before a quoted
/// field and ragged rows (short rows stay short; callers pad). Completely
/// empty records are dropped. An unterminated quoted field returns
/// `Error::Protocol`.
fn parse_csv_records(input: &str, delimiter: char) -> Result<Vec<Vec<String>>> {
    let src = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_quoted = false;
    let mut chars = src.chars().peekable();

    fn finish_record(
        row: &mut Vec<String>,
        field: &mut String,
        records: &mut Vec<Vec<String>>,
    ) {
        row.push(field.trim().to_string());
        field.clear();
        if !row.iter().all(|c| c.is_empty()) {
            records.push(std::mem::take(row));
        } else {
            row.clear();
        }
    }

    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '"' => {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                    }
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    field.push('\n');
                }
                c => field.push(c),
            }
            continue;
        }
        match ch {
            '"' if field.trim().is_empty() && !field_quoted => {
                field.clear();
                in_quotes = true;
                field_quoted = true;
            }
            '"' => field.push('"'),
            c if c == delimiter => {
                row.push(field.trim().to_string());
                field.clear();
                field_quoted = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                finish_record(&mut row, &mut field, &mut records);
                field_quoted = false;
            }
            '\n' => {
                finish_record(&mut row, &mut field, &mut records);
                field_quoted = false;
            }
            c => field.push(c),
        }
    }
    if in_quotes {
        return Err(Error::Protocol(
            "csv: unterminated quoted field".to_string(),
        ));
    }
    if !field.is_empty() || field_quoted || !row.is_empty() {
        finish_record(&mut row, &mut field, &mut records);
    }
    Ok(records)
}

fn header_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn pad_row(mut row: Vec<String>, width: usize) -> Vec<String> {
    if row.len() < width {
        row.resize(width, String::new());
    }
    row
}

fn cell(row: &[String], idx: usize) -> &str {
    row.get(idx).map(String::as_str).unwrap_or("")
}

fn strip_numeric_suffix(raw: &str) -> &str {
    let s = raw.trim();
    if let Some(stem) = s.strip_suffix(".0") {
        if !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit()) {
            return stem;
        }
    }
    s
}

fn parse_hex_u32_token(raw: &str) -> Option<u32> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || s.len() > 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

fn parse_hex_u32_loose(raw: &str) -> Option<u32> {
    parse_hex_u32_token(strip_numeric_suffix(raw))
}

fn parse_hex_u8_token(raw: &str) -> Option<u8> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(s, 16).ok()
}

fn parse_bit_token(raw: &str) -> Result<u8> {
    if raw.trim().is_empty() {
        // Some layout rows leave trailing bit cells unfilled; treat a blank
        // bit cell as 0 while still rejecting malformed non-empty cells.
        return Ok(0);
    }
    let s = strip_numeric_suffix(raw);
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16)
            .map_err(|_| Error::Protocol(format!("invalid bit value '{raw}'")));
    }
    s.parse::<u8>()
        .map_err(|_| Error::Protocol(format!("invalid bit value '{raw}'")))
}

fn parse_u8_loose(raw: &str) -> Option<u8> {
    let s = strip_numeric_suffix(raw);
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).ok();
    }
    if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(s, 16).ok()
}

fn parse_optional_hex_u32(raw: &str) -> Option<u32> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let body = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if body.is_empty() || body.len() > 8 || !body.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(body, 16).ok()
}

fn format_id(id: u32) -> String {
    if id <= 0xFFF {
        format!("0x{id:03X}")
    } else if id <= 0xFFFF {
        format!("0x{id:04X}")
    } else {
        format!("0x{id:08X}")
    }
}

fn canonical_nissan_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    let s = strip_numeric_suffix(s);
    if s.is_empty() || s.len() > 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(s, 16).ok()?;
    Some(if value <= 0xFFF {
        format!("{value:03X}")
    } else if value <= 0xFFFF {
        format!("{value:04X}")
    } else {
        format!("{value:X}")
    })
}

fn google_sheets_dir(data_root: &Path) -> PathBuf {
    let staged = data_root.join("staged").join("google_sheets");
    if staged.is_dir() {
        return staged;
    }
    if data_root.join("gm_gmlan_bible__11Bit_Request_IDs.csv").is_file()
        || data_root.join("nissan_can__EVcan.csv").is_file()
    {
        return data_root.to_path_buf();
    }
    staged
}

fn sorted_files_with_prefix(dir: &Path, prefix: &str, suffix: &str) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with(prefix) && name.to_ascii_lowercase().ends_with(suffix)
            && path.is_file() {
                files.push(path);
            }
    }
    files.sort();
    Ok(files)
}

// ---------------------------------------------------------------------------
// GMLAN Bible
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanTab {
    /// Tab name: source filename with `gm_gmlan_bible__` prefix and `.csv`
    /// suffix removed.
    pub name: String,
    pub file: String,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanRequestId {
    pub header: String,
    pub description: String,
    pub source: String,
    pub destination: String,
    pub more_info: String,
    /// Parsed 11-bit request header when `header` is a single hex value
    /// (ranges such as `621 - 63F` yield `None`).
    pub numeric: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanArbitrationId {
    /// Raw first column (`100020.0`, `0C0B60`, ...).
    pub header_3_msb: String,
    pub header_3_msb_value: Option<u32>,
    pub description: String,
    /// Raw arbitration ID cell (`0x1`, `0x5B`, ...).
    pub arb_id: String,
    pub arb_id_value: Option<u16>,
    pub more_info: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanEcuId {
    /// Category range (`00-1F`, `C8-CB`, ...) when this is a category row.
    pub category_range: String,
    /// Category label (`Powertrain`, `EV Energy`, ...) on category rows.
    pub category_name: String,
    /// Raw start column on detail rows (`0.0`, `10.0`, ...).
    pub start_hex: String,
    /// Raw end column on detail rows (`0f`, `17.0`, ...).
    pub end_hex: String,
    pub start_value: Option<u8>,
    pub end_value: Option<u8>,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanHeader11Row {
    pub unused: String,
    pub request_type_hex: String,
    pub request_type_byte: Option<u8>,
    /// 16 header bits (0/1).
    pub bits: Vec<u8>,
    pub interpretation: String,
    pub header_value_raw: String,
    pub header_value: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanHeader29Row {
    /// Raw byte columns (first through fourth byte).
    pub bytes_raw: Vec<String>,
    /// 32 header bits (0/1).
    pub bits: Vec<u8>,
    pub priority_raw: String,
    pub arbitration_id_raw: String,
    pub ecu_id_raw: String,
    pub priority: Option<u32>,
    pub arbitration_id: Option<u32>,
    pub ecu_id: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanCounts {
    pub tabs: usize,
    pub total_rows: usize,
    pub reference_tabs: usize,
    pub reference_rows: usize,
    pub message_tabs: usize,
    pub message_rows: usize,
    pub request_ids: usize,
    pub arbitration_ids: usize,
    pub ecu_ids: usize,
    pub layout_11_rows: usize,
    pub layout_29_rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanBible {
    pub tabs: Vec<GmlanTab>,
    pub request_ids: Vec<GmlanRequestId>,
    pub arbitration_ids: Vec<GmlanArbitrationId>,
    pub ecu_ids: Vec<GmlanEcuId>,
    pub layout_11: Vec<GmlanHeader11Row>,
    pub layout_29: Vec<GmlanHeader29Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmlanHit {
    /// `request_id`, `arbitration_id`, `ecu_id`, `layout_11bit` or
    /// `layout_29bit`.
    pub kind: &'static str,
    pub tab: &'static str,
    /// Zero-based index inside the parsed table for `kind`.
    pub row: usize,
    pub field: &'static str,
    pub id: String,
    pub text: String,
}

fn is_gmlan_reference_tab(name: &str) -> bool {
    matches!(
        name,
        "11Bit_Header_Layout"
            | "11Bit_Request_IDs"
            | "29Bit_Arbitration_IDs"
            | "29Bit_ECU_IDs"
            | "29Bit_Header_Layout"
            | "Changelog"
            | "Contents"
            | "Data_Packet_Bitmap"
            | "Disclaimer"
    )
}

fn parse_gmlan_request_ids(rows: &[Vec<String>]) -> Result<Vec<GmlanRequestId>> {
    let mut out = Vec::new();
    let mut start = 0;
    if rows
        .first()
        .is_some_and(|r| header_key(cell(r, 0)) == "header" || header_key(cell(r, 1)) == "description")
    {
        start = 1;
    }
    for raw in rows.iter().skip(start) {
        let row = pad_row(raw.clone(), 5);
        let header = cell(&row, 0).to_string();
        let description = cell(&row, 1).to_string();
        if header.is_empty() && description.is_empty() {
            continue;
        }
        let numeric = if header.contains('-') || header.contains(' ') {
            None
        } else {
            parse_hex_u32_token(&header).and_then(|v| u16::try_from(v).ok())
        };
        out.push(GmlanRequestId {
            header,
            description,
            source: cell(&row, 2).to_string(),
            destination: cell(&row, 3).to_string(),
            more_info: cell(&row, 4).to_string(),
            numeric,
        });
    }
    Ok(out)
}

fn parse_gmlan_arbitration_ids(rows: &[Vec<String>]) -> Result<Vec<GmlanArbitrationId>> {
    let mut out = Vec::new();
    let mut start = 0;
    if rows.first().is_some_and(|r| {
        cell(r, 0).to_ascii_lowercase().contains("header")
            || cell(r, 1).eq_ignore_ascii_case("description")
    }) {
        start = 1;
    }
    for raw in rows.iter().skip(start) {
        let row = pad_row(raw.clone(), 4);
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        let header_raw = cell(&row, 0).trim().to_string();
        let arb_raw = cell(&row, 2).trim().to_string();
        out.push(GmlanArbitrationId {
            header_3_msb_value: parse_hex_u32_loose(&header_raw),
            header_3_msb: header_raw,
            description: cell(&row, 1).to_string(),
            arb_id_value: parse_hex_u32_token(&arb_raw).and_then(|v| u16::try_from(v).ok()),
            arb_id: arb_raw,
            more_info: cell(&row, 3).to_string(),
        });
    }
    Ok(out)
}

fn parse_gmlan_ecu_ids(rows: &[Vec<String>]) -> Result<Vec<GmlanEcuId>> {
    let mut out = Vec::new();
    for raw in rows {
        let row = pad_row(raw.clone(), 4);
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        let category_range = cell(&row, 0).trim().to_string();
        if !category_range.is_empty() {
            out.push(GmlanEcuId {
                category_range,
                category_name: cell(&row, 1).to_string(),
                start_hex: String::new(),
                end_hex: String::new(),
                start_value: None,
                end_value: None,
                description: String::new(),
            });
            continue;
        }
        let start_hex = cell(&row, 1).trim().to_string();
        let end_hex = cell(&row, 2).trim().to_string();
        out.push(GmlanEcuId {
            category_range: String::new(),
            category_name: String::new(),
            start_value: parse_u8_loose(&start_hex),
            end_value: parse_u8_loose(&end_hex),
            start_hex,
            end_hex,
            description: cell(&row, 3).to_string(),
        });
    }
    Ok(out)
}

fn parse_gmlan_layout_11(rows: &[Vec<String>]) -> Result<Vec<GmlanHeader11Row>> {
    if rows.len() < 3 {
        return Err(Error::Protocol(
            "gmlan 11-bit header layout: missing preamble rows".to_string(),
        ));
    }
    let mut out = Vec::new();
    for raw in &rows[3..] {
        if raw.iter().all(|c| c.is_empty()) {
            continue;
        }
        if raw.len() < 19 {
            return Err(Error::Protocol(format!(
                "gmlan 11-bit header layout: row has {} columns, expected at least 19",
                raw.len()
            )));
        }
        let row = pad_row(raw.clone(), 20);
        let mut bits = Vec::with_capacity(16);
        for token in &row[2..18] {
            bits.push(parse_bit_token(token)?);
        }
        let request_type_hex = strip_numeric_suffix(cell(&row, 1)).to_string();
        let header_value_raw = cell(&row, 19).trim().to_string();
        out.push(GmlanHeader11Row {
            unused: cell(&row, 0).trim().to_string(),
            request_type_byte: parse_hex_u8_token(&request_type_hex),
            request_type_hex,
            bits,
            interpretation: cell(&row, 18).to_string(),
            header_value: parse_hex_u32_token(&header_value_raw)
                .and_then(|v| u16::try_from(v).ok()),
            header_value_raw,
        });
    }
    Ok(out)
}

fn parse_gmlan_layout_29(rows: &[Vec<String>]) -> Result<Vec<GmlanHeader29Row>> {
    if rows.len() < 3 {
        return Err(Error::Protocol(
            "gmlan 29-bit header layout: missing preamble rows".to_string(),
        ));
    }
    let mut out = Vec::new();
    for raw in &rows[3..] {
        if raw.iter().all(|c| c.is_empty()) {
            continue;
        }
        if raw.len() < 36 {
            return Err(Error::Protocol(format!(
                "gmlan 29-bit header layout: row has {} columns, expected at least 36",
                raw.len()
            )));
        }
        let row = pad_row(raw.clone(), 39);
        let mut bits = Vec::with_capacity(32);
        for token in &row[4..36] {
            bits.push(parse_bit_token(token)?);
        }
        let priority_raw = cell(&row, 36).trim().to_string();
        let arbitration_id_raw = cell(&row, 37).trim().to_string();
        let ecu_id_raw = cell(&row, 38).trim().to_string();
        out.push(GmlanHeader29Row {
            bytes_raw: row[..4].to_vec(),
            bits,
            priority: parse_optional_hex_u32(&priority_raw),
            arbitration_id: parse_optional_hex_u32(&arbitration_id_raw),
            ecu_id: parse_optional_hex_u32(&ecu_id_raw),
            priority_raw,
            arbitration_id_raw,
            ecu_id_raw,
        });
    }
    Ok(out)
}

/// Load the 31-tab GMLAN Bible from `<data_root>/staged/google_sheets/`.
/// Passing the sheets directory itself also works.
pub fn load_gmlan_bible(data_root: &str) -> Result<GmlanBible> {
    let dir = google_sheets_dir(Path::new(data_root));
    let files = sorted_files_with_prefix(&dir, "gm_gmlan_bible__", ".csv")?;
    if files.is_empty() {
        return Err(Error::Protocol(format!(
            "gmlan: no gm_gmlan_bible__*.csv tabs in {}",
            dir.display()
        )));
    }
    let mut tabs = Vec::with_capacity(files.len());
    for path in &files {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let name = file
            .strip_prefix("gm_gmlan_bible__")
            .and_then(|s| s.strip_suffix(".csv"))
            .unwrap_or(&file)
            .to_string();
        let text = read_text(path)?;
        let rows = parse_csv_records(&text, ',')?;
        tabs.push(GmlanTab { name, file, rows });
    }
    let tab_rows = |name: &str| -> &[Vec<String>] {
        tabs.iter()
            .find(|t| t.name == name)
            .map(|t| t.rows.as_slice())
            .unwrap_or(&[])
    };
    let request_ids = parse_gmlan_request_ids(tab_rows("11Bit_Request_IDs"))?;
    let arbitration_ids = parse_gmlan_arbitration_ids(tab_rows("29Bit_Arbitration_IDs"))?;
    let ecu_ids = parse_gmlan_ecu_ids(tab_rows("29Bit_ECU_IDs"))?;
    let layout_11 = parse_gmlan_layout_11(tab_rows("11Bit_Header_Layout"))?;
    let layout_29 = parse_gmlan_layout_29(tab_rows("29Bit_Header_Layout"))?;
    Ok(GmlanBible {
        tabs,
        request_ids,
        arbitration_ids,
        ecu_ids,
        layout_11,
        layout_29,
    })
}

impl GmlanBible {
    pub fn tab(&self, name: &str) -> Option<&GmlanTab> {
        self.tabs.iter().find(|t| t.name == name)
    }

    pub fn counts(&self) -> GmlanCounts {
        let mut counts = GmlanCounts {
            tabs: self.tabs.len(),
            total_rows: 0,
            reference_tabs: 0,
            reference_rows: 0,
            message_tabs: 0,
            message_rows: 0,
            request_ids: self.request_ids.len(),
            arbitration_ids: self.arbitration_ids.len(),
            ecu_ids: self.ecu_ids.len(),
            layout_11_rows: self.layout_11.len(),
            layout_29_rows: self.layout_29.len(),
        };
        for tab in &self.tabs {
            counts.total_rows += tab.rows.len();
            if is_gmlan_reference_tab(&tab.name) {
                counts.reference_tabs += 1;
                counts.reference_rows += tab.rows.len();
            } else {
                counts.message_tabs += 1;
                counts.message_rows += tab.rows.len();
            }
        }
        counts
    }

    /// Find a 11-bit request ID row by header (`7DF`, `0x7df`, ...).
    pub fn find_request_id(&self, header: &str) -> Option<&GmlanRequestId> {
        let wanted = header
            .trim()
            .strip_prefix("0x")
            .or_else(|| header.trim().strip_prefix("0X"))
            .unwrap_or(header.trim());
        self.request_ids.iter().find(|r| {
            r.header.eq_ignore_ascii_case(wanted)
                || parse_hex_u32_token(&r.header)
                    .zip(parse_hex_u32_token(wanted))
                    .is_some_and(|(a, b)| a == b)
        })
    }

    /// Find a 29-bit arbitration ID row by `0x5B` / `5b` / `91`.
    pub fn find_arbitration_id(&self, arb: &str) -> Option<&GmlanArbitrationId> {
        let wanted = parse_hex_u32_token(arb)
            .or_else(|| parse_hex_u32_token(&arb.trim().replace("0x", "").replace("0X", "")));
        self.arbitration_ids.iter().find(|r| match wanted {
            Some(v) => r.arb_id_value.map(u32::from) == Some(v),
            None => r.arb_id.eq_ignore_ascii_case(arb.trim()),
        })
    }

    /// Case-insensitive field search over request IDs, arbitration IDs, ECU
    /// ranges and both header layouts. One hit is emitted per matching field.
    pub fn search(&self, query: &str) -> Vec<GmlanHit> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();
        let push = |hits: &mut Vec<GmlanHit>,
                    kind: &'static str,
                    tab: &'static str,
                    row: usize,
                    field: &'static str,
                    id: &str,
                    text: &str| {
            if text.to_lowercase().contains(&q) {
                hits.push(GmlanHit {
                    kind,
                    tab,
                    row,
                    field,
                    id: id.to_string(),
                    text: text.to_string(),
                });
            }
        };
        for (row, r) in self.request_ids.iter().enumerate() {
            for (field, value) in [
                ("header", r.header.as_str()),
                ("description", r.description.as_str()),
                ("source", r.source.as_str()),
                ("destination", r.destination.as_str()),
                ("more_info", r.more_info.as_str()),
            ] {
                push(&mut hits, "request_id", "11Bit_Request_IDs", row, field, &r.header, value);
            }
        }
        for (row, r) in self.arbitration_ids.iter().enumerate() {
            for (field, value) in [
                ("header_3_msb", r.header_3_msb.as_str()),
                ("description", r.description.as_str()),
                ("arb_id", r.arb_id.as_str()),
                ("more_info", r.more_info.as_str()),
            ] {
                push(&mut hits, "arbitration_id", "29Bit_Arbitration_IDs", row, field, &r.arb_id, value);
            }
        }
        for (row, r) in self.ecu_ids.iter().enumerate() {
            let id = if r.category_range.is_empty() {
                format!("{}-{}", r.start_hex, r.end_hex)
            } else {
                r.category_range.clone()
            };
            for (field, value) in [
                ("category_range", r.category_range.as_str()),
                ("category_name", r.category_name.as_str()),
                ("start_hex", r.start_hex.as_str()),
                ("end_hex", r.end_hex.as_str()),
                ("description", r.description.as_str()),
            ] {
                push(&mut hits, "ecu_id", "29Bit_ECU_IDs", row, field, &id, value);
            }
        }
        for (row, r) in self.layout_11.iter().enumerate() {
            let bits: String = r.bits.iter().map(|b| b.to_string()).collect();
            let id = r.header_value_raw.clone();
            for (field, value) in [
                ("request_type_hex", r.request_type_hex.as_str()),
                ("bits", bits.as_str()),
                ("interpretation", r.interpretation.as_str()),
                ("header_value", r.header_value_raw.as_str()),
            ] {
                push(&mut hits, "layout_11bit", "11Bit_Header_Layout", row, field, &id, value);
            }
        }
        for (row, r) in self.layout_29.iter().enumerate() {
            let bytes = r.bytes_raw.join(",");
            let bits: String = r.bits.iter().map(|b| b.to_string()).collect();
            let id = r.arbitration_id_raw.clone();
            for (field, value) in [
                ("bytes", bytes.as_str()),
                ("bits", bits.as_str()),
                ("priority", r.priority_raw.as_str()),
                ("arbitration_id", r.arbitration_id_raw.as_str()),
                ("ecu_id", r.ecu_id_raw.as_str()),
            ] {
                push(&mut hits, "layout_29bit", "29Bit_Header_Layout", row, field, &id, value);
            }
        }
        hits
    }
}

pub fn gmlan_summary_json(bible: &GmlanBible) -> Json {
    let c = bible.counts();
    Json::Object(vec![
        ("tabs".to_string(), Json::Number(c.tabs as f64)),
        ("total_rows".to_string(), Json::Number(c.total_rows as f64)),
        ("reference_tabs".to_string(), Json::Number(c.reference_tabs as f64)),
        ("reference_rows".to_string(), Json::Number(c.reference_rows as f64)),
        ("message_tabs".to_string(), Json::Number(c.message_tabs as f64)),
        ("message_rows".to_string(), Json::Number(c.message_rows as f64)),
        ("request_ids".to_string(), Json::Number(c.request_ids as f64)),
        ("arbitration_ids".to_string(), Json::Number(c.arbitration_ids as f64)),
        ("ecu_ids".to_string(), Json::Number(c.ecu_ids as f64)),
        ("layout_11_rows".to_string(), Json::Number(c.layout_11_rows as f64)),
        ("layout_29_rows".to_string(), Json::Number(c.layout_29_rows as f64)),
    ])
}

fn gmlan_hits_json(hits: &[GmlanHit]) -> Json {
    let matches = hits
        .iter()
        .map(|h| {
            Json::Object(vec![
                ("kind".to_string(), Json::String(h.kind.to_string())),
                ("tab".to_string(), Json::String(h.tab.to_string())),
                ("row".to_string(), Json::Number(h.row as f64)),
                ("field".to_string(), Json::String(h.field.to_string())),
                ("id".to_string(), Json::String(h.id.clone())),
                ("text".to_string(), Json::String(h.text.clone())),
            ])
        })
        .collect();
    Json::Object(vec![
        ("count".to_string(), Json::Number(hits.len() as f64)),
        ("matches".to_string(), Json::Array(matches)),
    ])
}

pub fn gmlan_search_json(bible: &GmlanBible, query: &str) -> Json {
    let hits = bible.search(query);
    let mut out = gmlan_hits_json(&hits);
    if let Json::Object(entries) = &mut out {
        entries.insert(0, ("query".to_string(), Json::String(query.to_string())));
    }
    out
}

// ---------------------------------------------------------------------------
// Ford Fiesta Mk7 CAN trace
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordFiestaFrame {
    pub id: u32,
    pub extended: bool,
    pub dlc_marker: bool,
    pub data: [u8; 8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordFiestaMessage {
    pub id: u32,
    pub raw_id: String,
    pub frame_count: usize,
    pub dlc_marked_count: usize,
    pub first_data: [u8; 8],
    pub last_data: [u8; 8],
    pub byte_min: [u8; 8],
    pub byte_max: [u8; 8],
    pub extended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FordFiestaIndex {
    pub total_frames: usize,
    pub message_count: usize,
    /// Messages sorted ascending by numeric CAN ID.
    pub messages: Vec<FordFiestaMessage>,
    /// All parsed frames in source order.
    pub frames: Vec<FordFiestaFrame>,
}

fn parse_ford_byte(raw: &str) -> Result<u8> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "ford fiesta: invalid byte value '{raw}'"
        )));
    }
    u8::from_str_radix(s, 16)
        .map_err(|_| Error::Protocol(format!("ford fiesta: invalid byte value '{raw}'")))
}

/// Parse the Ford Fiesta Mk7 raw CAN trace CSV
/// (`Msg ID,Byte 0..Byte 7`, IDs like `0x190 DLC`).
pub fn parse_ford_fiesta_csv(input: &str) -> Result<FordFiestaIndex> {
    let records = parse_csv_records(input, ',')?;
    let Some(header) = records.first() else {
        return Err(Error::Protocol("ford fiesta: empty CSV".to_string()));
    };
    if header.len() < 9
        || header_key(cell(header, 0)) != "msgid"
        || (1..9).any(|i| header_key(cell(header, i)) != format!("byte{}", i - 1))
    {
        return Err(Error::Protocol(
            "ford fiesta: expected header Msg ID,Byte 0..Byte 7".to_string(),
        ));
    }
    let mut frames = Vec::with_capacity(records.len().saturating_sub(1));
    for (idx, raw) in records.iter().enumerate().skip(1) {
        if raw.len() != 9 {
            return Err(Error::Protocol(format!(
                "ford fiesta row {}: expected 9 columns, got {}",
                idx + 1,
                raw.len()
            )));
        }
        let id_field = raw[0].trim();
        let tokens: Vec<&str> = id_field.split_whitespace().collect();
        if tokens.is_empty() || tokens.len() > 2 {
            return Err(Error::Protocol(format!(
                "ford fiesta row {}: invalid message id field '{id_field}'",
                idx + 1
            )));
        }
        let id = parse_hex_u32_token(tokens[0]).ok_or_else(|| {
            Error::Protocol(format!(
                "ford fiesta row {}: invalid CAN id '{}'",
                idx + 1,
                tokens[0]
            ))
        })?;
        if id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "ford fiesta row {}: CAN id 0x{id:X} out of range",
                idx + 1
            )));
        }
        let dlc_marker = match tokens.len() {
            1 => false,
            _ => {
                if !tokens[1].eq_ignore_ascii_case("DLC") {
                    return Err(Error::Protocol(format!(
                        "ford fiesta row {}: unexpected suffix '{}'",
                        idx + 1,
                        tokens[1]
                    )));
                }
                true
            }
        };
        let mut data = [0u8; 8];
        for (i, byte_cell) in raw[1..9].iter().enumerate() {
            data[i] = parse_ford_byte(byte_cell)
                .map_err(|_| {
                    Error::Protocol(format!(
                        "ford fiesta row {}: invalid byte {} '{}'",
                        idx + 1,
                        i,
                        byte_cell
                    ))
                })?;
        }
        frames.push(FordFiestaFrame {
            id,
            extended: id > 0x7FF,
            dlc_marker,
            data,
        });
    }
    let mut map: BTreeMap<u32, FordFiestaMessage> = BTreeMap::new();
    for frame in &frames {
        let raw_id = format_id(frame.id);
        match map.get_mut(&frame.id) {
            Some(msg) => {
                msg.frame_count += 1;
                if frame.dlc_marker {
                    msg.dlc_marked_count += 1;
                }
                msg.last_data = frame.data;
                for i in 0..8 {
                    msg.byte_min[i] = msg.byte_min[i].min(frame.data[i]);
                    msg.byte_max[i] = msg.byte_max[i].max(frame.data[i]);
                }
            }
            None => {
                map.insert(
                    frame.id,
                    FordFiestaMessage {
                        id: frame.id,
                        raw_id,
                        frame_count: 1,
                        dlc_marked_count: usize::from(frame.dlc_marker),
                        first_data: frame.data,
                        last_data: frame.data,
                        byte_min: frame.data,
                        byte_max: frame.data,
                        extended: frame.extended,
                    },
                );
            }
        }
    }
    let messages: Vec<FordFiestaMessage> = map.into_values().collect();
    Ok(FordFiestaIndex {
        total_frames: frames.len(),
        message_count: messages.len(),
        messages,
        frames,
    })
}

pub fn load_ford_fiesta_csv(path: &str) -> Result<FordFiestaIndex> {
    let text = read_text(Path::new(path))?;
    parse_ford_fiesta_csv(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{path}: {msg}")),
        other => other,
    })
}

/// Load `ford_fiesta_mk7_can.csv` from `<data_root>/staged/google_sheets/`.
pub fn load_ford_fiesta(data_root: &str) -> Result<FordFiestaIndex> {
    let dir = google_sheets_dir(Path::new(data_root));
    let path = dir.join("ford_fiesta_mk7_can.csv");
    load_ford_fiesta_csv(&path.to_string_lossy())
}

impl FordFiestaIndex {
    pub fn message(&self, id: u32) -> Option<&FordFiestaMessage> {
        self.messages.iter().find(|m| m.id == id)
    }

    pub fn frames_for(&self, id: u32) -> Vec<&FordFiestaFrame> {
        self.frames.iter().filter(|f| f.id == id).collect()
    }

    /// Messages matching an ID filter (`0x4B0`, `4B0`, `4b0`); an empty
    /// filter returns every message. `dlc` matches messages with DLC markers.
    pub fn matching_messages(&self, filter: &str) -> Vec<&FordFiestaMessage> {
        let f = filter.trim().to_lowercase();
        if f.is_empty() {
            return self.messages.iter().collect();
        }
        if f == "dlc" {
            return self.messages.iter().filter(|m| m.dlc_marked_count > 0).collect();
        }
        let wanted = f.strip_prefix("0x").unwrap_or(&f).trim_start_matches('0');
        let wanted_wide = if wanted.is_empty() { "0" } else { wanted };
        self.messages
            .iter()
            .filter(|m| {
                let hex = format!("{:X}", m.id).to_lowercase();
                let padded = format!("{:03X}", m.id).to_lowercase();
                let raw = m.raw_id.to_lowercase();
                if f.starts_with("0x") {
                    raw.contains(&f) || format!("0x{hex}") == f || format!("0x{padded}") == f
                } else {
                    hex.trim_start_matches('0').contains(wanted_wide)
                        || padded.contains(&f)
                        || raw.contains(&f)
                }
            })
            .collect()
    }
}

pub fn ford_fiesta_summary_json(index: &FordFiestaIndex) -> Json {
    Json::Object(vec![
        ("frames".to_string(), Json::Number(index.total_frames as f64)),
        ("messages".to_string(), Json::Number(index.message_count as f64)),
    ])
}

pub fn ford_fiesta_messages_json(index: &FordFiestaIndex, filter: &str) -> Json {
    let msgs = index.matching_messages(filter);
    let arr = msgs
        .iter()
        .map(|m| {
            Json::Object(vec![
                ("id".to_string(), Json::String(format_id(m.id))),
                ("frame_count".to_string(), Json::Number(m.frame_count as f64)),
                (
                    "dlc_marked_count".to_string(),
                    Json::Number(m.dlc_marked_count as f64),
                ),
                (
                    "first_data".to_string(),
                    Json::String(
                        m.first_data
                            .iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(" "),
                    ),
                ),
                (
                    "last_data".to_string(),
                    Json::String(
                        m.last_data
                            .iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(" "),
                    ),
                ),
            ])
        })
        .collect();
    Json::Object(vec![
        ("filter".to_string(), Json::String(filter.to_string())),
        ("count".to_string(), Json::Number(msgs.len() as f64)),
        ("messages".to_string(), Json::Array(arr)),
    ])
}

// ---------------------------------------------------------------------------
// Nissan CAN / EV-CAN workbook
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NissanSheet {
    /// Tab name (filename with `nissan_can__` prefix and `.csv` removed).
    pub tab: String,
    pub file: String,
    /// Header row cells, empty when the tab is a prose/capture note.
    pub header: Vec<String>,
    /// Zero-based record index of the header in the parsed source (if any).
    pub header_index: Option<usize>,
    /// Data rows after the title/header; cells trimmed, ragged rows kept.
    pub rows: Vec<Vec<String>>,
    /// Canonical uppercase hex message/block IDs found in this tab, sorted.
    pub message_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NissanWorkbook {
    pub sheets: Vec<NissanSheet>,
    pub total_tabs: usize,
    pub total_rows: usize,
    /// Sum of per-tab message ID counts (an ID reused across tabs counts in
    /// each tab that documents it).
    pub total_messages: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NissanHit {
    pub tab: String,
    /// Zero-based row index into `NissanSheet::rows`.
    pub row: usize,
    /// Zero-based column index inside that row.
    pub column: usize,
    pub column_name: String,
    /// Canonical message/block ID in scope for the row, if any.
    pub message_id: Option<String>,
    pub text: String,
}

fn extract_nissan_message_ids(
    tab: &str,
    header: &[String],
    rows: &[Vec<String>],
) -> Vec<String> {
    let keys: Vec<String> = header.iter().map(|c| header_key(c)).collect();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    if keys.iter().any(|k| k == "canid") {
        // GreenaGiant_TBC has shifted rows where the CAN ID lands in an
        // earlier column; scanning every cell for a 0x-prefixed hex token
        // recovers all 14 IDs instead of only the aligned subset.
        for row in rows {
            for c in row {
                let s = c.trim();
                if let Some(rest) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                    if let Some(id) = canonical_nissan_id(rest) {
                        ids.insert(id);
                    }
                }
            }
        }
        return ids.into_iter().collect();
    }
    if keys.iter().any(|k| k == "msgid" || k == "messageid") {
        if tab == "Flow" {
            for row in rows {
                let Some(raw) = row.first() else { continue };
                for part in raw.split(',') {
                    let token = part
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_end_matches('?')
                        .trim();
                    if let Some(id) = canonical_nissan_id(token) {
                        ids.insert(id);
                    }
                }
            }
        } else {
            for row in rows {
                let Some(raw) = row.first() else { continue };
                if let Some(id) = canonical_nissan_id(raw) {
                    ids.insert(id);
                }
            }
        }
        return ids.into_iter().collect();
    }
    if keys.iter().any(|k| k == "pid") {
        for row in rows {
            let Some(raw) = row.first() else { continue };
            if let Some(id) = canonical_nissan_id(raw) {
                ids.insert(id);
            }
        }
        return ids.into_iter().collect();
    }
    // Note-style tabs (792-793, 797-79a, 79b-7bb): leading column IDs up to
    // the `index` table.
    for row in rows {
        let Some(raw) = row.first() else { continue };
        let s = raw.trim();
        if s.eq_ignore_ascii_case("index") {
            break;
        }
        if s.is_empty() {
            continue;
        }
        match canonical_nissan_id(s) {
            Some(id) => {
                ids.insert(id);
            }
            None => break,
        }
    }
    ids.into_iter().collect()
}

/// Parse the 11 Nissan `nissan_can__*.csv` tabs from a `staged/google_sheets`
/// directory (or the sheets directory directly).
pub fn load_nissan_can(data_root: &str) -> Result<NissanWorkbook> {
    let dir = google_sheets_dir(Path::new(data_root));
    let files = sorted_files_with_prefix(&dir, "nissan_can__", ".csv")?;
    if files.is_empty() {
        return Err(Error::Protocol(format!(
            "nissan: no nissan_can__*.csv tabs in {}",
            dir.display()
        )));
    }
    let mut sheets = Vec::with_capacity(files.len());
    for path in &files {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let tab = file
            .strip_prefix("nissan_can__")
            .and_then(|s| s.strip_suffix(".csv"))
            .unwrap_or(&file)
            .to_string();
        let text = read_text(path)?;
        let records = parse_csv_records(&text, ',')?;
        let header_index = records.iter().take(8).position(|row| {
            row.iter().any(|c| {
                matches!(
                    header_key(c).as_str(),
                    "msgid" | "messageid" | "pid" | "canid"
                )
            })
        });
        let (header, rows) = if let Some(hi) = header_index {
            let header = records[hi].clone();
            let rows = if hi + 1 < records.len() {
                records[hi + 1..].to_vec()
            } else {
                Vec::new()
            };
            (header, rows)
        } else {
            let mut iter = records.clone();
            if iter
                .first()
                .is_some_and(|r| r.len() == 1 && r[0].contains('='))
            {
                iter.remove(0);
            }
            (Vec::new(), iter)
        };
        let message_ids = extract_nissan_message_ids(&tab, &header, &rows);
        sheets.push(NissanSheet {
            tab,
            file,
            header,
            header_index,
            rows,
            message_ids,
        });
    }
    let total_tabs = sheets.len();
    let total_rows = sheets.iter().map(|s| s.rows.len()).sum();
    let total_messages = sheets.iter().map(|s| s.message_ids.len()).sum();
    Ok(NissanWorkbook {
        sheets,
        total_tabs,
        total_rows,
        total_messages,
    })
}

impl NissanWorkbook {
    pub fn sheet(&self, tab: &str) -> Option<&NissanSheet> {
        self.sheets.iter().find(|s| s.tab == tab)
    }

    /// Case-insensitive substring search over every data cell of every tab.
    /// The row's message ID context is tracked from the first column (except
    /// for the DBC-style TBC tabs where `CAN ID` cells are row-local).
    pub fn search(&self, query: &str) -> Vec<NissanHit> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();
        for sheet in &self.sheets {
            if q.is_empty() {
                // Keep empty-query behavior useful but bounded: every
                // non-empty cell matches "" in ordinary search semantics.
            }
            let keys: Vec<String> = sheet.header.iter().map(|c| header_key(c)).collect();
            let can_id_cols: Vec<usize> = keys
                .iter()
                .enumerate()
                .filter(|(_, k)| k.as_str() == "canid")
                .map(|(i, _)| i)
                .collect();
            let first_col_ids = sheet.header_index.is_some()
                && keys
                    .iter()
                    .any(|k| k == "msgid" || k == "messageid" || k == "pid");
            let mut current: Option<String> = None;
            for (ri, row) in sheet.rows.iter().enumerate() {
                if first_col_ids {
                    if let Some(raw) = row.first() {
                        let s = raw.trim();
                        if sheet.tab == "Flow" {
                            let mut found = None;
                            for part in s.split(',') {
                                let token = part.split(':').next().unwrap_or("").trim().trim_end_matches('?');
                                if let Some(id) = canonical_nissan_id(token) {
                                    found = Some(id);
                                    break;
                                }
                            }
                            if found.is_some() {
                                current = found;
                            }
                        } else if let Some(id) = canonical_nissan_id(s) {
                            current = Some(id);
                        }
                    }
                } else if can_id_cols.is_empty() {
                    // Note-style tabs: leading IDs before the index table.
                    let s = cell(row, 0).trim();
                    if s.eq_ignore_ascii_case("index") {
                        // Stop treating further first-column numbers as IDs.
                        // Keep the last current ID out of scope for index rows
                        // by clearing it only when they are non-ID labels.
                    } else if let Some(id) = canonical_nissan_id(s) {
                        current = Some(id);
                    }
                }
                let row_message = if !can_id_cols.is_empty() {
                    row.iter()
                        .find_map(|c| {
                            let s = c.trim();
                            let rest = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
                            canonical_nissan_id(rest)
                        })
                        .or_else(|| current.clone())
                } else {
                    current.clone()
                };
                for (ci, c) in row.iter().enumerate() {
                    if q.is_empty() && c.trim().is_empty() {
                        continue;
                    }
                    if c.to_lowercase().contains(&q) {
                        hits.push(NissanHit {
                            tab: sheet.tab.clone(),
                            row: ri,
                            column: ci,
                            column_name: sheet.header.get(ci).cloned().unwrap_or_default(),
                            message_id: row_message.clone(),
                            text: c.clone(),
                        });
                    }
                }
            }
        }
        hits
    }
}

pub fn nissan_summary_json(wb: &NissanWorkbook) -> Json {
    let tabs: Vec<Json> = wb
        .sheets
        .iter()
        .map(|s| {
            Json::Object(vec![
                ("tab".to_string(), Json::String(s.tab.clone())),
                ("rows".to_string(), Json::Number(s.rows.len() as f64)),
                (
                    "messages".to_string(),
                    Json::Number(s.message_ids.len() as f64),
                ),
                (
                    "message_ids".to_string(),
                    Json::Array(
                        s.message_ids
                            .iter()
                            .map(|id| Json::String(id.clone()))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();
    Json::Object(vec![
        ("tabs".to_string(), Json::Number(wb.total_tabs as f64)),
        ("rows".to_string(), Json::Number(wb.total_rows as f64)),
        (
            "messages".to_string(),
            Json::Number(wb.total_messages as f64),
        ),
        ("sheets".to_string(), Json::Array(tabs)),
    ])
}

fn nissan_hits_json(hits: &[NissanHit]) -> Json {
    let arr = hits
        .iter()
        .map(|h| {
            Json::Object(vec![
                ("tab".to_string(), Json::String(h.tab.clone())),
                ("row".to_string(), Json::Number(h.row as f64)),
                ("column".to_string(), Json::Number(h.column as f64)),
                ("column_name".to_string(), Json::String(h.column_name.clone())),
                (
                    "message_id".to_string(),
                    h.message_id
                        .clone()
                        .map(Json::String)
                        .unwrap_or(Json::Null),
                ),
                ("text".to_string(), Json::String(h.text.clone())),
            ])
        })
        .collect();
    Json::Object(vec![
        ("count".to_string(), Json::Number(hits.len() as f64)),
        ("matches".to_string(), Json::Array(arr)),
    ])
}

pub fn nissan_search_json(wb: &NissanWorkbook, query: &str) -> Json {
    let hits = wb.search(query);
    let mut out = nissan_hits_json(&hits);
    if let Json::Object(entries) = &mut out {
        entries.insert(0, ("query".to_string(), Json::String(query.to_string())));
    }
    out
}

// ---------------------------------------------------------------------------
// Torque / Car Scanner / VW PID loaders
// ---------------------------------------------------------------------------

/// Re-exported convenience so callers can name the row type without importing
/// `crate::equation`.
pub use crate::equation::TorquePid as CommunityTorquePid;

#[derive(Clone, Debug, PartialEq)]
pub struct CarScannerPid {
    pub id: u32,
    pub name: String,
    pub short_name: String,
    /// Raw command string, e.g. `220104`.
    pub cmd: String,
    /// Raw header string, e.g. `7D1`.
    pub header: String,
    pub equation: String,
    pub unit: u32,
    pub mul: f64,
    pub div: f64,
    pub ofs: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub data_len: u32,
    pub skip_cycles: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElantraCn7 {
    /// Rows accepted from `CN7.csv` by [`parse_torque_pid_csv`] (120 rows;
    /// the other 33 CSV rows have no `ModeAndPID` and are skipped by Torque).
    pub csv: Vec<TorquePid>,
    /// All 139 PIDs from `CN7.csp`.
    pub csp: Vec<CarScannerPid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MebPid {
    pub status: String,
    pub group: String,
    pub name: String,
    pub unit: String,
    pub kind: String,
    pub request_package: String,
    pub atcp: String,
    pub atsh: String,
    pub data_send: String,
    pub response_package: String,
    pub atcra: String,
    pub data_received: String,
    pub calculation: String,
    pub info: String,
    pub tx_id: Option<u32>,
    pub rx_id: Option<u32>,
    pub did: Option<u16>,
    /// Raw bytes after the TX ID in `Request package`
    /// (`03 22 46 5b 55 55 55 55` for the first DC-DC row).
    pub request_bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PidSearchHit {
    pub index: usize,
    pub name: String,
    pub short_name: String,
    pub mode_and_pid: String,
    pub header: String,
    pub units: String,
    pub equation: String,
    pub matched_field: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MebPidHit {
    pub index: usize,
    pub name: String,
    pub group: String,
    pub did: Option<u16>,
    pub tx_id: Option<u32>,
    pub rx_id: Option<u32>,
    pub matched_field: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EupEcu {
    pub ecu: String,
    pub name: String,
    pub tx: Option<u32>,
    pub rx: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EupWiki {
    pub ecus: Vec<EupEcu>,
    pub lines: usize,
}

impl EupWiki {
    pub fn header_pair_count(&self) -> usize {
        self.ecus.iter().filter(|e| e.tx.is_some() && e.rx.is_some()).count()
    }

    pub fn find_ecu(&self, code: &str) -> Option<&EupEcu> {
        self.ecus.iter().find(|e| e.ecu.eq_ignore_ascii_case(code))
    }

    pub fn search(&self, query: &str) -> Vec<&EupEcu> {
        let q = query.trim().to_lowercase();
        self.ecus
            .iter()
            .filter(|e| {
                let hay = format!(
                    "{} {} {} {}",
                    e.ecu,
                    e.name,
                    e.tx.map(format_id).unwrap_or_default(),
                    e.rx.map(format_id).unwrap_or_default()
                )
                .to_lowercase();
                hay.contains(&q)
            })
            .collect()
    }
}

/// Parse a Torque PID CSV whose fields are separated by `delimiter`
/// (comma files go through [`parse_torque_pid_csv`]; semicolon files such as
/// `vw_eup_carscanner.csv` use this helper with the same row rules).
fn parse_torque_pid_delimited(input: &str, delimiter: char) -> Result<Vec<TorquePid>> {
    let records = parse_csv_records(input, delimiter)?;
    let mut out = Vec::new();
    let mut header: Option<Vec<String>> = None;
    for fields in records {
        if fields
            .first()
            .is_some_and(|f| f.starts_with('#') || f.starts_with('~'))
        {
            continue;
        }
        if header.is_none() {
            let keys: Vec<String> = fields.iter().map(|f| header_key(f)).collect();
            if keys.iter().any(|k| k == "name")
                && keys.iter().any(|k| k == "modeandpid")
                && keys.iter().any(|k| k == "equation")
            {
                header = Some(keys);
                continue;
            }
        }
        let standard = [
            "name",
            "shortname",
            "modeandpid",
            "equation",
            "minvalue",
            "maxvalue",
            "units",
            "header",
        ];
        let keys: Vec<&str> = match &header {
            Some(h) => h.iter().map(String::as_str).collect(),
            None => standard.to_vec(),
        };
        let get = |needle: &str| -> &str {
            keys.iter()
                .position(|k| *k == needle)
                .and_then(|i| fields.get(i))
                .map(String::as_str)
                .unwrap_or("")
        };
        let name = get("name").to_string();
        let mode_and_pid = get("modeandpid").to_string();
        let equation = get("equation").to_string();
        if name.is_empty() || mode_and_pid.is_empty() || equation.is_empty() {
            continue;
        }
        let parse_opt = |needle: &str| -> Option<f64> {
            let t = get(needle);
            if t.is_empty() {
                None
            } else {
                t.parse::<f64>().ok()
            }
        };
        out.push(TorquePid {
            name,
            short_name: get("shortname").to_string(),
            mode_and_pid,
            equation,
            min: parse_opt("minvalue"),
            max: parse_opt("maxvalue"),
            units: get("units").to_string(),
            header: get("header").to_string(),
        });
    }
    Ok(out)
}

pub fn parse_eup_pids_csv(input: &str) -> Result<Vec<TorquePid>> {
    parse_torque_pid_delimited(input, ';')
}

/// Parse the Car Scanner UTF-16 JSON export (`CN7.csp`) into PIDs.
pub fn parse_cn7_csp(input: &str) -> Result<Vec<CarScannerPid>> {
    let root = json::parse(input.strip_prefix('\u{feff}').unwrap_or(input))?;
    let arr = root.as_array().ok_or_else(|| {
        Error::Protocol("cn7 csp: expected a JSON array of PID objects".to_string())
    })?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        if item.as_object().is_none() {
            return Err(Error::Protocol(format!(
                "cn7 csp[{idx}]: expected a JSON object"
            )));
        }
        let str_at = |key: &str| -> Option<&str> { item.get(key).and_then(Json::as_str) };
        let num_at = |key: &str| -> Option<f64> { item.get(key).and_then(Json::as_f64) };
        let name = str_at("NM").ok_or_else(|| {
            Error::Protocol(format!("cn7 csp[{idx}]: missing string field NM"))
        })?;
        out.push(CarScannerPid {
            id: num_at("Id").filter(|v| *v >= 0.0).map(|v| v as u32).unwrap_or(0),
            name: name.to_string(),
            short_name: str_at("SNM").unwrap_or("").to_string(),
            cmd: str_at("CMD").unwrap_or("").to_string(),
            header: str_at("HDR").unwrap_or("").to_string(),
            equation: str_at("FR").unwrap_or("").to_string(),
            unit: num_at("UN").filter(|v| *v >= 0.0).map(|v| v as u32).unwrap_or(0),
            mul: num_at("MUL").unwrap_or(1.0),
            div: num_at("DIV").unwrap_or(1.0),
            ofs: num_at("OFS").unwrap_or(0.0),
            min: num_at("MIN"),
            max: num_at("MAX"),
            data_len: num_at("DL").filter(|v| *v >= 0.0).map(|v| v as u32).unwrap_or(0),
            skip_cycles: num_at("SkipCycles")
                .filter(|v| *v >= 0.0)
                .map(|v| v as u32)
                .unwrap_or(0),
        });
    }
    Ok(out)
}

pub fn load_torque_pid_file(path: &str) -> Result<Vec<TorquePid>> {
    let text = read_text(Path::new(path))?;
    parse_torque_pid_csv(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{path}: {msg}")),
        other => other,
    })
}

pub fn load_elantra_cn7_csv(data_root: &str) -> Result<Vec<TorquePid>> {
    let path = Path::new(data_root)
        .join("hyundai")
        .join("elantra-cn7-pids")
        .join("CN7.csv");
    load_torque_pid_file(&path.to_string_lossy())
}

pub fn load_elantra_cn7_csp(data_root: &str) -> Result<Vec<CarScannerPid>> {
    let path = Path::new(data_root)
        .join("hyundai")
        .join("elantra-cn7-pids")
        .join("CN7.csp");
    let text = read_text(&path)?;
    parse_cn7_csp(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{}: {msg}", path.display())),
        other => other,
    })
}

pub fn load_elantra_cn7(data_root: &str) -> Result<ElantraCn7> {
    Ok(ElantraCn7 {
        csv: load_elantra_cn7_csv(data_root)?,
        csp: load_elantra_cn7_csp(data_root)?,
    })
}

pub fn load_gr_yaris_pids(data_root: &str) -> Result<Vec<TorquePid>> {
    let path = Path::new(data_root)
        .join("toyota")
        .join("gr-yaris")
        .join("exportedPIDs.csv");
    load_torque_pid_file(&path.to_string_lossy())
}

pub fn load_simos_pids(data_root: &str) -> Result<Vec<TorquePid>> {
    let path = Path::new(data_root)
        .join("vag")
        .join("mqb-simos-logs")
        .join("exportedPIDs.csv");
    load_torque_pid_file(&path.to_string_lossy())
}

pub fn load_eup_pids(data_root: &str) -> Result<Vec<TorquePid>> {
    let path = Path::new(data_root)
        .join("vag")
        .join("vw_eup_carscanner.csv");
    let text = read_text(&path)?;
    parse_eup_pids_csv(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{}: {msg}", path.display())),
        other => other,
    })
}

/// Parse the MEB UDS PID list (semicolon-separated, BOM, leading comment
/// rows before the `Status;...` header).
pub fn parse_meb_uds_pids_csv(input: &str) -> Result<Vec<MebPid>> {
    let records = parse_csv_records(input, ';')?;
    let header_pos = records.iter().position(|row| {
        row.first().is_some_and(|c| header_key(c) == "status")
            && row.iter().any(|c| header_key(c) == "popularname")
            && row.iter().any(|c| header_key(c) == "requestpackage")
    });
    let Some(header_pos) = header_pos else {
        return Err(Error::Protocol(
            "meb uds csv: missing Status/group/Popular name header".to_string(),
        ));
    };
    let header: Vec<String> = records[header_pos].iter().map(|c| header_key(c)).collect();
    let col = |name: &str| -> Option<usize> { header.iter().position(|k| k == name) };
    let req_col = col("requestpackage").unwrap();
    let name_col = col("popularname").unwrap();
    let status_col = col("status").unwrap();
    let group_col = col("group");
    let unit_col = col("unit");
    let kind_col = col("type");
    let atcp_col = col("atcp");
    let atsh_col = col("atsh");
    let data_send_col = col("datasend");
    let response_col = col("responsepackage");
    let atcra_col = col("atcra");
    let data_recv_col = col("datareceived");
    let calc_col = col("calculation");
    let info_col = col("info");

    let mut out = Vec::new();
    for (offset, raw) in records.iter().enumerate().skip(header_pos + 1) {
        let row = pad_row(raw.clone(), header.len());
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        let name = cell(&row, name_col).trim().to_string();
        if name.is_empty() {
            return Err(Error::Protocol(format!(
                "meb uds csv row {}: missing Popular name",
                offset + 1
            )));
        }
        let get = |idx: Option<usize>| -> String {
            idx.map(|i| cell(&row, i).trim().to_string()).unwrap_or_default()
        };
        let request_package = cell(&row, req_col).trim().to_string();
        let (tx_id, request_bytes, did) = if request_package.is_empty() {
            (None, Vec::new(), None)
        } else {
            let tokens: Vec<&str> = request_package.split_whitespace().collect();
            let tx = parse_hex_u32_token(tokens[0]).ok_or_else(|| {
                Error::Protocol(format!(
                    "meb uds csv row {}: invalid Request package CAN id '{}'",
                    offset + 1,
                    tokens[0]
                ))
            })?;
            if tokens.len() == 1 {
                return Err(Error::Protocol(format!(
                    "meb uds csv row {}: Request package has no payload bytes",
                    offset + 1
                )));
            }
            let mut bytes = Vec::with_capacity(tokens.len() - 1);
            for token in &tokens[1..] {
                let byte = parse_hex_u8_token(token).ok_or_else(|| {
                    Error::Protocol(format!(
                        "meb uds csv row {}: invalid request byte '{}'",
                        offset + 1,
                        token
                    ))
                })?;
                bytes.push(byte);
            }
            let did = if bytes.len() >= 4 && bytes[1] == 0x22 {
                Some(u16::from_be_bytes([bytes[2], bytes[3]]))
            } else {
                None
            };
            (Some(tx), bytes, did)
        };
        let response_package = get(response_col);
        let atcra = get(atcra_col);
        let rx_id = response_package
            .split_whitespace()
            .next()
            .and_then(parse_hex_u32_token)
            .or_else(|| parse_hex_u32_token(&atcra));
        out.push(MebPid {
            status: get(Some(status_col)),
            group: get(group_col),
            name,
            unit: get(unit_col),
            kind: get(kind_col),
            request_package,
            atcp: get(atcp_col),
            atsh: get(atsh_col),
            data_send: get(data_send_col),
            response_package,
            atcra,
            data_received: get(data_recv_col),
            calculation: get(calc_col),
            info: get(info_col),
            tx_id,
            rx_id,
            did,
            request_bytes,
        });
    }
    Ok(out)
}

pub fn load_meb_uds_pids(data_root: &str) -> Result<Vec<MebPid>> {
    let path = Path::new(data_root)
        .join("vag")
        .join("meb-ev-can")
        .join("VW MEB UDS PIDs list.csv");
    let text = read_text(&path)?;
    parse_meb_uds_pids_csv(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{}: {msg}", path.display())),
        other => other,
    })
}

/// Extract the UDS DID from a `ModeAndPID`/`CMD` string such as `0x220104`
/// (`0x22` service + 2-byte DID -> `0x0104`). Non-`0x22` commands return
/// `None`.
pub fn parsed_uds_did(raw: &str) -> Option<u16> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = [
        u8::from_str_radix(&s[0..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
    ];
    if bytes[0] == 0x22 {
        Some(u16::from_be_bytes([bytes[1], bytes[2]]))
    } else {
        None
    }
}

pub fn torque_pid_did(pid: &TorquePid) -> Option<u16> {
    parsed_uds_did(&pid.mode_and_pid)
}

pub fn torque_pid_header_id(pid: &TorquePid) -> Option<u32> {
    parse_hex_u32_token(&pid.header)
}

fn pid_search_hit(fields: &[(&'static str, &str)], q: &str) -> Option<&'static str> {
    fields
        .iter()
        .find(|(_, value)| value.to_lowercase().contains(q))
        .map(|(name, _)| *name)
}

/// Case-insensitive search across name, short name, ModeAndPID, equation,
/// units and header. Empty query returns every row.
pub fn search_torque_pids(pids: &[TorquePid], query: &str) -> Vec<PidSearchHit> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (index, pid) in pids.iter().enumerate() {
        let fields = [
            ("name", pid.name.as_str()),
            ("short_name", pid.short_name.as_str()),
            ("mode_and_pid", pid.mode_and_pid.as_str()),
            ("equation", pid.equation.as_str()),
            ("units", pid.units.as_str()),
            ("header", pid.header.as_str()),
        ];
        if let Some(matched_field) = pid_search_hit(&fields, &q) {
            out.push(PidSearchHit {
                index,
                name: pid.name.clone(),
                short_name: pid.short_name.clone(),
                mode_and_pid: pid.mode_and_pid.clone(),
                header: pid.header.clone(),
                units: pid.units.clone(),
                equation: pid.equation.clone(),
                matched_field,
            });
        }
    }
    out
}

pub fn search_car_scanner_pids(pids: &[CarScannerPid], query: &str) -> Vec<PidSearchHit> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (index, pid) in pids.iter().enumerate() {
        let unit = pid.unit.to_string();
        let fields = [
            ("name", pid.name.as_str()),
            ("short_name", pid.short_name.as_str()),
            ("mode_and_pid", pid.cmd.as_str()),
            ("equation", pid.equation.as_str()),
            ("units", unit.as_str()),
            ("header", pid.header.as_str()),
        ];
        if let Some(matched_field) = pid_search_hit(&fields, &q) {
            out.push(PidSearchHit {
                index,
                name: pid.name.clone(),
                short_name: pid.short_name.clone(),
                mode_and_pid: pid.cmd.clone(),
                header: pid.header.clone(),
                units: pid.unit.to_string(),
                equation: pid.equation.clone(),
                matched_field,
            });
        }
    }
    out
}

pub fn search_meb_pids(pids: &[MebPid], query: &str) -> Vec<MebPidHit> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (index, pid) in pids.iter().enumerate() {
        let fields = [
            ("name", pid.name.as_str()),
            ("group", pid.group.as_str()),
            ("unit", pid.unit.as_str()),
            ("status", pid.status.as_str()),
            ("kind", pid.kind.as_str()),
            ("request_package", pid.request_package.as_str()),
            ("atsh", pid.atsh.as_str()),
            ("data_send", pid.data_send.as_str()),
            ("response_package", pid.response_package.as_str()),
            ("atcra", pid.atcra.as_str()),
            ("calculation", pid.calculation.as_str()),
            ("info", pid.info.as_str()),
        ];
        if let Some(matched_field) = pid_search_hit(&fields, &q) {
            out.push(MebPidHit {
                index,
                name: pid.name.clone(),
                group: pid.group.clone(),
                did: pid.did,
                tx_id: pid.tx_id,
                rx_id: pid.rx_id,
                matched_field,
            });
        }
    }
    out
}

fn pids_search_hit_json(hit: &PidSearchHit) -> Json {
    Json::Object(vec![
        ("index".to_string(), Json::Number(hit.index as f64)),
        ("name".to_string(), Json::String(hit.name.clone())),
        ("short_name".to_string(), Json::String(hit.short_name.clone())),
        (
            "mode_and_pid".to_string(),
            Json::String(hit.mode_and_pid.clone()),
        ),
        ("header".to_string(), Json::String(hit.header.clone())),
        ("units".to_string(), Json::String(hit.units.clone())),
        ("equation".to_string(), Json::String(hit.equation.clone())),
        (
            "matched_field".to_string(),
            Json::String(hit.matched_field.to_string()),
        ),
    ])
}

fn meb_hit_json(hit: &MebPidHit) -> Json {
    Json::Object(vec![
        ("index".to_string(), Json::Number(hit.index as f64)),
        ("name".to_string(), Json::String(hit.name.clone())),
        ("group".to_string(), Json::String(hit.group.clone())),
        (
            "did".to_string(),
            hit.did.map(|d| Json::String(format!("0x{d:04X}"))).unwrap_or(Json::Null),
        ),
        (
            "tx_id".to_string(),
            hit.tx_id.map(|id| Json::String(format_id(id))).unwrap_or(Json::Null),
        ),
        (
            "rx_id".to_string(),
            hit.rx_id.map(|id| Json::String(format_id(id))).unwrap_or(Json::Null),
        ),
        (
            "matched_field".to_string(),
            Json::String(hit.matched_field.to_string()),
        ),
    ])
}

fn pids_hits_json(hits: &[PidSearchHit]) -> Json {
    let arr: Vec<Json> = hits.iter().map(pids_search_hit_json).collect();
    Json::Object(vec![
        ("count".to_string(), Json::Number(hits.len() as f64)),
        ("matches".to_string(), Json::Array(arr)),
    ])
}

fn meb_hits_json(hits: &[MebPidHit]) -> Json {
    let arr: Vec<Json> = hits.iter().map(meb_hit_json).collect();
    Json::Object(vec![
        ("count".to_string(), Json::Number(hits.len() as f64)),
        ("matches".to_string(), Json::Array(arr)),
    ])
}

fn eup_ecu_json(ecu: &EupEcu) -> Json {
    Json::Object(vec![
        ("ecu".to_string(), Json::String(ecu.ecu.clone())),
        ("name".to_string(), Json::String(ecu.name.clone())),
        (
            "tx".to_string(),
            ecu.tx.map(|id| Json::String(format_id(id))).unwrap_or(Json::Null),
        ),
        (
            "rx".to_string(),
            ecu.rx.map(|id| Json::String(format_id(id))).unwrap_or(Json::Null),
        ),
    ])
}

fn eup_wiki_hits_json(ecus: &[&EupEcu]) -> Json {
    Json::Object(vec![
        ("count".to_string(), Json::Number(ecus.len() as f64)),
        (
            "matches".to_string(),
            Json::Array(ecus.iter().map(|e| eup_ecu_json(e)).collect()),
        ),
    ])
}

/// Parse the GoingElectric VW e-Up wiki text (ECU header list).
pub fn parse_eup_wiki(input: &str) -> Result<EupWiki> {
    let lines = input.lines().count();
    let mut seen: BTreeMap<String, EupEcu> = BTreeMap::new();
    for raw in input.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix("Steuergerät ") else {
            continue;
        };
        let mut parts = rest.splitn(2, char::is_whitespace);
        let Some(code_raw) = parts.next() else { continue };
        let code = code_raw.trim().trim_end_matches(':').to_ascii_uppercase();
        if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let tail = parts.next().unwrap_or("").trim();
        let (tx, rx, name) = if let Some(start) = tail.find("(header ") {
            let header_part = &tail[start + "(header ".len()..];
            let Some(end) = header_part.find(')') else {
                continue;
            };
            let pair = &header_part[..end];
            let Some((a, b)) = pair.split_once('/') else {
                continue;
            };
            let tx = parse_hex_u32_token(a);
            let rx = parse_hex_u32_token(b);
            let name = header_part[end + 1..]
                .trim()
                .trim_start_matches(':')
                .trim()
                .to_string();
            (tx, rx, name)
        } else {
            let name = tail.trim_start_matches(':').trim().to_string();
            (None, None, name)
        };
        seen.entry(code.clone()).or_insert(EupEcu {
            ecu: code,
            name,
            tx,
            rx,
        });
    }
    Ok(EupWiki {
        ecus: seen.into_values().collect(),
        lines,
    })
}

pub fn load_eup_wiki(data_root: &str) -> Result<EupWiki> {
    let path = Path::new(data_root)
        .join("vag")
        .join("goingelectric_eup_wiki.txt");
    let text = read_text(&path)?;
    parse_eup_wiki(&text)
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolvoP3 {
    pub main: Vec<TorquePid>,
    pub book: Vec<TorquePid>,
}

pub fn load_volvo_p3(data_root: &str) -> Result<VolvoP3> {
    let dir = google_sheets_dir(Path::new(data_root));
    let main = load_torque_pid_file(&dir.join("volvo_p3_pids.csv").to_string_lossy())?;
    let files = sorted_files_with_prefix(&dir, "volvo_p3_pids__", ".csv")?;
    let book = match files.first() {
        Some(path) => load_torque_pid_file(&path.to_string_lossy())?,
        None => Vec::new(),
    };
    Ok(VolvoP3 { main, book })
}

// ---------------------------------------------------------------------------
// Hyundai Tiburon SIMK4x DBC support (same lane source)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct DbcSignal {
    pub name: String,
    pub start_bit: u32,
    pub length: u32,
    pub byte_order: char,
    pub signed: bool,
    pub factor: f64,
    pub offset: f64,
    pub min: f64,
    pub max: f64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DbcMessage {
    pub id: u32,
    pub name: String,
    pub dlc: usize,
    pub transmitter: String,
    pub signals: Vec<DbcSignal>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TiburonDbc {
    pub messages: Vec<DbcMessage>,
    pub signal_count: usize,
}

fn parse_dbc_signal(line: &str) -> Result<DbcSignal> {
    // SG_ N_ENG : 16|16@1+ (0.15625,0) [0|10000] "rpm" Vector__XXX
    let rest = line
        .trim()
        .strip_prefix("SG_ ")
        .ok_or_else(|| Error::Protocol(format!("dbc: invalid signal line '{line}'")))?;
    let (name_part, spec) = rest
        .split_once(':')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal missing ':' in '{line}'")))?;
    let name = name_part.trim().to_string();
    let spec = spec.trim();
    let (bit_part, after_bits) = spec
        .split_once('@')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing '@'")))?;
    let (start_raw, length_raw) = bit_part
        .split_once('|')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing '|'")))?;
    let start_bit = start_raw
        .trim()
        .parse::<u32>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad start bit")))?;
    let length = length_raw
        .trim()
        .parse::<u32>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad length")))?;
    let mut chars = after_bits.chars();
    let byte_order = chars
        .next()
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing byte order")))?;
    let sign = chars
        .next()
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing sign")))?;
    let signed = match sign {
        '+' => false,
        '-' => true,
        _ => return Err(Error::Protocol(format!("dbc: signal {name} bad sign '{sign}'"))),
    };
    let after_sign = chars.as_str().trim();
    let after_scale = after_sign
        .strip_prefix('(')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing scale")))?;
    let (scale_raw, after_scale) = after_scale
        .split_once(')')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} unclosed scale")))?;
    let (factor_raw, offset_raw) = scale_raw
        .split_once(',')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} bad scale")))?;
    let factor = factor_raw
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad factor")))?;
    let offset = offset_raw
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad offset")))?;
    let after_scale = after_scale.trim();
    let after_range = after_scale
        .strip_prefix('[')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} missing range")))?;
    let (range_raw, after_range) = after_range
        .split_once(']')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} unclosed range")))?;
    let (min_raw, max_raw) = range_raw
        .split_once('|')
        .ok_or_else(|| Error::Protocol(format!("dbc: signal {name} bad range")))?;
    let min = min_raw
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad min")))?;
    let max = max_raw
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Protocol(format!("dbc: signal {name} bad max")))?;
    let after_range = after_range.trim_start();
    let unit = if let Some(stripped) = after_range.strip_prefix('"') {
        stripped
            .split_once('"')
            .map(|(u, _)| u.to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };
    Ok(DbcSignal {
        name,
        start_bit,
        length,
        byte_order,
        signed,
        factor,
        offset,
        min,
        max,
        unit,
    })
}

/// Parse the Tiburon SIMK4x DBC (`BO_` messages and `SG_` signals).
pub fn parse_tiburon_dbc(input: &str) -> Result<TiburonDbc> {
    let mut messages: Vec<DbcMessage> = Vec::new();
    for (idx, raw) in input.lines().enumerate() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("BO_ ") {
            let (id_raw, after_id) = rest.split_once(' ').ok_or_else(|| {
                Error::Protocol(format!("dbc line {}: malformed BO_", idx + 1))
            })?;
            let id = id_raw.parse::<u32>().map_err(|_| {
                Error::Protocol(format!("dbc line {}: bad message id '{id_raw}'", idx + 1))
            })?;
            let (name_raw, after_name) = after_id.split_once(':').ok_or_else(|| {
                Error::Protocol(format!("dbc line {}: BO_ missing ':'", idx + 1))
            })?;
            let mut tail = after_name.split_whitespace();
            let dlc = tail
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .ok_or_else(|| {
                    Error::Protocol(format!("dbc line {}: bad DLC", idx + 1))
                })?;
            let transmitter = tail.next().unwrap_or("").to_string();
            messages.push(DbcMessage {
                id,
                name: name_raw.trim().to_string(),
                dlc,
                transmitter,
                signals: Vec::new(),
            });
        } else if raw.trim_start().starts_with("SG_ ") {
            let signal = parse_dbc_signal(raw)?;
            let message = messages.last_mut().ok_or_else(|| {
                Error::Protocol(format!("dbc line {}: signal before BO_", idx + 1))
            })?;
            message.signals.push(signal);
        }
    }
    let signal_count = messages.iter().map(|m| m.signals.len()).sum();
    Ok(TiburonDbc {
        messages,
        signal_count,
    })
}

pub fn load_tiburon_dbc(data_root: &str) -> Result<TiburonDbc> {
    let path = Path::new(data_root).join("hyundai").join("Tiburon_SIMK4x.dbc");
    let text = read_text(&path)?;
    parse_tiburon_dbc(&text).map_err(|err| match err {
        Error::Protocol(msg) => Error::Protocol(format!("{}: {msg}", path.display())),
        other => other,
    })
}

// ---------------------------------------------------------------------------
// Aggregate PID sources, summary and search JSON
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct PidSources {
    pub elantra: ElantraCn7,
    pub gr_yaris: Vec<TorquePid>,
    pub meb: Vec<MebPid>,
    pub simos: Vec<TorquePid>,
    pub eup: Vec<TorquePid>,
    pub eup_wiki: EupWiki,
    pub volvo_p3: VolvoP3,
    pub tiburon: TiburonDbc,
}

pub fn load_pid_sources(data_root: &str) -> Result<PidSources> {
    Ok(PidSources {
        elantra: load_elantra_cn7(data_root)?,
        gr_yaris: load_gr_yaris_pids(data_root)?,
        meb: load_meb_uds_pids(data_root)?,
        simos: load_simos_pids(data_root)?,
        eup: load_eup_pids(data_root)?,
        eup_wiki: load_eup_wiki(data_root)?,
        volvo_p3: load_volvo_p3(data_root)?,
        tiburon: load_tiburon_dbc(data_root)?,
    })
}

impl PidSources {
    pub fn summary_json(&self) -> Json {
        let mut status_counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut dids: BTreeSet<u16> = BTreeSet::new();
        let mut requests = 0usize;
        let mut with_rx = 0usize;
        for p in &self.meb {
            *status_counts.entry(p.status.as_str()).or_default() += 1;
            if let Some(did) = p.did {
                dids.insert(did);
                requests += 1;
            }
            if p.rx_id.is_some() {
                with_rx += 1;
            }
        }
        let status_obj = Json::Object(
            status_counts
                .iter()
                .map(|(k, v)| (k.to_string(), Json::Number(*v as f64)))
                .collect(),
        );
        Json::Object(vec![
            (
                "elantra_cn7".to_string(),
                Json::Object(vec![
                    ("csv_pids".to_string(), Json::Number(self.elantra.csv.len() as f64)),
                    ("csp_pids".to_string(), Json::Number(self.elantra.csp.len() as f64)),
                ]),
            ),
            (
                "gr_yaris".to_string(),
                Json::Object(vec![(
                    "pids".to_string(),
                    Json::Number(self.gr_yaris.len() as f64),
                )]),
            ),
            (
                "vw_meb".to_string(),
                Json::Object(vec![
                    ("entries".to_string(), Json::Number(self.meb.len() as f64)),
                    ("requests".to_string(), Json::Number(requests as f64)),
                    ("with_rx".to_string(), Json::Number(with_rx as f64)),
                    ("distinct_dids".to_string(), Json::Number(dids.len() as f64)),
                    ("status_counts".to_string(), status_obj),
                ]),
            ),
            (
                "vw_simos".to_string(),
                Json::Object(vec![(
                    "pids".to_string(),
                    Json::Number(self.simos.len() as f64),
                )]),
            ),
            (
                "vw_eup".to_string(),
                Json::Object(vec![
                    ("pids".to_string(), Json::Number(self.eup.len() as f64)),
                    (
                        "wiki_ecus".to_string(),
                        Json::Number(self.eup_wiki.ecus.len() as f64),
                    ),
                    (
                        "wiki_header_pairs".to_string(),
                        Json::Number(self.eup_wiki.header_pair_count() as f64),
                    ),
                ]),
            ),
            (
                "volvo_p3".to_string(),
                Json::Object(vec![
                    ("main_pids".to_string(), Json::Number(self.volvo_p3.main.len() as f64)),
                    ("book_pids".to_string(), Json::Number(self.volvo_p3.book.len() as f64)),
                ]),
            ),
            (
                "tiburon_dbc".to_string(),
                Json::Object(vec![
                    ("messages".to_string(), Json::Number(self.tiburon.messages.len() as f64)),
                    (
                        "signals".to_string(),
                        Json::Number(self.tiburon.signal_count as f64),
                    ),
                ]),
            ),
        ])
    }

    pub fn search_json(&self, query: &str) -> Json {
        let elantra_csv = search_torque_pids(&self.elantra.csv, query);
        let elantra_csp = search_car_scanner_pids(&self.elantra.csp, query);
        let gr = search_torque_pids(&self.gr_yaris, query);
        let meb = search_meb_pids(&self.meb, query);
        let simos = search_torque_pids(&self.simos, query);
        let eup = search_torque_pids(&self.eup, query);
        let wiki = self.eup_wiki.search(query);
        let volvo_main = search_torque_pids(&self.volvo_p3.main, query);
        let volvo_book = search_torque_pids(&self.volvo_p3.book, query);
        let total = elantra_csv.len()
            + elantra_csp.len()
            + gr.len()
            + meb.len()
            + simos.len()
            + eup.len()
            + wiki.len()
            + volvo_main.len()
            + volvo_book.len();
        Json::Object(vec![
            ("query".to_string(), Json::String(query.to_string())),
            ("total_matches".to_string(), Json::Number(total as f64)),
            ("elantra_csv".to_string(), pids_hits_json(&elantra_csv)),
            ("elantra_csp".to_string(), pids_hits_json(&elantra_csp)),
            ("gr_yaris".to_string(), pids_hits_json(&gr)),
            ("vw_meb".to_string(), meb_hits_json(&meb)),
            ("vw_simos".to_string(), pids_hits_json(&simos)),
            ("vw_eup".to_string(), pids_hits_json(&eup)),
            ("vw_eup_wiki".to_string(), eup_wiki_hits_json(&wiki)),
            ("volvo_p3_main".to_string(), pids_hits_json(&volvo_main)),
            ("volvo_p3_book".to_string(), pids_hits_json(&volvo_book)),
        ])
    }

    pub fn tiburon_search(&self, query: &str) -> Vec<(u32, String, String)> {
        let q = query.trim().to_lowercase();
        let mut out = Vec::new();
        for msg in &self.tiburon.messages {
            if msg.name.to_lowercase().contains(&q)
                || format!("{}", msg.id).contains(&q)
                || format!("{:X}", msg.id).to_lowercase().contains(&q)
            {
                out.push((msg.id, msg.name.clone(), "message".to_string()));
            }
            for sig in &msg.signals {
                if sig.name.to_lowercase().contains(&q) {
                    out.push((msg.id, sig.name.clone(), "signal".to_string()));
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommunitySheets {
    pub gmlan: GmlanBible,
    pub ford: FordFiestaIndex,
    pub nissan: NissanWorkbook,
    pub pids: PidSources,
}

/// Load every source in the `community-sheets` lane (GMLAN, Ford, Nissan and
/// all PID/DBC sheets). Takes the `data/` root directory.
pub fn load_community_sheets(data_root: &str) -> Result<CommunitySheets> {
    Ok(CommunitySheets {
        gmlan: load_gmlan_bible(data_root)?,
        ford: load_ford_fiesta(data_root)?,
        nissan: load_nissan_can(data_root)?,
        pids: load_pid_sources(data_root)?,
    })
}

impl CommunitySheets {
    pub fn summary_json(&self) -> Json {
        Json::Object(vec![
            ("gmlan".to_string(), gmlan_summary_json(&self.gmlan)),
            ("ford_fiesta".to_string(), ford_fiesta_summary_json(&self.ford)),
            ("nissan".to_string(), nissan_summary_json(&self.nissan)),
            ("pids".to_string(), self.pids.summary_json()),
        ])
    }

    pub fn search_json(&self, query: &str) -> Json {
        let gmlan_hits = self.gmlan.search(query);
        let gmlan = gmlan_hits_json(&gmlan_hits);
        let nissan_hits = self.nissan.search(query);
        let nissan = nissan_hits_json(&nissan_hits);
        let pids = self.pids.search_json(query);
        let pids_count = pids.get("total_matches").and_then(Json::as_f64).unwrap_or(0.0) as usize;
        Json::Object(vec![
            ("query".to_string(), Json::String(query.to_string())),
            (
                "total_matches".to_string(),
                Json::Number((gmlan_hits.len() + nissan_hits.len() + pids_count) as f64),
            ),
            ("gmlan".to_string(), gmlan),
            ("nissan".to_string(), nissan),
            ("pids".to_string(), pids),
        ])
    }
}

/// Summary JSON for all community-sheets sources.
pub fn community_sheets_summary_json(data_root: &str) -> Result<Json> {
    Ok(load_community_sheets(data_root)?.summary_json())
}

/// Unified search JSON over GMLAN references, Nissan cells and PID sheets.
pub fn community_sheets_search_json(data_root: &str, query: &str) -> Result<Json> {
    Ok(load_community_sheets(data_root)?.search_json(query))
}

/// Summary JSON for the PID/DBC subset only.
pub fn pids_summary_json(data_root: &str) -> Result<Json> {
    Ok(load_pid_sources(data_root)?.summary_json())
}

/// Search JSON for one PID brand: `hyundai`/`elantra`, `toyota`/`gr-yaris`,
/// `meb`, `simos`, `eup`/`e-up`, or `all`/empty for every PID source.
pub fn pids_search_json(data_root: &str, brand: &str, filter: &str) -> Result<Json> {
    let sources = load_pid_sources(data_root)?;
    let brand_key = brand.trim().to_lowercase();
    let section_matches = |name: &str, hits: &[PidSearchHit]| -> Vec<Json> {
        hits.iter()
            .map(|h| {
                let mut base = pids_search_hit_json(h);
                if let Json::Object(entries) = &mut base {
                    entries.insert(0, ("source".to_string(), Json::String(name.to_string())));
                }
                base
            })
            .collect()
    };
    let meb_matches = |hits: &[MebPidHit]| -> Vec<Json> {
        hits.iter()
            .map(|h| {
                let mut base = meb_hit_json(h);
                if let Json::Object(entries) = &mut base {
                    entries.insert(0, ("source".to_string(), Json::String("vw_meb".to_string())));
                }
                base
            })
            .collect()
    };
    let wiki_matches = |ecus: Vec<&EupEcu>| -> Vec<Json> {
        ecus.into_iter()
            .map(|e| {
                let mut base = eup_ecu_json(e);
                if let Json::Object(entries) = &mut base {
                    entries.insert(0, ("source".to_string(), Json::String("vw_eup_wiki".to_string())));
                }
                base
            })
            .collect()
    };

    let mut matches: Vec<Json> = Vec::new();
    let mut searched: Vec<String> = Vec::new();
    let include = |kind: &str, brand_key: &str| -> bool {
        match brand_key {
            "" | "all" | "*" => true,
            "hyundai" | "elantra" | "cn7" => kind == "hyundai",
            "toyota" | "gr-yaris" | "gr_yaris" | "yaris" => kind == "toyota",
            "meb" | "vw-meb" | "vw_meb" => kind == "meb",
            "simos" | "mqb" | "vw-simos" => kind == "simos",
            "eup" | "e-up" | "vw-eup" => kind == "eup",
            _ => false,
        }
    };
    let known = matches!(
        brand_key.as_str(),
        "" | "all"
            | "*"
            | "hyundai"
            | "elantra"
            | "cn7"
            | "toyota"
            | "gr-yaris"
            | "gr_yaris"
            | "yaris"
            | "meb"
            | "vw-meb"
            | "vw_meb"
            | "simos"
            | "mqb"
            | "vw-simos"
            | "eup"
            | "e-up"
            | "vw-eup"
    );
    if !known {
        return Err(Error::Protocol(format!(
            "unknown PID brand '{brand}' (expected hyundai, toyota, meb, simos, eup or all)"
        )));
    }
    if include("hyundai", &brand_key) {
        searched.push("elantra_cn7".to_string());
        matches.extend(section_matches(
            "elantra_cn7_csv",
            &search_torque_pids(&sources.elantra.csv, filter),
        ));
        matches.extend(section_matches(
            "elantra_cn7_csp",
            &search_car_scanner_pids(&sources.elantra.csp, filter),
        ));
    }
    if include("toyota", &brand_key) {
        searched.push("gr_yaris".to_string());
        matches.extend(section_matches(
            "gr_yaris",
            &search_torque_pids(&sources.gr_yaris, filter),
        ));
    }
    if include("meb", &brand_key) {
        searched.push("vw_meb".to_string());
        matches.extend(meb_matches(&search_meb_pids(&sources.meb, filter)));
    }
    if include("simos", &brand_key) {
        searched.push("vw_simos".to_string());
        matches.extend(section_matches(
            "vw_simos",
            &search_torque_pids(&sources.simos, filter),
        ));
    }
    if include("eup", &brand_key) {
        searched.push("vw_eup".to_string());
        matches.extend(section_matches(
            "vw_eup",
            &search_torque_pids(&sources.eup, filter),
        ));
        searched.push("vw_eup_wiki".to_string());
        matches.extend(wiki_matches(sources.eup_wiki.search(filter)));
    }
    Ok(Json::Object(vec![
        ("brand".to_string(), Json::String(brand.to_string())),
        ("filter".to_string(), Json::String(filter.to_string())),
        ("searched".to_string(), Json::Array(searched.into_iter().map(Json::String).collect())),
        ("count".to_string(), Json::Number(matches.len() as f64)),
        ("matches".to_string(), Json::Array(matches)),
    ]))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands;
    use crate::ddt4all_ecu::{simulate_read_did, EcuDatabase, ImportedTransport};
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::path::PathBuf;

    fn data_root() -> Option<PathBuf> {
        for base in ["data", "../../data", "../data"] {
            let p = Path::new(base);
            if p.join("staged").join("google_sheets").is_dir()
                && p.join("hyundai").join("elantra-cn7-pids").join("CN7.csv").is_file()
            {
                return Some(p.to_path_buf());
            }
        }
        None
    }

    fn root_str() -> Option<String> {
        data_root().map(|p| p.to_string_lossy().to_string())
    }

    fn field<'a>(json: &'a Json, key: &str) -> &'a Json {
        json.get(key).unwrap_or_else(|| panic!("missing JSON key {key}"))
    }

    #[test]
    fn csv_parser_handles_bom_quotes_multiline_and_errors() {
        let text = "\u{feff}Name,Note,Value\r\n\"a,b\",\"line1\nline2 \"\"q\"\"\",1\n\n,\"trailing, empty\",2\n";
        let rows = parse_csv_records(text, ',').unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], vec!["Name", "Note", "Value"]);
        assert_eq!(rows[1][0], "a,b");
        assert_eq!(rows[1][1], "line1\nline2 \"q\"");
        assert_eq!(rows[1][2], "1");
        assert_eq!(rows[2], vec!["", "trailing, empty", "2"]);

        // Ragged rows stay ragged; semicolon delimiter keeps commas inside.
        let semi = parse_csv_records("a;b,c;d\n1;2\n", ';').unwrap();
        assert_eq!(semi, vec![vec!["a", "b,c", "d"], vec!["1", "2"]]);

        assert!(matches!(
            parse_csv_records("a,\"unterminated\n", ','),
            Err(Error::Protocol(_))
        ));
        assert!(parse_csv_records("", ',').unwrap().is_empty());
        assert!(matches!(
            decode_text(&[0xFF, 0xFE, 0x41]),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn gmlan_bible_real_data_counts_layouts_and_search() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let bible = load_gmlan_bible(&root).unwrap();
        let counts = bible.counts();
        assert_eq!(counts.tabs, 31);
        assert_eq!(counts.total_rows, 1403);
        assert_eq!(counts.reference_tabs, 9);
        assert_eq!(counts.reference_rows, 460);
        assert_eq!(counts.message_tabs, 22);
        assert_eq!(counts.message_rows, 943);
        assert_eq!(bible.request_ids.len(), 34);
        assert_eq!(bible.arbitration_ids.len(), 164);
        assert_eq!(bible.ecu_ids.len(), 26);
        assert_eq!(bible.layout_11.len(), 4);
        assert_eq!(bible.layout_29.len(), 27);

        for tab in [
            "11Bit_Header_Layout",
            "11Bit_Request_IDs",
            "29Bit_Arbitration_IDs",
            "29Bit_ECU_IDs",
            "29Bit_Header_Layout",
            "Data_Packet_Bitmap",
            "Changelog",
            "Contents",
            "Disclaimer",
            "_53_55_56__Onstar",
            "004_-_RFA_Functions",
        ] {
            assert!(bible.tab(tab).is_some(), "missing GMLAN tab {tab}");
        }
        assert_eq!(bible.tab("11Bit_Request_IDs").unwrap().rows.len(), 181);
        assert_eq!(bible.tab("29Bit_Arbitration_IDs").unwrap().rows.len(), 165);

        // 11-bit request IDs.
        let diag = bible.find_request_id("102").unwrap();
        assert_eq!(diag.description, "Diagnostic request");
        assert_eq!(diag.source, "(Any)");
        assert_eq!(diag.destination, "Any node(s) listening for this header");
        assert_eq!(diag.numeric, Some(0x102));
        let ext = bible.find_request_id("0x7df").unwrap();
        assert_eq!(ext.header, "7DF");
        assert_eq!(ext.numeric, Some(0x7DF));
        assert!(ext.description.contains("External OBD test equipment"));
        let range = bible.find_request_id("621 - 63F").unwrap();
        assert_eq!(range.numeric, None);

        // 29-bit arbitration IDs.
        assert_eq!(bible.arbitration_ids[0].description, "SYSTEM_POWER_MODE");
        assert_eq!(bible.arbitration_ids[0].arb_id, "0x1");
        assert_eq!(bible.arbitration_ids[0].arb_id_value, Some(0x1));
        assert_eq!(bible.arbitration_ids[0].header_3_msb_value, Some(0x100020));
        let swa = bible.find_arbitration_id("0x5b").unwrap();
        assert_eq!(swa.description, "STEERING_WHEEL_ANGLE");
        assert_eq!(swa.header_3_msb, "0C0B60");
        let bcast = bible.find_arbitration_id("1FFF").unwrap();
        assert_eq!(bcast.description, "BROADCAST_PRESENCE");
        assert_eq!(bcast.header_3_msb, "0FFFE0");
        assert_eq!(bible.arbitration_ids.last().unwrap().arb_id, "0x1FFF");

        // 29-bit ECU ID ranges.
        assert_eq!(bible.ecu_ids[0].category_range, "00-1F");
        assert_eq!(bible.ecu_ids[0].category_name, "Powertrain");
        assert_eq!(bible.ecu_ids[1].start_value, Some(0x00));
        assert_eq!(bible.ecu_ids[1].end_value, Some(0x0F));
        assert_eq!(bible.ecu_ids[1].description, "Integration / Manufacturer Expansion");
        assert_eq!(bible.ecu_ids[2].description, "Engine Controllers");
        assert_eq!(bible.ecu_ids.iter().filter(|e| e.category_range.is_empty()).count(), 20);
        assert_eq!(bible.ecu_ids.iter().filter(|e| !e.category_range.is_empty()).count(), 6);
        let conv = bible
            .ecu_ids
            .iter()
            .find(|e| e.description == "Convenience (Doors, Seats, Windows, etc.)")
            .unwrap();
        assert_eq!(conv.start_value, Some(0xA0));
        assert_eq!(conv.end_value, Some(0xBF));

        // 11-bit header layout: 4 breakdown rows.
        let l11 = &bible.layout_11;
        assert_eq!(l11[0].request_type_hex, "00");
        assert_eq!(l11[0].request_type_byte, Some(0x00));
        assert_eq!(l11[0].bits.len(), 16);
        assert_eq!(l11[0].bits.iter().sum::<u8>(), 1);
        assert_eq!(l11[0].interpretation, "Issue request to all nodes");
        assert_eq!(l11[0].header_value, Some(0x0));
        assert_eq!(l11[1].request_type_hex, "24");
        assert_eq!(l11[1].request_type_byte, Some(0x24));
        assert_eq!(l11[1].header_value, Some(0x24));
        assert_eq!(l11[1].interpretation, "Message from node (1 or more frames)");
        assert_eq!(l11[2].request_type_hex, "2C");
        assert_eq!(l11[2].request_type_byte, Some(0x2C));
        assert_eq!(l11[3].request_type_hex, "21");
        assert_eq!(l11[3].request_type_byte, Some(0x21));
        assert_eq!(l11[3].header_value, Some(0x21));

        // 29-bit header layout: 27 breakdown rows, 32 bits each.
        let l29 = &bible.layout_29;
        assert_eq!(l29[0].bytes_raw, vec!["10.0", "0d", "0.0", "60.0"]);
        assert_eq!(l29[0].bits.len(), 32);
        assert_eq!(l29[0].priority, Some(4));
        assert_eq!(l29[0].arbitration_id, Some(0x68));
        assert_eq!(l29[0].ecu_id, Some(0x60));
        assert_eq!(l29[27 - 1].arbitration_id, Some(0x17C2));
        assert_eq!(l29[27 - 1].ecu_id, Some(0x1250));
        assert_eq!(l29[13].ecu_id, None);
        assert_eq!(l29[13].arbitration_id, Some(0x19A));
        assert!(l29.iter().all(|r| r.bits.len() == 32));

        // Grounded search counts.
        let chime = bible.search("CHIME");
        assert_eq!(chime.len(), 4);
        assert!(chime.iter().all(|h| h.kind == "arbitration_id"));
        assert!(chime.iter().any(|h| h.id == "0xF" && h.text == "CHIME_COMMAND"));
        assert_eq!(bible.search("7DF").len(), 1);
        assert_eq!(bible.search("0x5B").len(), 2);
        assert_eq!(bible.search("Diagnostic").len(), 3);
        assert_eq!(bible.search("BROADCAST").len(), 2);
        assert_eq!(bible.search("BATTERY").len(), 1);
        assert_eq!(bible.search("0x171").len(), 4);
        assert_eq!(bible.search("0x24").len(), 2);
        assert!(bible.search("no-such-gmlan-term-xyz").is_empty());
    }

    #[test]
    fn ford_fiesta_real_data_index_and_malformed_errors() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let index = load_ford_fiesta(&root).unwrap();
        assert_eq!(index.total_frames, 40879);
        assert_eq!(index.message_count, 32);
        assert_eq!(index.messages.len(), 32);
        assert_eq!(index.frames.len(), 40879);

        assert_eq!(index.messages[0].id, 0x023);
        assert_eq!(index.messages.last().unwrap().id, 0x4F2);
        let m190 = index.message(0x190).unwrap();
        assert_eq!(m190.raw_id, "0x190");
        assert_eq!(m190.frame_count, 2046);
        assert_eq!(m190.dlc_marked_count, 2046);
        assert_eq!(m190.first_data, [0, 0, 0, 0, 0, 5, 0, 0]);
        assert_eq!(m190.last_data, [0, 0, 0, 0, 0, 14, 0, 0]);
        assert_eq!(m190.byte_max, [2, 251, 64, 0, 0, 15, 0, 0]);
        assert!(!m190.extended);
        let m4b0 = index.message(0x4B0).unwrap();
        assert_eq!(m4b0.frame_count, 7791);
        assert_eq!(m4b0.first_data, [0x27, 0x10, 0x27, 0x10, 0x27, 0x10, 0x27, 0x10]);
        assert_eq!(index.message(0x360).unwrap().frame_count, 5239);
        assert_eq!(index.message(0x240).unwrap().frame_count, 5043);
        assert_eq!(index.message(0x023).unwrap().frame_count, 364);
        assert_eq!(index.frames_for(0x4F2).len(), 59);
        // Sum of all per-message frame counts equals total frames.
        assert_eq!(
            index.messages.iter().map(|m| m.frame_count).sum::<usize>(),
            40879
        );

        let hit = index.matching_messages("4b0");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, 0x4B0);
        assert_eq!(index.matching_messages("0x4F2").len(), 1);
        assert_eq!(index.matching_messages("").len(), 32);
        assert_eq!(index.matching_messages("dlc").len(), 32);
        assert!(index.matching_messages("0x999").is_empty());

        // Malformed CSV / row errors.
        assert!(matches!(
            parse_ford_fiesta_csv("Msg ID,Byte 0\n0x190 DLC,0x00\n"),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            parse_ford_fiesta_csv(
                "Msg ID,Byte 0,Byte 1,Byte 2,Byte 3,Byte 4,Byte 5,Byte 6,Byte 7\n0x190 DLC,0x00\n"
            ),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            parse_ford_fiesta_csv(
                "Msg ID,Byte 0,Byte 1,Byte 2,Byte 3,Byte 4,Byte 5,Byte 6,Byte 7\n0x190 DLC,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0xZZ\n"
            ),
            Err(Error::Protocol(_))
        ));
        assert!(matches!(
            parse_ford_fiesta_csv(
                "Msg ID,Byte 0,Byte 1,Byte 2,Byte 3,Byte 4,Byte 5,Byte 6,Byte 7\n\"0x190 DLC,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00\n"
            ),
            Err(Error::Protocol(_))
        ));
        // BOM + quoted cells + no trailing newline are accepted.
        let tiny = "\u{feff}\"Msg ID\",\"Byte 0\",\"Byte 1\",\"Byte 2\",\"Byte 3\",\"Byte 4\",\"Byte 5\",\"Byte 6\",\"Byte 7\"\r\n\"0x190 DLC\",\"0x01\",\"0x02\",\"0x03\",\"0x04\",\"0x05\",\"0x06\",\"0x07\",\"0x08\"";
        let parsed = parse_ford_fiesta_csv(tiny).unwrap();
        assert_eq!(parsed.total_frames, 1);
        assert_eq!(parsed.messages[0].id, 0x190);
        assert_eq!(parsed.messages[0].first_data, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(parse_ford_fiesta_csv("").is_err());
        assert!(load_ford_fiesta_csv("/no-such-ford-fiesta.csv").is_err());
    }

    #[test]
    fn nissan_can_real_data_counts_ids_and_search() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let wb = load_nissan_can(&root).unwrap();
        assert_eq!(wb.total_tabs, 11);
        assert_eq!(wb.sheets.len(), 11);
        assert_eq!(wb.total_rows, 1591);
        assert_eq!(wb.total_messages, 237);

        let expected: &[(&str, usize, usize)] = &[
            ("370Z_from_brad370", 269, 30),
            ("370Z_from_brad370_updated", 269, 30),
            ("792-793", 16, 2),
            ("797-79a", 18, 2),
            ("79b-7bb", 49, 2),
            ("CARcan", 430, 56),
            ("EVcan", 192, 24),
            ("Flow", 194, 22),
            ("GreenaGiant_TBC", 28, 14),
            ("QCcan", 76, 5),
            ("Turbo2ltrs_notes", 50, 50),
        ];
        for (name, rows, msgs) in expected {
            let sheet = wb.sheet(name).unwrap_or_else(|| panic!("missing Nissan tab {name}"));
            assert_eq!(sheet.rows.len(), *rows, "{name} rows");
            assert_eq!(sheet.message_ids.len(), *msgs, "{name} messages");
            assert_eq!(sheet.file, format!("nissan_can__{name}.csv"));
        }
        let ev = wb.sheet("EVcan").unwrap();
        assert_eq!(ev.message_ids[0], "11A");
        assert!(ev.message_ids.contains(&"1DA".to_string()));
        assert!(ev.message_ids.contains(&"55B".to_string()));
        assert!(ev.message_ids.contains(&"68C".to_string()));
        let car = wb.sheet("CARcan").unwrap();
        assert!(car.message_ids.contains(&"002".to_string()));
        assert!(car.message_ids.contains(&"625".to_string()));
        let qc = wb.sheet("QCcan").unwrap();
        assert_eq!(qc.message_ids, vec!["100", "101", "102", "108", "109"]);
        let note = wb.sheet("792-793").unwrap();
        assert_eq!(note.message_ids, vec!["792", "793"]);
        assert_eq!(wb.sheet("797-79a").unwrap().message_ids, vec!["797", "79A"]);
        assert_eq!(wb.sheet("79b-7bb").unwrap().message_ids, vec!["79B", "7BB"]);
        assert_eq!(wb.sheet("370Z_from_brad370").unwrap().message_ids[0], "002");
        assert!(wb.sheet("370Z_from_brad370").unwrap().message_ids.contains(&"600".to_string()));
        assert!(wb.sheet("370Z_from_brad370_updated").unwrap().message_ids.contains(&"6E2".to_string()));
        assert!(!wb.sheet("370Z_from_brad370_updated").unwrap().message_ids.contains(&"600".to_string()));
        let flow = wb.sheet("Flow").unwrap();
        for id in ["002", "176", "1CA", "260", "5B9", "625"] {
            assert!(flow.message_ids.contains(&id.to_string()), "Flow missing {id}");
        }
        assert_eq!(
            flow.message_ids,
            vec![
                "002", "130", "176", "180", "1CA", "1CB", "1DB", "260", "280", "284",
                "292", "300", "355", "358", "55A", "58A", "5A9", "5B9", "5BC", "5E3",
                "60D", "625"
            ]
        );
        let gg = wb.sheet("GreenaGiant_TBC").unwrap();
        assert_eq!(gg.message_ids.len(), 14);
        assert!(gg.message_ids.contains(&"176".to_string()));
        assert!(gg.message_ids.contains(&"510".to_string()));
        assert!(wb.sheet("Turbo2ltrs_notes").unwrap().message_ids.contains(&"6F6".to_string()));

        // Grounded cell search counts.
        assert_eq!(wb.search("Steering").len(), 16);
        assert_eq!(wb.search("CHAdeMO").len(), 7);
        assert_eq!(wb.search("cellpair").len(), 1);
        assert_eq!(wb.search("SOC").len(), 7);
        let hits625 = wb.search("625");
        assert_eq!(hits625.len(), 5);
        assert_eq!(hits625[0].tab, "370Z_from_brad370");
        assert_eq!(hits625[0].row, 240);
        assert_eq!(hits625[0].message_id.as_deref(), Some("625"));
        let hits_steer = wb.search("Steering angle");
        assert_eq!(hits_steer.len(), 7);
        let cellpair = &wb.search("cellpair")[0];
        assert_eq!(cellpair.tab, "79b-7bb");
        assert_eq!(cellpair.row, 2);
        assert_eq!(cellpair.column, 4);
        assert_eq!(cellpair.message_id.as_deref(), Some("79B"));
        assert!(cellpair.text.contains("cellpair data"));
        assert!(wb.search("no-such-nissan-term-xyz").is_empty());
        // Flow/DBC weird shifted row IDs are recovered rather than dropped.
        assert_eq!(
            wb.search("Steering Wheel Angle")
                .iter()
                .filter(|h| h.tab.starts_with("370Z"))
                .count(),
            4
        );
    }

    #[test]
    fn pid_loaders_real_data_counts_and_search() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let elantra = load_elantra_cn7(&root).unwrap();
        assert_eq!(elantra.csv.len(), 120);
        assert_eq!(elantra.csp.len(), 139);
        let abs = search_torque_pids(&elantra.csv, "0x220104");
        assert_eq!(abs.len(), 9);
        assert_eq!(abs[0].name, "ABS_Brake_Pressure");
        assert_eq!(abs[0].header, "7D1");
        let abs_pid = &elantra.csv[abs[0].index];
        assert_eq!(torque_pid_did(abs_pid), Some(0x0104));
        assert_eq!(torque_pid_header_id(abs_pid), Some(0x7D1));
        assert_eq!(search_torque_pids(&elantra.csv, "TPMS").len(), 20);
        assert_eq!(search_torque_pids(&elantra.csv, "7E0").len(), 26);
        assert_eq!(search_torque_pids(&elantra.csv, "0x220104").len(), 9);
        assert_eq!(search_car_scanner_pids(&elantra.csp, "TPMS").len(), 20);
        assert_eq!(search_car_scanner_pids(&elantra.csp, "Speed").len(), 10);
        assert_eq!(search_car_scanner_pids(&elantra.csp, "220104").len(), 9);
        assert_eq!(search_car_scanner_pids(&elantra.csp, "Battery").len(), 15);
        assert_eq!(elantra.csp[0].name, "ABS_Speed");
        assert_eq!(elantra.csp[0].cmd, "220104");
        assert_eq!(elantra.csp[0].header, "7D1");
        assert_eq!(elantra.csp[0].id, 100001);
        assert_eq!(elantra.csp.last().unwrap().name, "TPMS_Invalid_RR");
        assert_eq!(elantra.csp.iter().filter(|p| p.cmd.is_empty()).count(), 19);
        assert_eq!(elantra.csp.iter().filter(|p| !p.header.is_empty()).count(), 94);
        // Only the plain A/B/C/G/L/M/N/O expressions parse in equation.rs;
        // vendor helpers (INT16/SIGNED/LOOKUP/BIT) are preserved verbatim.
        assert_eq!(elantra.csv.iter().filter(|p| p.eval_ok()).count(), 2);

        let gr = load_gr_yaris_pids(&root).unwrap();
        assert_eq!(gr.len(), 20);
        assert_eq!(search_torque_pids(&gr, "tire").len(), 12);
        assert_eq!(search_torque_pids(&gr, "Pressure").len(), 5);
        assert_eq!(search_torque_pids(&gr, "Battery").len(), 1);
        assert_eq!(gr[0].name, "Accelerator Pedal");
        assert_eq!(gr[0].mode_and_pid, "0x221059");
        assert_eq!(torque_pid_did(&gr[0]), Some(0x1059));
        assert_eq!(torque_pid_header_id(&gr[0]), Some(0x700));
        let parking = gr.iter().find(|p| p.name == "Parking Brake").unwrap();
        assert_eq!(parking.mode_and_pid, "0x2162");
        assert_eq!(torque_pid_did(parking), None);

        let simos = load_simos_pids(&root).unwrap();
        assert_eq!(simos.len(), 13);
        assert_eq!(search_torque_pids(&simos, "lambda").len(), 2);
        assert_eq!(search_torque_pids(&simos, "Pressure").len(), 3);
        assert_eq!(search_torque_pids(&simos, "7E0").len(), 13);
        let timing = simos.iter().find(|p| p.name == "timing correction cyl 1").unwrap();
        assert_eq!(timing.mode_and_pid, "0x22200a");
        assert_eq!(timing.header, "7E0");
        assert_eq!(torque_pid_did(timing), Some(0x200A));
        assert_eq!(torque_pid_header_id(timing), Some(0x7E0));

        let eup = load_eup_pids(&root).unwrap();
        assert_eq!(eup.len(), 34);
        assert_eq!(search_torque_pids(&eup, "Motor").len(), 11);
        assert_eq!(search_torque_pids(&eup, "Spannung").len(), 6);
        assert_eq!(search_torque_pids(&eup, "7E5").len(), 13);
        assert_eq!(search_torque_pids(&eup, "221E3B").len(), 1);
        let battery_u = eup.iter().find(|p| p.name == "Spannung der Hochvolt-Batterie").unwrap();
        assert_eq!(battery_u.mode_and_pid, "221E3B");
        assert_eq!(battery_u.units, "V");
        assert_eq!(battery_u.header, "7E5");
        assert_eq!(torque_pid_did(battery_u), Some(0x1E3B));
        let dcdc = eup
            .iter()
            .find(|p| p.name == "DCDC-Wandler Temperatur, Istwert")
            .unwrap();
        assert_eq!(dcdc.short_name, "DCDC T");

        let wiki = load_eup_wiki(&root).unwrap();
        assert_eq!(wiki.ecus.len(), 23);
        assert_eq!(wiki.header_pair_count(), 17);
        let ecu51 = wiki.find_ecu("51").unwrap();
        assert_eq!(ecu51.name, "Elektroantrieb");
        assert_eq!(ecu51.tx, Some(0x7E6));
        assert_eq!(ecu51.rx, Some(0x7EE));
        let ecu01 = wiki.find_ecu("01").unwrap();
        assert_eq!(ecu01.tx, Some(0x7E0));
        assert_eq!(ecu01.rx, Some(0x7E8));
        assert_eq!(wiki.find_ecu("04").unwrap().tx, None);
        assert_eq!(wiki.search("Batterie").len(), 4);
        assert_eq!(wiki.search("7E5").len(), 1);

        // Malformed PID inputs.
        assert!(matches!(
            parse_eup_pids_csv("Name;ShortName;ModeAndPID;Equation\n\"broken;x;22147D;A/2\n"),
            Err(Error::Protocol(_))
        ));
        assert!(parse_cn7_csp("{}").is_err());
        assert!(parse_cn7_csp("[{\"CMD\":\"220104\"}]").is_err());
        assert!(parse_cn7_csp("not json").is_err());
        assert!(load_elantra_cn7("/no-such-data-root").is_err());
    }

    #[test]
    fn meb_uds_pid_csv_real_data_counts_and_search() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let pids = load_meb_uds_pids(&root).unwrap();
        assert_eq!(pids.len(), 193);
        let first = &pids[0];
        assert_eq!(first.name, "DC-DC current (HV->12V)");
        assert_eq!(first.status, "Ready");
        assert_eq!(first.group, "Electrical");
        assert_eq!(first.unit, "A");
        assert_eq!(first.kind, "UDS SID");
        assert_eq!(first.tx_id, Some(0x17FC00B9));
        assert_eq!(first.rx_id, Some(0x17FE00B9));
        assert_eq!(first.did, Some(0x465B));
        assert_eq!(
            first.request_bytes,
            vec![0x03, 0x22, 0x46, 0x5B, 0x55, 0x55, 0x55, 0x55]
        );
        assert_eq!(pids[1].name, "DC-DC voltage (HV->12V)");
        assert_eq!(pids[1].did, Some(0x465D));

        let requests = pids.iter().filter(|p| p.tx_id.is_some()).count();
        let dids: BTreeSet<u16> = pids.iter().filter_map(|p| p.did).collect();
        let with_rx = pids.iter().filter(|p| p.rx_id.is_some()).count();
        assert_eq!(requests, 174);
        assert_eq!(dids.len(), 165);
        assert_eq!(with_rx, 155);
        assert_eq!(pids.iter().filter(|p| p.status == "Ready").count(), 160);
        assert_eq!(pids.iter().filter(|p| p.status == "need to logg").count(), 17);
        assert_eq!(pids.iter().filter(|p| p.status == "equation missing").count(), 16);
        assert_eq!(pids.iter().filter(|p| p.did.is_none()).count(), 19);
        assert!(pids.iter().all(|p| {
            p.request_bytes.is_empty()
                || (p.request_bytes[0] == 0x03 && p.request_bytes[1] == 0x22)
        }));
        let last = pids.last().unwrap();
        assert_eq!(last.name, "12V Battery current");
        assert_eq!(last.tx_id, None);
        assert_eq!(last.did, None);
        // 0x00000746 / 0x000007b0 grounded row: outdoor temperature.
        let outdoor = pids
            .iter()
            .find(|p| p.name == "Outdoor temperature")
            .unwrap();
        assert_eq!(outdoor.kind, "PID");
        assert_eq!(outdoor.tx_id, Some(0x746));
        assert_eq!(outdoor.rx_id, Some(0x7B0));
        assert_eq!(outdoor.did, Some(0x2609));
        let soc_hmi = pids.iter().find(|p| p.name == "SOC (HMI)").unwrap();
        assert_eq!(soc_hmi.kind, "calculation");
        assert_eq!(soc_hmi.tx_id, None);

        assert_eq!(search_meb_pids(&pids, "DC-DC current").len(), 1);
        assert_eq!(search_meb_pids(&pids, "DC-DC").len(), 2);
        assert_eq!(
            search_meb_pids(&pids, "HV Battery cell voltage - cell 89").len(),
            1
        );
        assert_eq!(search_meb_pids(&pids, "Battery").len(), 154);
        assert_eq!(search_meb_pids(&pids, "climate").len(), 18);
        assert_eq!(search_meb_pids(&pids, "soc").len(), 5);
        assert_eq!(search_meb_pids(&pids, "17fc00b9").len(), 2);
        let dc = &search_meb_pids(&pids, "DC-DC current")[0];
        assert_eq!(dc.index, 0);
        assert_eq!(dc.did, Some(0x465B));
        assert_eq!(dc.tx_id, Some(0x17FC00B9));
        assert!(search_meb_pids(&pids, "no-such-meb-term-xyz").is_empty());

        // Malformed MEB input.
        assert!(matches!(
            parse_meb_uds_pids_csv(";bad file\n;no header\n"),
            Err(Error::Protocol(_))
        ));
        let no_header = "\u{feff};not a header\n1;2;3\n";
        assert!(matches!(
            parse_meb_uds_pids_csv(no_header),
            Err(Error::Protocol(_))
        ));
        let bad_req = concat!(
            "Status;group;Popular name;Unit;type;Request package;ATCP;ATSH;data send;Response package;ATCRA;datareceived;Calculation;info\n",
            "Ready;Electrical;Bad;A;UDS SID;nothex 03 22 46 5b;;;;;;;;;\n"
        );
        // Row above is ragged but padded; the TX id token is invalid hex.
        assert!(matches!(parse_meb_uds_pids_csv(bad_req), Err(Error::Protocol(_))));
        let bad_byte = concat!(
            "Status;group;Popular name;Unit;type;Request package;ATCP;ATSH;data send;Response package;ATCRA;datareceived;Calculation;info\n",
            "Ready;Electrical;Bad;A;UDS SID;0x17fc00b9 03 22 ZZ 5b;;;;;;;;;\n"
        );
        assert!(matches!(parse_meb_uds_pids_csv(bad_byte), Err(Error::Protocol(_))));
    }

    #[test]
    fn tiburon_dbc_volvo_and_community_json_helpers() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };
        let dbc = load_tiburon_dbc(&root).unwrap();
        assert_eq!(dbc.messages.len(), 7);
        assert_eq!(dbc.signal_count, 50);
        let ids: Vec<u32> = dbc.messages.iter().map(|m| m.id).collect();
        assert_eq!(ids, vec![809, 790, 339, 496, 1349, 672, 1087]);
        let dme2 = &dbc.messages[0];
        assert_eq!(dme2.name, "DME2");
        assert_eq!(dme2.dlc, 7);
        assert_eq!(dme2.transmitter, "ECU");
        assert_eq!(dme2.signals.len(), 9);
        let dme1 = &dbc.messages[1];
        let n_eng = dme1.signals.iter().find(|s| s.name == "N_ENG").unwrap();
        assert_eq!(n_eng.start_bit, 16);
        assert_eq!(n_eng.length, 16);
        assert_eq!(n_eng.byte_order, '1');
        assert!(!n_eng.signed);
        assert_eq!(n_eng.factor, 0.15625);
        assert_eq!(n_eng.offset, 0.0);
        assert_eq!(n_eng.min, 0.0);
        assert_eq!(n_eng.max, 10000.0);
        assert_eq!(n_eng.unit, "rpm");
        assert_eq!(dbc.messages[5].signals.len(), 0); // DME5 empty
        assert!(parse_tiburon_dbc("BO_ nope\n").is_err());
        assert!(parse_tiburon_dbc("SG_ X : 0|8@0+ (1,0) [0|1] \"\"\n").is_err());

        let volvo = load_volvo_p3(&root).unwrap();
        assert_eq!(volvo.main.len(), 24);
        assert_eq!(volvo.book.len(), 24);
        assert_eq!(search_torque_pids(&volvo.main, "Haldex").len(), 3);
        assert_eq!(search_torque_pids(&volvo.book, "Temp").len(), 6);

        let pids_summary = pids_summary_json(&root).unwrap();
        assert_eq!(
            field(field(&pids_summary, "elantra_cn7"), "csv_pids").as_f64(),
            Some(120.0)
        );
        assert_eq!(
            field(field(&pids_summary, "elantra_cn7"), "csp_pids").as_f64(),
            Some(139.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_meb"), "entries").as_f64(),
            Some(193.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_meb"), "requests").as_f64(),
            Some(174.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_meb"), "with_rx").as_f64(),
            Some(155.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_meb"), "distinct_dids").as_f64(),
            Some(165.0)
        );
        let meb_status = field(field(&pids_summary, "vw_meb"), "status_counts");
        assert_eq!(field(meb_status, "Ready").as_f64(), Some(160.0));
        assert_eq!(field(meb_status, "need to logg").as_f64(), Some(17.0));
        assert_eq!(field(meb_status, "equation missing").as_f64(), Some(16.0));
        assert_eq!(
            field(field(&pids_summary, "vw_simos"), "pids").as_f64(),
            Some(13.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_eup"), "pids").as_f64(),
            Some(34.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_eup"), "wiki_ecus").as_f64(),
            Some(23.0)
        );
        assert_eq!(
            field(field(&pids_summary, "vw_eup"), "wiki_header_pairs").as_f64(),
            Some(17.0)
        );

        let toyota = pids_search_json(&root, "toyota", "tire").unwrap();
        assert_eq!(field(&toyota, "count").as_f64(), Some(12.0));
        assert_eq!(toyota.get("matches").unwrap().as_array().unwrap().len(), 12);
        let hyundai = pids_search_json(&root, "hyundai", "TPMS").unwrap();
        assert_eq!(field(&hyundai, "count").as_f64(), Some(40.0));
        let meb = pids_search_json(&root, "meb", "DC-DC").unwrap();
        assert_eq!(field(&meb, "count").as_f64(), Some(2.0));
        let simos = pids_search_json(&root, "simos", "lambda").unwrap();
        assert_eq!(field(&simos, "count").as_f64(), Some(2.0));
        let eup = pids_search_json(&root, "eup", "Motor").unwrap();
        // 11 rows from vw_eup_carscanner.csv + Motorelektronik (01) and
        // Motor Sound Generator (C0) from goingelectric_eup_wiki.txt = 13.
        assert_eq!(field(&eup, "count").as_f64(), Some(13.0));
        assert!(matches!(
            pids_search_json(&root, "nope", ""),
            Err(Error::Protocol(_))
        ));

        // Full community summary + search JSON helpers (includes Ford).
        let summary = community_sheets_summary_json(&root).unwrap();
        let serialized = json::stringify(&summary);
        assert!(serialized.contains("\"tabs\":31"));
        assert_eq!(field(field(&summary, "gmlan"), "request_ids").as_f64(), Some(34.0));
        assert_eq!(field(field(&summary, "gmlan"), "arbitration_ids").as_f64(), Some(164.0));
        assert_eq!(field(field(&summary, "gmlan"), "message_tabs").as_f64(), Some(22.0));
        assert_eq!(field(field(&summary, "gmlan"), "message_rows").as_f64(), Some(943.0));
        assert_eq!(field(field(&summary, "ford_fiesta"), "frames").as_f64(), Some(40879.0));
        assert_eq!(field(field(&summary, "ford_fiesta"), "messages").as_f64(), Some(32.0));
        assert_eq!(field(field(&summary, "nissan"), "tabs").as_f64(), Some(11.0));
        assert_eq!(field(field(&summary, "nissan"), "rows").as_f64(), Some(1591.0));
        assert_eq!(field(field(&summary, "nissan"), "messages").as_f64(), Some(237.0));
        assert_eq!(
            field(field(field(&summary, "pids"), "tiburon_dbc"), "signals").as_f64(),
            Some(50.0)
        );
        assert_eq!(
            field(field(&summary, "pids"), "volvo_p3").get("main_pids").and_then(Json::as_f64),
            Some(24.0)
        );
        // Round-trip serialization through crate::json::parse.
        let reparsed = json::parse(&serialized).unwrap();
        assert_eq!(
            field(field(&reparsed, "gmlan"), "layout_29_rows").as_f64(),
            Some(27.0)
        );

        let search = community_sheets_search_json(&root, "TPMS").unwrap();
        let gmlan_matches = field(&search, "gmlan").get("matches").unwrap().as_array().unwrap();
        assert_eq!(gmlan_matches.len(), 0);
        let nissan_matches = field(&search, "nissan").get("matches").unwrap().as_array().unwrap();
        assert_eq!(nissan_matches.len(), 3); // 370Z x2 + Flow TPMS warning lamp
        let pids_matches = field(field(&search, "pids"), "elantra_csp").get("matches").unwrap().as_array().unwrap();
        assert_eq!(pids_matches.len(), 20);
        let pids_csv_matches = field(field(&search, "pids"), "elantra_csv").get("matches").unwrap().as_array().unwrap();
        assert_eq!(pids_csv_matches.len(), 20);
        assert_eq!(field(&search, "total_matches").as_f64(), Some(43.0));
        // Loaded aggregate direct API.
        let all = load_community_sheets(&root).unwrap();
        assert_eq!(all.gmlan.counts().tabs, 31);
        assert_eq!(all.ford.total_frames, 40879);
        assert_eq!(all.nissan.total_rows, 1591);
        assert_eq!(all.pids.meb.len(), 193);
        let tib_hits = all.pids.tiburon_search("N_ENG");
        // N_ENG and F_N_ENG_CAN both live in BO_ 790 DME1.
        assert_eq!(tib_hits.len(), 2);
        assert_eq!(tib_hits[0], (790, "N_ENG".to_string(), "signal".to_string()));
        assert_eq!(tib_hits[1].0, 790);
        assert_eq!(tib_hits[1].1, "F_N_ENG_CAN");
        assert_eq!(tib_hits[1].2, "signal");
    }

    #[test]
    fn simulator_smoke_grounded_tx_rx_dids() {
        let Some(root) = root_str() else {
            eprintln!("skip: real data root not present");
            return;
        };

        // 1) VW MEB UDS PID CSV: TX 0x17FC00B9, RX 0x17FE00B9, DID 0x465B
        // (and next row's 0x465D) all come straight from the parsed file.
        let meb = load_meb_uds_pids(&root).unwrap();
        let first = &meb[0];
        let (tx, rx, did) = (
            first.tx_id.unwrap(),
            first.rx_id.unwrap(),
            first.did.unwrap(),
        );
        assert_eq!((tx, rx, did), (0x17FC00B9, 0x17FE00B9, 0x465B));
        let simulated = simulate_read_did(tx, rx, did).unwrap();
        assert_eq!(simulated, vec![0x01]);

        // Explicit EcuDatabase + ImportedTransport + UdsClient round-trip.
        let second_did = meb[1].did.unwrap();
        assert_eq!(second_did, 0x465D);
        let db_json = format!(
            r#"{{"endian":"Big","ecuname":"MEB_GROUNDED","obd":{{"protocol":"CAN","send_id":"{:X}","recv_id":"{:X}"}},"devices":[],"requests":[{{"name":"MebDid","sentbytes":"22 {:02X} {:02X}","receivebyte_dataitems":{{"Value":{{"firstbyte":3}}}}}}],"data":{{"Value":{{"bitscount":8,"bytescount":1}}}}}}"#,
            tx,
            rx,
            (did >> 8) & 0xFF,
            did & 0xFF
        );
        let db = EcuDatabase::parse_json(&db_json).unwrap();
        let mut transport = ImportedTransport::new(db);
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        client.set_response_id(tx, rx);
        let record = client.read_did(tx, did).unwrap();
        assert_eq!(record, vec![0x01]);
        // Grounded second DID from the same file is not in this one-request
        // database: simulator answers NRC 0x31.
        let err = client.read_did(tx, second_did).unwrap_err();
        match err {
            Error::Nrc { service, code } => {
                assert_eq!(service, 0x22);
                assert_eq!(code, 0x31);
            }
            other => panic!("expected NRC 0x31, got {other:?}"),
        }

        // 2) Elantra CN7: TX 0x7D1 and DID 0x0104 come from the parsed
        // ABS_Brake_Pressure row (`Header=7D1`, `ModeAndPID=0x220104`).
        // The imported transport's own send_id+8 convention provides the
        // response channel without us inventing another literal ID.
        let cn7 = load_elantra_cn7(&root).unwrap();
        let abs = cn7
            .csv
            .iter()
            .find(|p| p.name == "ABS_Brake_Pressure")
            .unwrap();
        assert_eq!(abs.mode_and_pid, "0x220104");
        assert_eq!(abs.header, "7D1");
        let cn7_tx = torque_pid_header_id(abs).unwrap();
        let cn7_did = torque_pid_did(abs).unwrap();
        assert_eq!((cn7_tx, cn7_did), (0x7D1, 0x0104));
        let cn7_db_json = format!(
            r#"{{"endian":"Big","ecuname":"CN7_GROUNDED","obd":{{"protocol":"CAN","send_id":"{:X}"}},"devices":[],"requests":[{{"name":"AbsBrakePressure","sentbytes":"22 {:02X} {:02X}","receivebyte_dataitems":{{"Value":{{"firstbyte":3}}}}}}],"data":{{"Value":{{"bitscount":8,"bytescount":1}}}}}}"#,
            cn7_tx,
            (cn7_did >> 8) & 0xFF,
            cn7_did & 0xFF
        );
        let cn7_db = EcuDatabase::parse_json(&cn7_db_json).unwrap();
        assert_eq!(cn7_db.meta.send_id, Some(cn7_tx));
        assert_eq!(cn7_db.meta.recv_id, None);
        let mut cn7_transport = ImportedTransport::new(cn7_db);
        let mut cn7_client = UdsClient::new(&mut cn7_transport, SafetyMode::Simulation);
        let cn7_record = cn7_client.read_did(cn7_tx, cn7_did).unwrap();
        assert_eq!(cn7_record, vec![0x01]);

        // 3) Nissan Leaf CAR-CAN request/response pairs from the parsed tabs:
        // 792-793 (`22` read block, group 12) and 797-79a (`22`, group 11).
        let nissan = load_nissan_can(&root).unwrap();
        for (tab_name, group_col_value, expected_tx, expected_rx, expected_did) in [
            ("792-793", "12", 0x792u32, 0x793u32, 0x0012u16),
            ("797-79a", "11", 0x797u32, 0x79Au32, 0x0011u16),
        ] {
            let sheet = nissan.sheet(tab_name).unwrap();
            assert_eq!(sheet.message_ids.len(), 2);
            let tx = u32::from_str_radix(&sheet.message_ids[0], 16).unwrap();
            let rx = u32::from_str_radix(&sheet.message_ids[1], 16).unwrap();
            assert_eq!((tx, rx), (expected_tx, expected_rx));
            let group_raw = sheet
                .rows
                .iter()
                .find_map(|row| {
                    row.iter().position(|c| c.contains("Group?")).and_then(|idx| {
                        let v = cell(row, idx + 1).trim();
                        (!v.is_empty()).then_some(v)
                    })
                })
                .unwrap();
            // 797-79a annotates `11: ambient+cabin temp`; 792-793 is `12`.
            let group = group_raw.split(':').next().unwrap_or("").trim();
            assert_eq!(group, group_col_value);
            let did = u16::from_str_radix(group, 16).unwrap();
            assert_eq!(did, expected_did);
            let record = simulate_read_did(tx, rx, did).unwrap();
            assert_eq!(record, vec![0x01]);
        }

        // 4) sim::MockTransport with the VW Simos CSV: `timing correction
        // cyl 1` has grounded ModeAndPID 0x22200a (DID 0x200A) and header 7E0,
        // matching the built-in `vag` brand engine channel.
        let simos = load_simos_pids(&root).unwrap();
        let timing = simos
            .iter()
            .find(|p| p.name == "timing correction cyl 1")
            .unwrap();
        let simos_tx = torque_pid_header_id(timing).unwrap();
        let simos_did = torque_pid_did(timing).unwrap();
        assert_eq!((simos_tx, simos_did), (0x7E0, 0x200A));
        let vag = brands::by_id("vag").unwrap();
        let mut mock = MockTransport::new(vag);
        let mut mock_client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let raw = mock_client.read_did(simos_tx, simos_did).unwrap();
        // MockTransport's grounded 0x200A simulator value is 350 (BE).
        assert_eq!(raw, 350u16.to_be_bytes().to_vec());
        // Second grounded Simos DID 0x200B (timing correction cyl 2).
        let timing2 = simos
            .iter()
            .find(|p| p.name == "timing correction cyl 2")
            .unwrap();
        let simos_did2 = torque_pid_did(timing2).unwrap();
        assert_eq!(simos_did2, 0x200B);
        let raw2 = mock_client.read_did(simos_tx, simos_did2).unwrap();
        assert_eq!(raw2, 1250u16.to_be_bytes().to_vec());
    }
}
