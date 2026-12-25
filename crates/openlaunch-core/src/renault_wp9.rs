//! Renault / Dacia WP9 data loaders (CanZE+ Spring, K9K PIDs, Renault 5
//! E-Tech OBD/PIDs and the Renault DF / DTC / P-code map).
//!
//! All sources are local-only CSV/JSON files under `data/renault/`; no
//! network access and no SQLite/binary parsing is used:
//!
//! * `canze-plus/app/src/main/assets/Spring/` — Dacia Spring CanZE+ assets:
//!   `_Ecus.csv` (18 ECUs) plus `*_Dtcs.csv`, `*_Fields.csv`, `*_Tests.csv`
//!   and `*_Frames.csv`.
//! * `k9k-pids/` — four Torque-style PID CSVs for the 1.5 dCi K9K engine
//!   (885 data rows; 881 well-formed rows, four shifted rows in the K9K 836
//!   file are skipped and reported).
//! * `renault-5-e-tech-obd/data/{ecus.csv,pids-29bit.csv}` — 25 ECUs and
//!   2761 29-bit DIDs/observations.
//! * `renault_df_dtc_pcode_leverandco.json` — 61 Renault DF fault rows
//!   (`[DF code, "DTCxxxx / Pxxxx" | "DTCCxxx" | "—", description]`).
//!
//! ## Grounding / parsing rules
//!
//! * CSV rows are split with [`crate::equation::split_csv_line`] so quoted
//!   commas and `""` escapes are handled. Full-line `#` comments and blank
//!   lines are ignored. Spring DTC/test files also strip inline `#` suffixes
//!   (CanZE semantics, as in `Dtcs.java`) and tolerate the few unquoted-comma
//!   or missing-comma descriptions by rejoining/bisecting them (all 984 DTC
//!   rows parse). Spring field rows need at least the 11 standard columns;
//!   the single malformed `ccccc` line in `EVC_Fields.csv` is counted as
//!   skipped. Malformed CSV quoting or malformed ECU rows return
//!   [`Error::Protocol`].
//! * Only real CAN ids, DIDs and mappings from the parsed files are exposed;
//!   a DTC/test `did` is derived only when a Spring field request id has the
//!   exact UDS `22 xxxx` request / `62 xxxx` response shape. K9K `did` is set
//!   only for 6-hex `22xxxx` ModeAndPID rows. R5 DID strings are normalized
//!   to 4 uppercase hex digits.
//! * The DF map preserves the raw OBD label in `df_to_obd` (including `—`)
//!   and indexes every individual OBD token (`DTC0613`, `P0613`, `DTCC100`,
//!   ...) in `obd_to_df`. A slash form must be `DTC… / P…`; a slashless form
//!   must be a single `DTC…` token (covering `DTCC100`); `—` (or ASCII `-`)
//!   means no OBD code and gets no reverse-map key. Duplicate DF codes or
//!   duplicate OBD tokens are rejected.

use crate::equation::{split_csv_line, Equation};
use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))
}

fn jstr(s: &str) -> Json {
    Json::String(s.to_string())
}

fn jnum(n: usize) -> Json {
    Json::Number(n as f64)
}

fn jobj(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn is_hex_str(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_hex_u32(raw: &str, ctx: &str) -> Result<u32> {
    let text = raw.trim();
    if !is_hex_str(text) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid hex value {text:?}"
        )));
    }
    u32::from_str_radix(text, 16)
        .map_err(|e| Error::Protocol(format!("{ctx}: invalid hex value {text:?}: {e}")))
}

fn parse_hex_u16(raw: &str, ctx: &str) -> Result<u16> {
    let text = raw.trim();
    if !is_hex_str(text) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid hex value {text:?}"
        )));
    }
    u16::from_str_radix(text, 16)
        .map_err(|e| Error::Protocol(format!("{ctx}: invalid hex value {text:?}: {e}")))
}

fn normalized_header_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Validate a CSV header and return `(column_count, indexes_for_required)`.
fn header_indexes(fields: &[String], required: &[&str], ctx: &str) -> Result<(usize, Vec<usize>)> {
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, field) in fields.iter().enumerate() {
        let key = normalized_header_key(field);
        if key.is_empty() {
            continue;
        }
        if map.insert(key.clone(), idx).is_some() {
            return Err(Error::Protocol(format!(
                "{ctx}: duplicate CSV header column {key:?}"
            )));
        }
    }
    let mut indexes = Vec::with_capacity(required.len());
    for key in required {
        match map.get(*key) {
            Some(idx) => indexes.push(*idx),
            None => {
                return Err(Error::Protocol(format!(
                    "{ctx}: missing required CSV column {key:?}"
                )))
            }
        }
    }
    Ok((fields.len(), indexes))
}

fn token_search_match(query: &str, fields: &[&str]) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return false;
    }
    let haystack = fields
        .iter()
        .map(|f| f.to_lowercase())
        .collect::<Vec<_>>()
        .join("\n");
    q.split_whitespace().all(|token| haystack.contains(token))
}

// ---------------------------------------------------------------------------
// Dacia Spring CanZE+ assets
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpringFileSummary {
    pub file: String,
    pub rows: usize,
    pub entries: usize,
    pub skipped: usize,
}

impl SpringFileSummary {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("rows", jnum(self.rows)),
            ("entries", jnum(self.entries)),
            ("skipped", jnum(self.skipped)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanzeSpringEcu {
    pub name: String,
    pub renault_id: u32,
    pub net: String,
    pub networks: Vec<String>,
    pub from_id: String,
    pub from_id_num: u32,
    pub to_id: String,
    pub to_id_num: u32,
    pub mnemonic: String,
    pub aliases: Vec<String>,
    pub get_dtc_response_ids: Vec<String>,
    pub start_diag: String,
    pub session_required: bool,
}

impl CanzeSpringEcu {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("name", jstr(&self.name)),
            ("renault_id", jnum(self.renault_id as usize)),
            ("net", jstr(&self.net)),
            (
                "networks",
                Json::Array(self.networks.iter().map(|s| jstr(s)).collect()),
            ),
            ("from_id", jstr(&self.from_id)),
            ("from_id_num", jnum(self.from_id_num as usize)),
            ("to_id", jstr(&self.to_id)),
            ("to_id_num", jnum(self.to_id_num as usize)),
            ("mnemonic", jstr(&self.mnemonic)),
            (
                "aliases",
                Json::Array(self.aliases.iter().map(|s| jstr(s)).collect()),
            ),
            (
                "get_dtc_response_ids",
                Json::Array(
                    self.get_dtc_response_ids
                        .iter()
                        .map(|s| jstr(s))
                        .collect(),
                ),
            ),
            ("start_diag", jstr(&self.start_diag)),
            ("session_required", Json::Bool(self.session_required)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpringDtc {
    pub file: String,
    /// File stem before `_Dtcs` (e.g. `EVC`, or `_` for the shared `_Dtcs.csv`).
    pub ecu: String,
    pub code: String,
    pub description: String,
}

impl SpringDtc {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("ecu", jstr(&self.ecu)),
            ("code", jstr(&self.code)),
            ("description", jstr(&self.description)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpringField {
    pub file: String,
    pub frame_id: String,
    pub frame_id_num: u32,
    pub request_id: String,
    pub response_id: String,
    /// Grounded UDS `0x22` DID when request starts `22xxxx` and response
    /// starts `62xxxx` with the same two low bytes.
    pub did: Option<u16>,
    pub name: String,
    pub unit: String,
}

impl SpringField {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("frame_id", jstr(&self.frame_id)),
            ("frame_id_num", jnum(self.frame_id_num as usize)),
            ("request_id", jstr(&self.request_id)),
            ("response_id", jstr(&self.response_id)),
            (
                "did",
                self.did
                    .map(|did| Json::String(format!("{did:04X}")))
                    .unwrap_or(Json::Null),
            ),
            ("name", jstr(&self.name)),
            ("unit", jstr(&self.unit)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpringFrame {
    pub file: String,
    pub frame_id: String,
    pub frame_id_num: u32,
    pub interval_zoe: u32,
    pub interval_flukan: u32,
    pub sending_ecu: String,
}

impl SpringFrame {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("frame_id", jstr(&self.frame_id)),
            ("frame_id_num", jnum(self.frame_id_num as usize)),
            ("interval_zoe", jnum(self.interval_zoe as usize)),
            ("interval_flukan", jnum(self.interval_flukan as usize)),
            ("sending_ecu", jstr(&self.sending_ecu)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanzeSpringCatalog {
    pub root: String,
    pub ecus: Vec<CanzeSpringEcu>,
    pub dtcs: Vec<SpringDtc>,
    pub fields: Vec<SpringField>,
    pub frames: Vec<SpringFrame>,
    pub dtc_files: Vec<SpringFileSummary>,
    pub field_files: Vec<SpringFileSummary>,
    pub test_files: Vec<SpringFileSummary>,
    pub frame_files: Vec<SpringFileSummary>,
}

fn find_spring_dir(input: &Path) -> Result<PathBuf> {
    let candidates = [
        input.to_path_buf(),
        input.join("Spring"),
        input.join("canze-plus/app/src/main/assets/Spring"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("_Ecus.csv").is_file())
        .ok_or_else(|| {
            Error::Io(format!(
                "CanZE Spring _Ecus.csv not found under {}",
                input.display()
            ))
        })
}

fn collect_matching_files(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>> {
    let entries =
        fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(suffix))
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn parse_spring_ecus(path: &Path) -> Result<Vec<CanzeSpringEcu>> {
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("_Ecus.csv");
    let text = read_text(path)?;
    let mut ecus = Vec::new();
    for (line_idx, raw) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let ctx = format!("{file}:{line_no}");
        let fields = split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
        if fields.len() != 10 {
            return Err(Error::Protocol(format!(
                "{ctx}: expected 10 columns, got {}",
                fields.len()
            )));
        }
        let name = fields[0].trim().to_string();
        if name.is_empty() {
            return Err(Error::Protocol(format!("{ctx}: empty ECU name")));
        }
        let renault_id = fields[1]
            .trim()
            .parse::<u32>()
            .map_err(|e| Error::Protocol(format!("{ctx}: invalid Renault ID: {e}")))?;
        let net = fields[2].trim().to_string();
        let networks: Vec<String> = net
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let from_id = fields[3].trim().to_string();
        let from_id_num = parse_hex_u32(&from_id, &format!("{ctx}: From ID"))?;
        let to_id = fields[4].trim().to_string();
        let to_id_num = parse_hex_u32(&to_id, &format!("{ctx}: To ID"))?;
        let mnemonic = fields[5].trim().to_string();
        if mnemonic.is_empty() {
            return Err(Error::Protocol(format!("{ctx}: empty ECU mnemonic")));
        }
        let alias_raw = fields[6].trim();
        let aliases: Vec<String> = if alias_raw.is_empty() || alias_raw == "-" {
            Vec::new()
        } else {
            alias_raw
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "-")
                .map(str::to_string)
                .collect()
        };
        let get_dtc_response_ids: Vec<String> = fields[7]
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let start_diag = fields[8].trim().to_string();
        let session_required = match fields[9].trim() {
            "0" => false,
            "1" => true,
            other => {
                return Err(Error::Protocol(format!(
                    "{ctx}: invalid session required flag {other:?} (expected 0 or 1)"
                )))
            }
        };
        ecus.push(CanzeSpringEcu {
            name,
            renault_id,
            net,
            networks,
            from_id,
            from_id_num,
            to_id,
            to_id_num,
            mnemonic,
            aliases,
            get_dtc_response_ids,
            start_diag,
            session_required,
        });
    }
    Ok(ecus)
}

type CodeDescCounts = (Vec<(String, String)>, usize, usize);

fn parse_code_desc_text(
    file: &str,
    text: &str,
) -> Result<CodeDescCounts> {
    let mut entries = Vec::new();
    let mut rows = 0usize;
    let mut skipped = 0usize;
    for (line_idx, raw) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        rows += 1;
        let content = match line.find('#') {
            Some(pos) => &line[..pos],
            None => line,
        };
        let ctx = format!("{file}:{line_no}");
        if content.trim().is_empty() {
            skipped += 1;
            continue;
        }
        let fields = match split_csv_line(content) {
            Ok(fields) => fields,
            Err(e) => {
                // The real Spring `_Dtcs.csv` line `060198,ELECTRIC MOTOR
                // PERFORMANCE"` carries a stray trailing quote on an
                // otherwise unquoted description. Drop that single stray
                // quote and retry; genuine unterminated quoted fields still
                // fail below.
                let trimmed_end = content.trim_end();
                if let Some(without) = trimmed_end.strip_suffix('"') {
                    split_csv_line(without.trim_end())
                        .map_err(|_| Error::Protocol(format!("{ctx}: {e}")))?
                } else {
                    return Err(Error::Protocol(format!("{ctx}: {e}")));
                }
            }
        };
        let (code, description) = if fields.len() >= 2 {
            let code = fields[0].trim().to_string();
            let mut rest = &fields[1..];
            while rest.last().is_some_and(|s| s.trim().is_empty()) {
                rest = &rest[..rest.len() - 1];
            }
            let description = rest
                .iter()
                .map(|s| s.trim())
                .collect::<Vec<_>>()
                .join(", ")
                .trim()
                .to_string();
            (code, description)
        } else {
            let token = fields[0].trim();
            match token.find(char::is_whitespace) {
                Some(pos) => (
                    token[..pos].trim().to_string(),
                    token[pos..].trim().to_string(),
                ),
                None => (String::new(), String::new()),
            }
        };
        if code.is_empty() || description.is_empty() {
            skipped += 1;
        } else {
            entries.push((code, description));
        }
    }
    Ok((entries, rows, skipped))
}

fn spring_dtc_ecu(file: &str) -> String {
    file.strip_suffix("_Dtcs.csv")
        .unwrap_or(file)
        .to_string()
}

fn collect_spring_dtcs(
    dir: &Path,
    summaries: &mut Vec<SpringFileSummary>,
) -> Result<Vec<SpringDtc>> {
    let mut dtcs = Vec::new();
    for path in collect_matching_files(dir, "_Dtcs.csv")? {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let (pairs, rows, skipped) = parse_code_desc_text(&file, &text)?;
        let ecu = spring_dtc_ecu(&file);
        for (code, description) in &pairs {
            dtcs.push(SpringDtc {
                file: file.clone(),
                ecu: ecu.clone(),
                code: code.clone(),
                description: description.clone(),
            });
        }
        summaries.push(SpringFileSummary {
            file,
            rows,
            entries: pairs.len(),
            skipped,
        });
    }
    Ok(dtcs)
}

fn spring_field_did(request_id: &str, response_id: &str) -> Option<u16> {
    let req = request_id.trim();
    let resp = response_id.trim();
    if req.len() != 6 || resp.len() != 6 || !is_hex_str(req) || !is_hex_str(resp) {
        return None;
    }
    let req_num = u32::from_str_radix(req, 16).ok()?;
    let resp_num = u32::from_str_radix(resp, 16).ok()?;
    let req_did = req_num & 0xFFFF;
    let resp_did = resp_num & 0xFFFF;
    if (req_num >> 16) == 0x22 && (resp_num >> 16) == 0x62 && req_did == resp_did {
        Some(req_did as u16)
    } else {
        None
    }
}

fn collect_spring_fields(
    dir: &Path,
    summaries: &mut Vec<SpringFileSummary>,
) -> Result<Vec<SpringField>> {
    let mut fields_out = Vec::new();
    for path in collect_matching_files(dir, "_Fields.csv")? {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let mut rows = 0usize;
        let mut skipped = 0usize;
        let mut parsed = 0usize;
        for (line_idx, raw) in text.lines().enumerate() {
            let line_no = line_idx + 1;
            let line = raw.trim_start_matches('\u{feff}');
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            rows += 1;
            let ctx = format!("{file}:{line_no}");
            let fields =
                split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
            let valid = fields.len() >= 11
                && is_hex_str(fields[1].trim())
                && fields[2].trim().parse::<i64>().is_ok()
                && fields[3].trim().parse::<i64>().is_ok()
                && !fields[8].trim().is_empty()
                && !fields[9].trim().is_empty()
                && is_hex_str(fields[10].trim());
            if !valid {
                skipped += 1;
                continue;
            }
            let frame_id = fields[1].trim().to_string();
            let frame_id_num = parse_hex_u32(&frame_id, &format!("{ctx}: frame id"))?;
            let request_id = fields[8].trim().to_string();
            let response_id = fields[9].trim().to_string();
            let did = spring_field_did(&request_id, &response_id);
            let name = fields.get(11).map(|s| s.trim()).unwrap_or("").to_string();
            let unit = fields[7].trim().to_string();
            fields_out.push(SpringField {
                file: file.clone(),
                frame_id,
                frame_id_num,
                request_id,
                response_id,
                did,
                name,
                unit,
            });
            parsed += 1;
        }
        summaries.push(SpringFileSummary {
            file,
            rows,
            entries: parsed,
            skipped,
        });
    }
    Ok(fields_out)
}

fn collect_spring_tests(
    dir: &Path,
    summaries: &mut Vec<SpringFileSummary>,
) -> Result<()> {
    for path in collect_matching_files(dir, "_Tests.csv")? {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let (pairs, rows, skipped) = parse_code_desc_text(&file, &text)?;
        summaries.push(SpringFileSummary {
            file,
            rows,
            entries: pairs.len(),
            skipped,
        });
    }
    Ok(())
}

fn collect_spring_frames(
    dir: &Path,
    summaries: &mut Vec<SpringFileSummary>,
) -> Result<Vec<SpringFrame>> {
    let mut frames = Vec::new();
    for path in collect_matching_files(dir, "_Frames.csv")? {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let text = read_text(&path)?;
        let mut rows = 0usize;
        let mut skipped = 0usize;
        let mut parsed = 0usize;
        for (line_idx, raw) in text.lines().enumerate() {
            let line_no = line_idx + 1;
            let line = raw.trim_start_matches('\u{feff}');
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            rows += 1;
            let ctx = format!("{file}:{line_no}");
            let fields =
                split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
            if fields.len() != 4 {
                skipped += 1;
                continue;
            }
            let frame_id = fields[0].trim().to_string();
            let frame_id_num = match parse_hex_u32(&frame_id, &ctx) {
                Ok(n) => n,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let interval_zoe = match fields[1].trim().parse::<u32>() {
                Ok(n) => n,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let interval_flukan = match fields[2].trim().parse::<u32>() {
                Ok(n) => n,
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            };
            let sending_ecu = fields[3].trim().to_string();
            if sending_ecu.is_empty() {
                skipped += 1;
                continue;
            }
            frames.push(SpringFrame {
                file: file.clone(),
                frame_id,
                frame_id_num,
                interval_zoe,
                interval_flukan,
                sending_ecu,
            });
            parsed += 1;
        }
        summaries.push(SpringFileSummary {
            file,
            rows,
            entries: parsed,
            skipped,
        });
    }
    Ok(frames)
}

fn spring_category_json(files: &[SpringFileSummary]) -> Json {
    let rows: usize = files.iter().map(|f| f.rows).sum();
    let entries: usize = files.iter().map(|f| f.entries).sum();
    let skipped: usize = files.iter().map(|f| f.skipped).sum();
    jobj(vec![
        ("files", jnum(files.len())),
        ("rows", jnum(rows)),
        ("entries", jnum(entries)),
        ("skipped", jnum(skipped)),
    ])
}

/// Load the Dacia Spring CanZE+ asset directory.
///
/// `dir` may point directly at the Spring assets directory, at a directory
/// containing `Spring/`, or at the `data/renault` root containing
/// `canze-plus/app/src/main/assets/Spring/`.
pub fn load_canze_spring_dir(dir: &str) -> Result<CanzeSpringCatalog> {
    let root = find_spring_dir(Path::new(dir))?;
    let ecus = parse_spring_ecus(&root.join("_Ecus.csv"))?;
    let mut dtc_files = Vec::new();
    let dtcs = collect_spring_dtcs(&root, &mut dtc_files)?;
    let mut field_files = Vec::new();
    let fields = collect_spring_fields(&root, &mut field_files)?;
    let mut test_files = Vec::new();
    collect_spring_tests(&root, &mut test_files)?;
    let mut frame_files = Vec::new();
    let frames = collect_spring_frames(&root, &mut frame_files)?;
    Ok(CanzeSpringCatalog {
        root: root.to_string_lossy().to_string(),
        ecus,
        dtcs,
        fields,
        frames,
        dtc_files,
        field_files,
        test_files,
        frame_files,
    })
}

impl CanzeSpringCatalog {
    /// Find an ECU by exact mnemonic/alias (case-insensitive), then by
    /// case-insensitive substring over name, mnemonic and aliases.
    pub fn find_ecu(&self, query: &str) -> Option<&CanzeSpringEcu> {
        let q = query.trim();
        if q.is_empty() {
            return None;
        }
        if let Some(ecu) = self
            .ecus
            .iter()
            .find(|e| e.mnemonic.eq_ignore_ascii_case(q))
        {
            return Some(ecu);
        }
        if let Some(ecu) = self
            .ecus
            .iter()
            .find(|e| e.aliases.iter().any(|a| a.eq_ignore_ascii_case(q)))
        {
            return Some(ecu);
        }
        let needle = q.to_lowercase();
        self.ecus.iter().find(|e| {
            e.name.to_lowercase().contains(&needle)
                || e.mnemonic.to_lowercase().contains(&needle)
                || e.aliases
                    .iter()
                    .any(|a| a.to_lowercase().contains(&needle))
        })
    }

    pub fn find_ecu_json(&self, query: &str) -> Json {
        self.find_ecu(query)
            .map(CanzeSpringEcu::to_json)
            .unwrap_or(Json::Null)
    }

    /// First DTC row matching `code` (trimmed, case-insensitive) in
    /// deterministic file/row order.
    pub fn lookup_dtc(&self, code: &str) -> Option<&SpringDtc> {
        let needle = code.trim();
        if needle.is_empty() {
            return None;
        }
        self.dtcs
            .iter()
            .find(|d| d.code.eq_ignore_ascii_case(needle))
    }

    pub fn lookup_dtc_all(&self, code: &str) -> Vec<&SpringDtc> {
        let needle = code.trim();
        if needle.is_empty() {
            return Vec::new();
        }
        self.dtcs
            .iter()
            .filter(|d| d.code.eq_ignore_ascii_case(needle))
            .collect()
    }

    pub fn lookup_dtc_json(&self, code: &str) -> Json {
        self.lookup_dtc(code)
            .map(SpringDtc::to_json)
            .unwrap_or(Json::Null)
    }

    /// Token AND search over file, ECU, code and description. An empty query
    /// or `limit == 0` returns no results. Order is deterministic (file name,
    /// then source row).
    pub fn search_dtcs(&self, query: &str, limit: usize) -> Vec<&SpringDtc> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for dtc in &self.dtcs {
            if token_search_match(
                query,
                &[&dtc.file, &dtc.ecu, &dtc.code, &dtc.description],
            ) {
                out.push(dtc);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn search_dtcs_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search_dtcs(query, limit)
                .into_iter()
                .map(SpringDtc::to_json)
                .collect(),
        )
    }

    /// Token AND search over parsed Spring fields.
    pub fn search_fields(&self, query: &str, limit: usize) -> Vec<&SpringField> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for field in &self.fields {
            if token_search_match(
                query,
                &[
                    &field.file,
                    &field.frame_id,
                    &field.request_id,
                    &field.response_id,
                    &field.name,
                    &field.unit,
                ],
            ) {
                out.push(field);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn search_fields_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search_fields(query, limit)
                .into_iter()
                .map(SpringField::to_json)
                .collect(),
        )
    }

    pub fn find_field_by_did(&self, did: u16) -> Option<&SpringField> {
        self.fields.iter().find(|f| f.did == Some(did))
    }

    /// Deterministic summary JSON with fixed object key order.
    pub fn summary_json(&self) -> Json {
        jobj(vec![
            ("root", jstr(&self.root)),
            ("ecus", jnum(self.ecus.len())),
            ("dtcs", spring_category_json(&self.dtc_files)),
            ("fields", spring_category_json(&self.field_files)),
            ("tests", spring_category_json(&self.test_files)),
            ("frames", spring_category_json(&self.frame_files)),
        ])
    }
}

// ---------------------------------------------------------------------------
// K9K PID CSVs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct K9kPid {
    pub file: String,
    pub name: String,
    pub short_name: String,
    pub mode_and_pid: String,
    /// Grounded UDS `0x22` DID for 6-hex `22xxxx` ModeAndPID values.
    pub did: Option<u16>,
    pub equation: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub units: String,
    pub header: String,
    pub eval_ok: bool,
}

impl K9kPid {
    pub fn eval_bytes(&self, bytes: &[u8]) -> Result<f64> {
        Equation::parse(&self.equation)?.eval(bytes)
    }

    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("name", jstr(&self.name)),
            ("short_name", jstr(&self.short_name)),
            ("mode_and_pid", jstr(&self.mode_and_pid)),
            (
                "did",
                self.did
                    .map(|did| Json::String(format!("{did:04X}")))
                    .unwrap_or(Json::Null),
            ),
            ("equation", jstr(&self.equation)),
            (
                "min",
                self.min.map(Json::Number).unwrap_or(Json::Null),
            ),
            (
                "max",
                self.max.map(Json::Number).unwrap_or(Json::Null),
            ),
            ("units", jstr(&self.units)),
            ("header", jstr(&self.header)),
            ("eval_ok", Json::Bool(self.eval_ok)),
        ])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct K9kFileSummary {
    pub file: String,
    pub rows: usize,
    pub parsed: usize,
    pub skipped: usize,
}

impl K9kFileSummary {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("file", jstr(&self.file)),
            ("rows", jnum(self.rows)),
            ("parsed", jnum(self.parsed)),
            ("skipped", jnum(self.skipped)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct K9kPidCatalog {
    pub root: String,
    pub file_summaries: Vec<K9kFileSummary>,
    pub pids: Vec<K9kPid>,
}

fn k9k_did_from_mode_pid(mode_and_pid: &str) -> Option<u16> {
    let text = mode_and_pid.trim();
    if text.len() != 6 || !is_hex_str(text) {
        return None;
    }
    let num = u32::from_str_radix(text, 16).ok()?;
    if (num >> 16) == 0x22 {
        Some((num & 0xFFFF) as u16)
    } else {
        None
    }
}

const K9K_COLUMNS: [&str; 8] = [
    "name",
    "shortname",
    "modeandpid",
    "equation",
    "minvalue",
    "maxvalue",
    "units",
    "header",
];

/// Parse one K9K Torque-style PID CSV text. Returns the parsed rows and a
/// per-file summary. Rows whose width does not match the header (the four
/// shifted rows in the real K9K 836 file) or with empty/non-hex required
/// fields are counted in `skipped`; malformed CSV quoting or a missing
/// required header column returns [`Error::Protocol`].
pub fn parse_k9k_pid_csv(
    input: &str,
    rel_path: &str,
) -> Result<(Vec<K9kPid>, K9kFileSummary)> {
    let mut pids = Vec::new();
    let mut header: Option<(usize, Vec<usize>)> = None;
    let mut rows = 0usize;
    let mut skipped = 0usize;
    for (line_idx, raw) in input.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw.trim_start_matches('\u{feff}');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('~') {
            continue;
        }
        let ctx = format!("{rel_path}:{line_no}");
        let fields = split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
        if header.is_none() {
            let (width, idxs) = header_indexes(&fields, &K9K_COLUMNS, &ctx)?;
            header = Some((width, idxs));
            continue;
        }
        rows += 1;
        let (width, idxs) = header.as_ref().expect("header set above");
        if fields.len() != *width {
            skipped += 1;
            continue;
        }
        let get = |n: usize| fields[idxs[n]].trim();
        let name = get(0).to_string();
        let short_name = get(1).to_string();
        let mode_and_pid = get(2).to_string();
        let equation = get(3).to_string();
        if name.is_empty()
            || mode_and_pid.is_empty()
            || equation.is_empty()
            || !is_hex_str(&mode_and_pid)
        {
            skipped += 1;
            continue;
        }
        let parse_opt = |raw: &str| -> Option<f64> {
            if raw.is_empty() {
                None
            } else {
                raw.parse::<f64>().ok().filter(|n| n.is_finite())
            }
        };
        let min = parse_opt(get(4));
        let max = parse_opt(get(5));
        let units = get(6).to_string();
        let header_id = get(7).to_string();
        let eval_ok = Equation::parse(&equation).is_ok();
        let did = k9k_did_from_mode_pid(&mode_and_pid);
        pids.push(K9kPid {
            file: rel_path.to_string(),
            name,
            short_name,
            mode_and_pid,
            did,
            equation,
            min,
            max,
            units,
            header: header_id,
            eval_ok,
        });
    }
    if header.is_none() {
        return Err(Error::Protocol(format!(
            "{rel_path}: missing CSV header row"
        )));
    }
    let summary = K9kFileSummary {
        file: rel_path.to_string(),
        rows,
        parsed: pids.len(),
        skipped,
    };
    Ok((pids, summary))
}

fn collect_csv_files_recursive(root: &Path) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let entries =
            fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
        for entry in entries {
            let entry = entry.map_err(|e| Error::Io(format!("read_dir {}: {e}", dir.display())))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| Error::Io(format!("stat {}: {e}", path.display())))?;
            if meta.is_dir() {
                walk(&path, out)?;
            } else if meta.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
            {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if !root.is_dir() {
        return Err(Error::Io(format!(
            "K9K PID directory not found: {}",
            root.display()
        )));
    }
    walk(root, &mut out)?;
    out.sort();
    Ok(out)
}

fn find_k9k_dir(input: &Path) -> Result<PathBuf> {
    let nested = input.join("k9k-pids");
    if nested.is_dir() {
        return Ok(nested);
    }
    if input.is_dir() {
        return Ok(input.to_path_buf());
    }
    Err(Error::Io(format!(
        "K9K PID directory not found: {}",
        input.display()
    )))
}

/// Load every `*.csv` under the K9K PID directory (recursively, sorted by
/// relative path). `dir` may point at the `k9k-pids` directory itself or at
/// the parent `renault` directory containing `k9k-pids/`.
pub fn load_k9k_pids(dir: &str) -> Result<K9kPidCatalog> {
    let root = find_k9k_dir(Path::new(dir))?;
    let files = collect_csv_files_recursive(&root)?;
    if files.is_empty() {
        return Err(Error::Io(format!(
            "no K9K PID CSV files found under {}",
            root.display()
        )));
    }
    let mut file_summaries = Vec::new();
    let mut pids = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text = read_text(&path)?;
        let (mut parsed, summary) = parse_k9k_pid_csv(&text, &rel)?;
        pids.append(&mut parsed);
        file_summaries.push(summary);
    }
    Ok(K9kPidCatalog {
        root: root.to_string_lossy().to_string(),
        file_summaries,
        pids,
    })
}

impl K9kPidCatalog {
    pub fn total_rows(&self) -> usize {
        self.file_summaries.iter().map(|f| f.rows).sum()
    }

    pub fn total_parsed(&self) -> usize {
        self.file_summaries.iter().map(|f| f.parsed).sum()
    }

    pub fn total_skipped(&self) -> usize {
        self.file_summaries.iter().map(|f| f.skipped).sum()
    }

    /// First row with an exact (case-insensitive) ShortName in deterministic
    /// file/row order.
    pub fn find_by_short_name(&self, short_name: &str) -> Option<&K9kPid> {
        let needle = short_name.trim();
        if needle.is_empty() {
            return None;
        }
        self.pids
            .iter()
            .find(|p| p.short_name.eq_ignore_ascii_case(needle))
    }

    pub fn find_by_short_name_all(&self, short_name: &str) -> Vec<&K9kPid> {
        let needle = short_name.trim();
        if needle.is_empty() {
            return Vec::new();
        }
        self.pids
            .iter()
            .filter(|p| p.short_name.eq_ignore_ascii_case(needle))
            .collect()
    }

    pub fn find_by_short_name_json(&self, short_name: &str) -> Json {
        self.find_by_short_name(short_name)
            .map(K9kPid::to_json)
            .unwrap_or(Json::Null)
    }

    /// Token AND search across file, name, ShortName, ModeAndPID, DID,
    /// equation, units and Header. Empty query or `limit == 0` returns no
    /// results; order is deterministic file-row order.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&K9kPid> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for pid in &self.pids {
            let did_hex = pid.did.map(|d| format!("{d:04X}"));
            let mut fields: Vec<&str> = vec![
                &pid.file,
                &pid.name,
                &pid.short_name,
                &pid.mode_and_pid,
                &pid.equation,
                &pid.units,
                &pid.header,
            ];
            if let Some(ref did) = did_hex {
                fields.push(did);
            }
            if token_search_match(query, &fields) {
                out.push(pid);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search(query, limit)
                .into_iter()
                .map(K9kPid::to_json)
                .collect(),
        )
    }

    pub fn summary_json(&self) -> Json {
        let unique_short_names: BTreeSet<&str> = self
            .pids
            .iter()
            .map(|p| p.short_name.as_str())
            .collect();
        jobj(vec![
            ("root", jstr(&self.root)),
            ("files", jnum(self.file_summaries.len())),
            ("rows", jnum(self.total_rows())),
            ("parsed", jnum(self.total_parsed())),
            ("skipped", jnum(self.total_skipped())),
            ("unique_short_names", jnum(unique_short_names.len())),
            (
                "file_summaries",
                Json::Array(
                    self.file_summaries
                        .iter()
                        .map(K9kFileSummary::to_json)
                        .collect(),
                ),
            ),
        ])
    }
}

// ---------------------------------------------------------------------------
// Renault 5 E-Tech OBD ECUs / 29-bit PIDs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct R5Ecu {
    pub bus: String,
    pub request_id: String,
    pub request_id_num: u32,
    pub response_id: String,
    pub response_id_num: u32,
    pub renault_address: String,
    pub function_en: String,
    pub function_fr: String,
    pub ddt_acronym: String,
    pub supplier: String,
    pub network_name_f011: String,
    pub part_number_f187: String,
    pub software_number_f188: String,
    pub hardware_number_f191: String,
    pub vdiag_f1a0: String,
    pub readable_dids: String,
    pub confidence: Option<u32>,
}

impl R5Ecu {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("bus", jstr(&self.bus)),
            ("request_id", jstr(&self.request_id)),
            ("request_id_num", jnum(self.request_id_num as usize)),
            ("response_id", jstr(&self.response_id)),
            ("response_id_num", jnum(self.response_id_num as usize)),
            ("renault_address", jstr(&self.renault_address)),
            ("function_en", jstr(&self.function_en)),
            ("function_fr", jstr(&self.function_fr)),
            ("ddt_acronym", jstr(&self.ddt_acronym)),
            ("supplier", jstr(&self.supplier)),
            ("network_name_f011", jstr(&self.network_name_f011)),
            ("part_number_f187", jstr(&self.part_number_f187)),
            ("software_number_f188", jstr(&self.software_number_f188)),
            ("hardware_number_f191", jstr(&self.hardware_number_f191)),
            ("vdiag_f1a0", jstr(&self.vdiag_f1a0)),
            ("readable_dids", jstr(&self.readable_dids)),
            (
                "confidence",
                self.confidence
                    .map(|c| jnum(c as usize))
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct R5Pid {
    pub ecu: String,
    pub request_id: String,
    pub did: String,
    pub did_num: u16,
    pub length_bytes: u32,
    pub status: String,
    pub confidence: Option<u32>,
    pub evidence: String,
    pub meaning_en: String,
    pub meaning_fr: String,
    pub decoding_en: String,
    pub decoding_fr: String,
    pub example: String,
    pub notes_en: String,
    pub notes_fr: String,
}

impl R5Pid {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("ecu", jstr(&self.ecu)),
            ("request_id", jstr(&self.request_id)),
            ("did", jstr(&self.did)),
            ("did_num", jnum(self.did_num as usize)),
            ("length_bytes", jnum(self.length_bytes as usize)),
            ("status", jstr(&self.status)),
            (
                "confidence",
                self.confidence
                    .map(|c| jnum(c as usize))
                    .unwrap_or(Json::Null),
            ),
            ("evidence", jstr(&self.evidence)),
            ("meaning_en", jstr(&self.meaning_en)),
            ("meaning_fr", jstr(&self.meaning_fr)),
            ("decoding_en", jstr(&self.decoding_en)),
            ("decoding_fr", jstr(&self.decoding_fr)),
            ("example", jstr(&self.example)),
            ("notes_en", jstr(&self.notes_en)),
            ("notes_fr", jstr(&self.notes_fr)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct R5EtechCatalog {
    pub root: String,
    pub ecus: Vec<R5Ecu>,
    pub pids: Vec<R5Pid>,
}

const R5_ECU_COLUMNS: [&str; 15] = [
    "bus",
    "requestid",
    "responseid",
    "renaultaddress",
    "functionen",
    "functionfr",
    "ddtacronym",
    "supplier",
    "networknamef011",
    "partnumberf187",
    "softwarenumberf188",
    "hardwarenumberf191",
    "vdiagf1a0",
    "readabledids",
    "confidence",
];

const R5_PID_COLUMNS: [&str; 14] = [
    "ecu",
    "requestid",
    "did",
    "lengthbytes",
    "status",
    "confidence",
    "evidence",
    "meaningen",
    "meaningfr",
    "decodingen",
    "decodingfr",
    "example",
    "notesen",
    "notesfr",
];

/// Parse `data/ecus.csv` (25 rows in the real corpus).
pub fn parse_r5_ecus_csv(input: &str) -> Result<Vec<R5Ecu>> {
    let mut ecus = Vec::new();
    let mut header: Option<(usize, Vec<usize>)> = None;
    for (line_idx, raw) in input.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw.trim_start_matches('\u{feff}');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let ctx = format!("r5/ecus.csv:{line_no}");
        let fields = split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
        if header.is_none() {
            let (width, idxs) = header_indexes(&fields, &R5_ECU_COLUMNS, &ctx)?;
            header = Some((width, idxs));
            continue;
        }
        let (width, idxs) = header.as_ref().expect("header set above");
        if fields.len() != *width {
            return Err(Error::Protocol(format!(
                "{ctx}: expected {} columns, got {}",
                width,
                fields.len()
            )));
        }
        let get = |n: usize| fields[idxs[n]].trim();
        let ctx_row = format!("{ctx} (renault_address {:?})", get(3));
        let bus = get(0).to_string();
        let request_id = get(1).to_ascii_uppercase();
        let response_id = get(2).to_ascii_uppercase();
        let request_id_num = parse_hex_u32(&request_id, &format!("{ctx_row}: request_id"))?;
        let response_id_num = parse_hex_u32(&response_id, &format!("{ctx_row}: response_id"))?;
        let confidence = if get(14).is_empty() {
            None
        } else {
            Some(get(14).parse::<u32>().map_err(|e| {
                Error::Protocol(format!("{ctx_row}: invalid confidence {:?}: {e}", get(14)))
            })?)
        };
        if bus.is_empty() {
            return Err(Error::Protocol(format!("{ctx_row}: empty bus")));
        }
        ecus.push(R5Ecu {
            bus,
            request_id,
            request_id_num,
            response_id,
            response_id_num,
            renault_address: get(3).to_ascii_uppercase(),
            function_en: get(4).to_string(),
            function_fr: get(5).to_string(),
            ddt_acronym: get(6).to_string(),
            supplier: get(7).to_string(),
            network_name_f011: get(8).to_string(),
            part_number_f187: get(9).to_string(),
            software_number_f188: get(10).to_string(),
            hardware_number_f191: get(11).to_string(),
            vdiag_f1a0: get(12).to_string(),
            readable_dids: get(13).to_string(),
            confidence,
        });
    }
    if header.is_none() {
        return Err(Error::Protocol(
            "r5/ecus.csv: missing CSV header row".into(),
        ));
    }
    Ok(ecus)
}

/// Parse `data/pids-29bit.csv` (2761 rows in the real corpus).
pub fn parse_r5_pids_csv(input: &str) -> Result<Vec<R5Pid>> {
    let mut pids = Vec::new();
    let mut header: Option<(usize, Vec<usize>)> = None;
    for (line_idx, raw) in input.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = raw.trim_start_matches('\u{feff}');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let ctx = format!("r5/pids-29bit.csv:{line_no}");
        let fields = split_csv_line(line).map_err(|e| Error::Protocol(format!("{ctx}: {e}")))?;
        if header.is_none() {
            let (width, idxs) = header_indexes(&fields, &R5_PID_COLUMNS, &ctx)?;
            header = Some((width, idxs));
            continue;
        }
        let (width, idxs) = header.as_ref().expect("header set above");
        if fields.len() != *width {
            return Err(Error::Protocol(format!(
                "{ctx}: expected {} columns, got {}",
                width,
                fields.len()
            )));
        }
        let get = |n: usize| fields[idxs[n]].trim();
        let ecu = get(0).to_ascii_uppercase();
        let request_id = get(1).to_ascii_uppercase();
        let did = get(2).to_ascii_uppercase();
        let ctx_row = format!("{ctx} ({ecu} DID {did:?})");
        if ecu.is_empty() {
            return Err(Error::Protocol(format!("{ctx_row}: empty ecu")));
        }
        let _ = parse_hex_u32(&request_id, &format!("{ctx_row}: request_id"))?;
        let did_num = parse_hex_u16(&did, &format!("{ctx_row}: did"))?;
        let length_bytes = get(3).parse::<u32>().map_err(|e| {
            Error::Protocol(format!(
                "{ctx_row}: invalid length_bytes {:?}: {e}",
                get(3)
            ))
        })?;
        let status = get(4).to_string();
        if status.is_empty() {
            return Err(Error::Protocol(format!("{ctx_row}: empty status")));
        }
        let confidence = if get(5).is_empty() {
            None
        } else {
            Some(get(5).parse::<u32>().map_err(|e| {
                Error::Protocol(format!("{ctx_row}: invalid confidence {:?}: {e}", get(5)))
            })?)
        };
        pids.push(R5Pid {
            ecu,
            request_id,
            did: format!("{did_num:04X}"),
            did_num,
            length_bytes,
            status,
            confidence,
            evidence: get(6).to_string(),
            meaning_en: get(7).to_string(),
            meaning_fr: get(8).to_string(),
            decoding_en: get(9).to_string(),
            decoding_fr: get(10).to_string(),
            example: get(11).to_string(),
            notes_en: get(12).to_string(),
            notes_fr: get(13).to_string(),
        });
    }
    if header.is_none() {
        return Err(Error::Protocol(
            "r5/pids-29bit.csv: missing CSV header row".into(),
        ));
    }
    Ok(pids)
}

fn find_r5_data_dir(input: &Path) -> Result<PathBuf> {
    let candidates = [
        input.join("renault-5-e-tech-obd/data"),
        input.join("data"),
        input.to_path_buf(),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("ecus.csv").is_file() && p.join("pids-29bit.csv").is_file())
        .ok_or_else(|| {
            Error::Io(format!(
                "Renault 5 E-Tech data (ecus.csv + pids-29bit.csv) not found under {}",
                input.display()
            ))
        })
}

/// Load Renault 5 E-Tech `ecus.csv` and `pids-29bit.csv`.
///
/// `dir` may point directly at the `data/` directory, at the
/// `renault-5-e-tech-obd/` repository root, or at the parent `renault/`
/// directory containing `renault-5-e-tech-obd/`.
pub fn load_r5_etech_pids(dir: &str) -> Result<R5EtechCatalog> {
    let root = find_r5_data_dir(Path::new(dir))?;
    let ecus = parse_r5_ecus_csv(&read_text(&root.join("ecus.csv"))?)?;
    let pids = parse_r5_pids_csv(&read_text(&root.join("pids-29bit.csv"))?)?;
    Ok(R5EtechCatalog {
        root: root.to_string_lossy().to_string(),
        ecus,
        pids,
    })
}

fn parse_did_query(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let text = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if !is_hex_str(text) {
        return None;
    }
    u16::from_str_radix(text, 16).ok()
}

impl R5EtechCatalog {
    pub fn find_ecu_by_address(&self, address: &str) -> Option<&R5Ecu> {
        let needle = address.trim();
        if needle.is_empty() {
            return None;
        }
        self.ecus
            .iter()
            .find(|e| e.renault_address.eq_ignore_ascii_case(needle))
    }

    pub fn find_ecu_by_acronym(&self, acronym: &str) -> Option<&R5Ecu> {
        let needle = acronym.trim();
        if needle.is_empty() {
            return None;
        }
        self.ecus
            .iter()
            .find(|e| e.ddt_acronym.eq_ignore_ascii_case(needle))
    }

    /// Address first, then DDT acronym, then case-insensitive substring over
    /// function/address/acronym/supplier.
    pub fn find_ecu(&self, query: &str) -> Option<&R5Ecu> {
        if let Some(ecu) = self.find_ecu_by_address(query) {
            return Some(ecu);
        }
        if let Some(ecu) = self.find_ecu_by_acronym(query) {
            return Some(ecu);
        }
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.ecus.iter().find(|e| {
            e.function_en.to_lowercase().contains(&needle)
                || e.function_fr.to_lowercase().contains(&needle)
                || e.supplier.to_lowercase().contains(&needle)
        })
    }

    pub fn find_ecu_json(&self, query: &str) -> Json {
        self.find_ecu(query)
            .map(R5Ecu::to_json)
            .unwrap_or(Json::Null)
    }

    fn resolve_ecu_address(&self, ecu_id: &str) -> Option<String> {
        if let Some(ecu) = self.find_ecu_by_address(ecu_id) {
            return Some(ecu.renault_address.clone());
        }
        if let Some(ecu) = self.find_ecu_by_acronym(ecu_id) {
            if !ecu.renault_address.is_empty() {
                return Some(ecu.renault_address.clone());
            }
        }
        None
    }

    /// Look up one PID by ECU address/acronym and DID (hex, optional `0x`).
    pub fn lookup_did(&self, ecu_id: &str, did: &str) -> Option<&R5Pid> {
        let address = self.resolve_ecu_address(ecu_id)?;
        let did_num = parse_did_query(did)?;
        self.pids
            .iter()
            .find(|p| p.ecu.eq_ignore_ascii_case(&address) && p.did_num == did_num)
    }

    pub fn lookup_did_json(&self, ecu_id: &str, did: &str) -> Json {
        self.lookup_did(ecu_id, did)
            .map(R5Pid::to_json)
            .unwrap_or(Json::Null)
    }

    pub fn pids_for_ecu(&self, ecu_id: &str) -> Vec<&R5Pid> {
        let Some(address) = self.resolve_ecu_address(ecu_id) else {
            return Vec::new();
        };
        self.pids
            .iter()
            .filter(|p| p.ecu.eq_ignore_ascii_case(&address))
            .collect()
    }

    /// Token AND search across PID fields plus the associated ECU function,
    /// acronym and supplier metadata. Empty query or `limit == 0` returns no
    /// results; source row order is preserved.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&R5Pid> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let ecu_by_addr: BTreeMap<&str, &R5Ecu> = self
            .ecus
            .iter()
            .filter(|e| !e.renault_address.is_empty())
            .map(|e| (e.renault_address.as_str(), e))
            .collect();
        let mut out = Vec::new();
        for pid in &self.pids {
            let mut fields = vec![
                pid.ecu.as_str(),
                pid.request_id.as_str(),
                pid.did.as_str(),
                pid.status.as_str(),
                pid.evidence.as_str(),
                pid.meaning_en.as_str(),
                pid.meaning_fr.as_str(),
                pid.decoding_en.as_str(),
                pid.decoding_fr.as_str(),
                pid.example.as_str(),
                pid.notes_en.as_str(),
                pid.notes_fr.as_str(),
            ];
            if let Some(ecu) = ecu_by_addr.get(pid.ecu.as_str()) {
                fields.push(ecu.function_en.as_str());
                fields.push(ecu.function_fr.as_str());
                fields.push(ecu.ddt_acronym.as_str());
                fields.push(ecu.supplier.as_str());
            }
            if token_search_match(query, &fields) {
                out.push(pid);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search(query, limit)
                .into_iter()
                .map(R5Pid::to_json)
                .collect(),
        )
    }

    pub fn summary_json(&self) -> Json {
        let mut buses: BTreeMap<String, usize> = BTreeMap::new();
        for ecu in &self.ecus {
            *buses.entry(ecu.bus.clone()).or_insert(0) += 1;
        }
        let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
        let mut evidence: BTreeMap<String, usize> = BTreeMap::new();
        let mut confidence: BTreeMap<String, usize> = BTreeMap::new();
        for pid in &self.pids {
            *statuses.entry(pid.status.clone()).or_insert(0) += 1;
            let ev = if pid.evidence.is_empty() {
                "none".to_string()
            } else {
                pid.evidence.clone()
            };
            *evidence.entry(ev).or_insert(0) += 1;
            let conf = pid
                .confidence
                .map(|c| c.to_string())
                .unwrap_or_else(|| "none".to_string());
            *confidence.entry(conf).or_insert(0) += 1;
        }
        let map_to_json = |map: BTreeMap<String, usize>| -> Json {
            Json::Object(map.into_iter().map(|(k, v)| (k, jnum(v))).collect())
        };
        jobj(vec![
            ("root", jstr(&self.root)),
            ("ecus", jnum(self.ecus.len())),
            ("pids", jnum(self.pids.len())),
            ("buses", map_to_json(buses)),
            ("statuses", map_to_json(statuses)),
            ("evidence", map_to_json(evidence)),
            ("confidence", map_to_json(confidence)),
        ])
    }
}

// ---------------------------------------------------------------------------
// Renault DF / DTC / P-code map
// ---------------------------------------------------------------------------

/// Marker used by the source table when a DF code has no OBD/DTC equivalent.
pub const DF_NO_OBD_MARKER: &str = "—";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenaultDfEntry {
    pub df_code: String,
    /// Raw OBD column as stored (`"DTC0613 / P0613"`, `"DTCC100"`, `"—"`).
    pub obd_raw: String,
    pub dtc_code: Option<String>,
    pub p_code: Option<String>,
    /// Individual OBD tokens indexed in `obd_to_df` (empty for `—`).
    pub obd_codes: Vec<String>,
    pub description: String,
}

impl RenaultDfEntry {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("df_code", jstr(&self.df_code)),
            ("obd_raw", jstr(&self.obd_raw)),
            (
                "dtc_code",
                self.dtc_code
                    .as_deref()
                    .map(jstr)
                    .unwrap_or(Json::Null),
            ),
            (
                "p_code",
                self.p_code.as_deref().map(jstr).unwrap_or(Json::Null),
            ),
            (
                "obd_codes",
                Json::Array(self.obd_codes.iter().map(|c| jstr(c)).collect()),
            ),
            ("description", jstr(&self.description)),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenaultDfPcodeMap {
    /// Every DF code (including `—` rows) → raw OBD label.
    pub df_to_obd: BTreeMap<String, String>,
    /// Each individual OBD token (`DTC0613`, `P0613`, `DTCC100`, ...) → DF code.
    pub obd_to_df: BTreeMap<String, String>,
    /// Detailed rows keyed by DF code.
    pub entries: BTreeMap<String, RenaultDfEntry>,
}

fn validate_dtc_code(code: &str, ctx: &str) -> Result<()> {
    let rest = code.strip_prefix("DTC").unwrap_or("");
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid DTC token {code:?} (expected DTCxxxx or DTCCxxx)"
        )));
    }
    Ok(())
}

fn validate_p_code(code: &str, ctx: &str) -> Result<()> {
    let rest = code.strip_prefix('P').unwrap_or("");
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid P-code token {code:?} (expected Pxxxx)"
        )));
    }
    Ok(())
}

type DfObdColumn = (String, Option<String>, Option<String>, Vec<String>);

fn parse_df_obd_column(
    raw: &str,
    df_code: &str,
    ctx: &str,
) -> Result<DfObdColumn> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::Protocol(format!(
            "{ctx}: empty OBD mapping for {df_code}"
        )));
    }
    if trimmed == DF_NO_OBD_MARKER || trimmed == "-" {
        return Ok((trimmed.to_string(), None, None, Vec::new()));
    }
    let parts: Vec<&str> = trimmed.split('/').map(str::trim).collect();
    if parts.len() > 2 {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid OBD mapping {raw:?} for {df_code} (too many '/')"
        )));
    }
    if parts.len() == 2 {
        let dtc = parts[0].to_ascii_uppercase();
        let p_code = parts[1].to_ascii_uppercase();
        validate_dtc_code(&dtc, ctx)?;
        validate_p_code(&p_code, ctx)?;
        let codes = vec![dtc.clone(), p_code.clone()];
        Ok((trimmed.to_string(), Some(dtc), Some(p_code), codes))
    } else {
        let dtc = parts[0].to_ascii_uppercase();
        validate_dtc_code(&dtc, ctx)?;
        Ok((
            trimmed.to_string(),
            Some(dtc.clone()),
            None,
            vec![dtc],
        ))
    }
}

fn validate_df_code(raw: &str, ctx: &str) -> Result<String> {
    let code = raw.trim().to_ascii_uppercase();
    let rest = code.strip_prefix("DF").unwrap_or("");
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::Protocol(format!(
            "{ctx}: invalid DF code {raw:?} (expected DFxxx)"
        )));
    }
    Ok(code)
}

/// Parse the Renault DF → DTC/P-code JSON table.
///
/// The input is a JSON array of `[df_code, obd_label, description]` string
/// triples. Parsing rules:
///
/// * `obd_label` of `—` (U+2014; ASCII `-` is also accepted) means no OBD
///   code: `dtc_code`/`p_code` are `None`, `obd_codes` is empty and no
///   `obd_to_df` key is created, while `df_to_obd` still preserves the marker.
/// * `DTC… / P…` creates both `dtc_code` and `p_code` and registers both
///   tokens in `obd_to_df`.
/// * A single `DTC…` token (including `DTCC100`) creates `dtc_code` only and
///   registers that token.
/// * DF codes and OBD tokens are trimmed and uppercased; duplicate DF codes or
///   duplicate OBD tokens are rejected, as are wrong JSON shapes, non-string
///   fields, invalid prefixes or empty descriptions.
pub fn parse_renault_df_pcode_map(input: &str) -> Result<RenaultDfPcodeMap> {
    let root = json::parse(input)?;
    let rows = root.as_array().ok_or_else(|| {
        Error::Protocol("renault DF pcode map: JSON root must be an array".into())
    })?;
    let mut df_to_obd = BTreeMap::new();
    let mut obd_to_df = BTreeMap::new();
    let mut entries = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        let ctx = format!("renault DF pcode map row {}", idx + 1);
        let cells = row
            .as_array()
            .ok_or_else(|| Error::Protocol(format!("{ctx}: row must be an array")))?;
        if cells.len() != 3 {
            return Err(Error::Protocol(format!(
                "{ctx}: expected 3 cells [df, obd, description], got {}",
                cells.len()
            )));
        }
        let raw_df = cells[0]
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{ctx}: DF code must be a string")))?;
        let raw_obd = cells[1]
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{ctx}: OBD label must be a string")))?;
        let raw_desc = cells[2]
            .as_str()
            .ok_or_else(|| Error::Protocol(format!("{ctx}: description must be a string")))?;
        let df_code = validate_df_code(raw_df, &ctx)?;
        let description = raw_desc.trim().to_string();
        if description.is_empty() {
            return Err(Error::Protocol(format!(
                "{ctx}: empty description for {df_code}"
            )));
        }
        if entries.contains_key(&df_code) {
            return Err(Error::Protocol(format!(
                "{ctx}: duplicate DF code {df_code}"
            )));
        }
        let (obd_raw, dtc_code, p_code, obd_codes) =
            parse_df_obd_column(raw_obd, &df_code, &ctx)?;
        for code in &obd_codes {
            if let Some(existing) = obd_to_df.insert(code.clone(), df_code.clone()) {
                return Err(Error::Protocol(format!(
                    "{ctx}: duplicate OBD token {code} (already mapped to {existing})"
                )));
            }
        }
        df_to_obd.insert(df_code.clone(), obd_raw.clone());
        entries.insert(
            df_code.clone(),
            RenaultDfEntry {
                df_code,
                obd_raw,
                dtc_code,
                p_code,
                obd_codes,
                description,
            },
        );
    }
    Ok(RenaultDfPcodeMap {
        df_to_obd,
        obd_to_df,
        entries,
    })
}

/// Load and parse `renault_df_dtc_pcode_leverandco.json`. If a directory is
/// supplied, the known file name is appended.
pub fn load_renault_df_pcode_map(path: &str) -> Result<RenaultDfPcodeMap> {
    let input = Path::new(path);
    let file = if input.is_dir() {
        input.join("renault_df_dtc_pcode_leverandco.json")
    } else {
        input.to_path_buf()
    };
    parse_renault_df_pcode_map(&read_text(&file)?)
}

impl RenaultDfPcodeMap {
    /// Look up a DF code (trimmed, case-insensitive).
    pub fn lookup_df(&self, df_code: &str) -> Option<&RenaultDfEntry> {
        let key = df_code.trim().to_ascii_uppercase();
        if key.is_empty() {
            return None;
        }
        self.entries.get(&key)
    }

    /// Look up an individual OBD token (`DTCxxxx`, `Pxxxx`, `DTCCxxx`).
    pub fn lookup_obd(&self, obd_code: &str) -> Option<&RenaultDfEntry> {
        let key = obd_code.trim().to_ascii_uppercase();
        if key.is_empty() {
            return None;
        }
        let df = self.obd_to_df.get(&key)?;
        self.entries.get(df)
    }

    /// Try a DF code first, then an individual OBD token. Also accepts the
    /// full raw label (`"DTC0613 / P0613"`) case-insensitively.
    pub fn lookup(&self, code: &str) -> Option<&RenaultDfEntry> {
        if let Some(entry) = self.lookup_df(code) {
            return Some(entry);
        }
        if let Some(entry) = self.lookup_obd(code) {
            return Some(entry);
        }
        let trimmed = code.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.entries
            .values()
            .find(|entry| entry.obd_raw.eq_ignore_ascii_case(trimmed))
    }

    pub fn lookup_json(&self, code: &str) -> Json {
        self.lookup(code)
            .map(RenaultDfEntry::to_json)
            .unwrap_or(Json::Null)
    }

    /// Token AND search across DF code, raw OBD label, OBD tokens and
    /// description. Empty query or `limit == 0` returns no results; results
    /// are in DF-code order.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&RenaultDfEntry> {
        if limit == 0 || query.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for entry in self.entries.values() {
            let mut fields = vec![
                entry.df_code.as_str(),
                entry.obd_raw.as_str(),
                entry.description.as_str(),
            ];
            for code in &entry.obd_codes {
                fields.push(code.as_str());
            }
            if token_search_match(query, &fields) {
                out.push(entry);
                if out.len() == limit {
                    break;
                }
            }
        }
        out
    }

    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        Json::Array(
            self.search(query, limit)
                .into_iter()
                .map(RenaultDfEntry::to_json)
                .collect(),
        )
    }

    pub fn summary_json(&self) -> Json {
        let dash_rows = self.entries.values().filter(|e| e.obd_codes.is_empty()).count();
        let mapped = self.entries.len() - dash_rows;
        let with_p_code = self.entries.values().filter(|e| e.p_code.is_some()).count();
        let dtc_codes = self
            .entries
            .values()
            .filter(|e| e.dtc_code.is_some())
            .count();
        let dtc_only = self
            .entries
            .values()
            .filter(|e| e.dtc_code.is_some() && e.p_code.is_none())
            .count();
        jobj(vec![
            ("entries", jnum(self.entries.len())),
            ("mapped", jnum(mapped)),
            ("unmapped", jnum(dash_rows)),
            ("obd_tokens", jnum(self.obd_to_df.len())),
            ("with_p_code", jnum(with_p_code)),
            ("dtc_only", jnum(dtc_only)),
            ("dtc_codes", jnum(dtc_codes)),
        ])
    }
}

// ---------------------------------------------------------------------------
// Bundle / combined summary helper for future CLI `renault-wp9`
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct RenaultWp9Bundle {
    pub root: String,
    pub spring: CanzeSpringCatalog,
    pub k9k: K9kPidCatalog,
    pub r5: R5EtechCatalog,
    pub df_pcode: RenaultDfPcodeMap,
}

/// Load all four WP9 Renault sources from one `data/renault` root.
pub fn load_renault_wp9(data_renault_dir: &str) -> Result<RenaultWp9Bundle> {
    let spring = load_canze_spring_dir(data_renault_dir)?;
    let k9k = load_k9k_pids(data_renault_dir)?;
    let r5 = load_r5_etech_pids(data_renault_dir)?;
    let df_path = Path::new(data_renault_dir).join("renault_df_dtc_pcode_leverandco.json");
    let df_pcode = load_renault_df_pcode_map(&df_path.to_string_lossy())?;
    Ok(RenaultWp9Bundle {
        root: data_renault_dir.to_string(),
        spring,
        k9k,
        r5,
        df_pcode,
    })
}

impl RenaultWp9Bundle {
    pub fn summary_json(&self) -> Json {
        jobj(vec![
            ("root", jstr(&self.root)),
            ("spring", self.spring.summary_json()),
            ("k9k", self.k9k.summary_json()),
            ("r5", self.r5.summary_json()),
            ("df_pcode", self.df_pcode.summary_json()),
        ])
    }

    /// Deterministic combined search JSON across the four catalogs. Each
    /// section is an array (source entries or R5 PID entries).
    pub fn search_json(&self, query: &str, limit: usize) -> Json {
        jobj(vec![
            ("spring_dtcs", self.spring.search_dtcs_json(query, limit)),
            ("spring_fields", self.spring.search_fields_json(query, limit)),
            ("k9k_pids", self.k9k.search_json(query, limit)),
            ("r5_pids", self.r5.search_json(query, limit)),
            ("df_pcode", self.df_pcode.search_json(query, limit)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn renault_root() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [
            manifest.join("../../data/renault"),
            PathBuf::from("data/renault"),
            PathBuf::from("../../data/renault"),
        ]
        .into_iter()
        .find(|p| p.is_dir())
    }

    fn spring() -> Option<&'static CanzeSpringCatalog> {
        static CACHE: OnceLock<Option<CanzeSpringCatalog>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = renault_root()?;
                Some(
                    load_canze_spring_dir(&root.to_string_lossy()).expect("load real Spring"),
                )
            })
            .as_ref()
    }

    fn k9k() -> Option<&'static K9kPidCatalog> {
        static CACHE: OnceLock<Option<K9kPidCatalog>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = renault_root()?;
                Some(load_k9k_pids(&root.to_string_lossy()).expect("load real K9K PIDs"))
            })
            .as_ref()
    }

    fn r5() -> Option<&'static R5EtechCatalog> {
        static CACHE: OnceLock<Option<R5EtechCatalog>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = renault_root()?;
                Some(load_r5_etech_pids(&root.to_string_lossy()).expect("load real R5 E-Tech"))
            })
            .as_ref()
    }

    fn df_map() -> Option<&'static RenaultDfPcodeMap> {
        static CACHE: OnceLock<Option<RenaultDfPcodeMap>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = renault_root()?;
                Some(
                    load_renault_df_pcode_map(&root.to_string_lossy())
                        .expect("load real DF/P-code map"),
                )
            })
            .as_ref()
    }

    fn temp_root(tag: &str) -> PathBuf {
        let base = PathBuf::from("/tmp/opencode");
        let _ = fs::create_dir_all(&base);
        let root = base.join(format!(
            "openlaunch-renault-wp9-{}-{tag}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn parse_json_str(value: &Json) -> Json {
        json::parse(&json::stringify(value)).expect("summary/search must be valid JSON")
    }

    // ---- Real Spring data -------------------------------------------------

    #[test]
    fn real_spring_counts_and_ecus() {
        let Some(cat) = spring() else { return; };
        assert_eq!(cat.ecus.len(), 18);
        assert_eq!(cat.dtcs.len(), 984);
        assert_eq!(cat.fields.len(), 16119);
        assert_eq!(cat.frames.len(), 33);

        assert_eq!(cat.dtc_files.len(), 17);
        assert_eq!(cat.field_files.len(), 19);
        assert_eq!(cat.test_files.len(), 17);
        assert_eq!(cat.frame_files.len(), 2);

        let sum = |files: &[SpringFileSummary]| -> (usize, usize, usize) {
            files.iter().fold((0, 0, 0), |(r, e, s), f| {
                (r + f.rows, e + f.entries, s + f.skipped)
            })
        };
        assert_eq!(sum(&cat.dtc_files), (984, 984, 0));
        assert_eq!(sum(&cat.field_files), (16120, 16119, 1));
        assert_eq!(sum(&cat.test_files), (1588, 1588, 0));
        assert_eq!(sum(&cat.frame_files), (33, 33, 0));

        let find_summary = |files: &[SpringFileSummary], name: &str| -> SpringFileSummary {
            files
                .iter()
                .find(|f| f.file == name)
                .unwrap_or_else(|| panic!("missing summary {name}"))
                .clone()
        };
        assert_eq!(
            find_summary(&cat.dtc_files, "AIRBAG_Dtcs.csv"),
            SpringFileSummary {
                file: "AIRBAG_Dtcs.csv".into(),
                rows: 47,
                entries: 47,
                skipped: 0
            }
        );
        assert_eq!(
            find_summary(&cat.dtc_files, "EVC_Dtcs.csv"),
            SpringFileSummary {
                file: "EVC_Dtcs.csv".into(),
                rows: 188,
                entries: 188,
                skipped: 0
            }
        );
        assert_eq!(
            find_summary(&cat.field_files, "EVC_Fields.csv"),
            SpringFileSummary {
                file: "EVC_Fields.csv".into(),
                rows: 1223,
                entries: 1222,
                skipped: 1
            }
        );
        assert_eq!(
            find_summary(&cat.field_files, "UCH_Fields.csv"),
            SpringFileSummary {
                file: "UCH_Fields.csv".into(),
                rows: 4303,
                entries: 4303,
                skipped: 0
            }
        );
        assert_eq!(
            find_summary(&cat.field_files, "_Fields.csv"),
            SpringFileSummary {
                file: "_Fields.csv".into(),
                rows: 414,
                entries: 414,
                skipped: 0
            }
        );
        assert_eq!(
            find_summary(&cat.field_files, "FFC_Fields.csv"),
            SpringFileSummary {
                file: "FFC_Fields.csv".into(),
                rows: 0,
                entries: 0,
                skipped: 0
            }
        );
        assert_eq!(
            find_summary(&cat.dtc_files, "_Dtcs.csv").entries,
            17
        );
        assert_eq!(
            find_summary(&cat.test_files, "_Tests.csv").entries,
            1
        );
        assert_eq!(
            find_summary(&cat.frame_files, "_Frames.csv").entries,
            17
        );
        assert_eq!(
            find_summary(&cat.frame_files, "FFC_Frames.csv").entries,
            16
        );

        let airbag = cat.find_ecu("airbag").expect("Airbag ECU");
        assert_eq!(airbag.name, "Airbag");
        assert_eq!(airbag.renault_id, 756);
        assert_eq!(airbag.net, "V");
        assert_eq!(airbag.networks, vec!["V".to_string()]);
        assert_eq!(airbag.from_id, "772");
        assert_eq!(airbag.from_id_num, 0x772);
        assert_eq!(airbag.to_id, "752");
        assert_eq!(airbag.to_id_num, 0x752);
        assert_eq!(airbag.mnemonic, "AIRBAG");
        assert!(airbag.aliases.is_empty());
        assert_eq!(airbag.get_dtc_response_ids, vec!["5902b9".to_string()]);
        assert_eq!(airbag.start_diag, "5003");
        assert!(!airbag.session_required);

        let evc = cat.find_ecu("EVC").expect("EVC ECU");
        assert_eq!(evc.name, "Electric Vehicle Controller EVC");
        assert_eq!(evc.renault_id, 946);
        assert_eq!(evc.net, "V;E");
        assert_eq!(evc.networks, vec!["V".to_string(), "E".to_string()]);
        assert_eq!(evc.from_id, "7ec");
        assert_eq!(evc.from_id_num, 0x7ec);
        assert_eq!(evc.to_id, "7e4");
        assert_eq!(evc.to_id_num, 0x7e4);
        assert_eq!(evc.mnemonic, "EVC");
        assert_eq!(evc.get_dtc_response_ids, vec!["5902af".to_string()]);
        assert_eq!(evc.start_diag, "50c0");

        let summary = cat.summary_json();
        assert_eq!(
            json::stringify(&summary),
            json::stringify(&cat.summary_json())
        );
        let parsed = parse_json_str(&summary);
        assert_eq!(parsed.get("ecus").and_then(Json::as_u32), Some(18));
        assert_eq!(
            parsed.get("dtcs").and_then(|j| j.get("rows")).and_then(Json::as_u32),
            Some(984)
        );
        assert_eq!(
            parsed
                .get("fields")
                .and_then(|j| j.get("entries"))
                .and_then(Json::as_u32),
            Some(16119)
        );
        assert_eq!(
            parsed
                .get("fields")
                .and_then(|j| j.get("skipped"))
                .and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            parsed
                .get("tests")
                .and_then(|j| j.get("entries"))
                .and_then(Json::as_u32),
            Some(1588)
        );
        assert_eq!(
            parsed
                .get("frames")
                .and_then(|j| j.get("entries"))
                .and_then(Json::as_u32),
            Some(33)
        );
    }

    #[test]
    fn real_spring_quirks_dtcs_fields_frames_lookup_search() {
        let Some(cat) = spring() else { return; };

        let airbag_dtc = cat
            .dtcs
            .iter()
            .find(|d| d.file == "AIRBAG_Dtcs.csv" && d.code == "8001")
            .expect("Airbag 8001 DTC");
        assert_eq!(airbag_dtc.ecu, "AIRBAG");
        assert_eq!(
            airbag_dtc.description,
            "DF072 CIRCUIT 1 FRONT AIRBAG DRIVER"
        );
        let evc_dtc = cat
            .dtcs
            .iter()
            .find(|d| d.file == "EVC_Dtcs.csv" && d.code == "11")
            .expect("EVC DTC 11");
        assert_eq!(evc_dtc.ecu, "EVC");
        assert_eq!(evc_dtc.description, "DF152 REVERSING LAMP CIRCUIT");

        // Unquoted commas inside descriptions are preserved (EVC 180, EMM 9231,
        // LBC 1B1F); a missing comma in ESP/TCU is recovered at first whitespace.
        assert_eq!(
            cat.dtcs
                .iter()
                .find(|d| d.file == "EVC_Dtcs.csv" && d.code == "180")
                .unwrap()
                .description,
            "Battery conditioning system (AC, CTP)"
        );
        assert_eq!(
            cat.dtcs
                .iter()
                .find(|d| d.file == "EMM_Dtcs.csv" && d.code == "9231")
                .unwrap()
                .description,
            "DF073 DAYTIME RUNNING LIGHT CIRCUIT, RIGHT"
        );
        assert_eq!(
            cat.dtcs
                .iter()
                .find(|d| d.file == "LBC_Dtcs.csv" && d.code == "1B1F")
                .unwrap()
                .description,
            "DF191 CURRENT SENSOR, DRIVE BATTERY"
        );
        assert_eq!(
            cat.dtcs
                .iter()
                .find(|d| d.file == "ESP_Dtcs.csv" && d.code == "E101")
                .unwrap()
                .description,
            "Lost communication with add. Display on vehicle CAN"
        );
        assert_eq!(
            cat.dtcs
                .iter()
                .find(|d| d.file == "TCU_Dtcs.csv" && d.code == "E148")
                .unwrap()
                .description,
            "Lost communication with Electronic Stability Control"
        );
        // Inline `#` comments are stripped like CanZE Dtcs.java.
        assert_eq!(
            cat.lookup_dtc("061263").expect("shared _Dtcs 061263").description,
            "BATTERY CHARGE CIRCUIT"
        );
        assert!(cat.lookup_dtc("8001").is_some());
        assert!(!cat.lookup_dtc_all("8001").is_empty());
        assert!(cat.lookup_dtc("NOPE9999").is_none());
        let hits = cat.search_dtcs("airbag driver", 10);
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|d| d.code == "8001"));
        let search_text = json::stringify(&cat.search_dtcs_json("airbag driver", 2));
        assert!(search_text.starts_with("[{\"file\":\"AIRBAG_Dtcs.csv\""));
        assert_eq!(cat.search_dtcs("", 10).len(), 0);
        assert_eq!(cat.search_dtcs("airbag", 0).len(), 0);

        let torque = cat
            .fields
            .iter()
            .find(|f| {
                f.file == "_Fields.csv"
                    && f.request_id == "222243"
                    && f.response_id == "622243"
            })
            .expect("grounded Spring field DID 2243");
        assert_eq!(torque.frame_id, "7ec");
        assert_eq!(torque.frame_id_num, 0x7ec);
        assert_eq!(torque.did, Some(0x2243));
        assert_eq!(
            torque.name,
            "Final effective torque request to the electric motor (EM)"
        );
        assert_eq!(torque.unit, "N·m");
        assert_eq!(cat.find_field_by_did(0x2243).map(|f| f.did), Some(Some(0x2243)));
        assert!(cat.search_fields("accelerator pedal", 5).iter().any(|f| f.request_id == "22202E"));
        assert!(cat.find_field_by_did(0xFFFF).is_none());

        let frame_airbag = cat
            .frames
            .iter()
            .find(|f| f.file == "_Frames.csv" && f.frame_id == "772")
            .expect("Spring frame 772");
        assert_eq!(frame_airbag.frame_id_num, 0x772);
        assert_eq!(frame_airbag.interval_zoe, 100);
        assert_eq!(frame_airbag.interval_flukan, 100);
        assert_eq!(frame_airbag.sending_ecu, "AIRBAG");
        assert!(cat
            .frames
            .iter()
            .any(|f| f.file == "_Frames.csv" && f.frame_id == "732" && f.sending_ecu == "RADIO"));
        assert!(cat
            .frames
            .iter()
            .any(|f| f.file == "_Frames.csv" && f.frame_id == "732" && f.sending_ecu == "NAV"));
        assert!(cat
            .frames
            .iter()
            .any(|f| f.file == "FFC_Frames.csv" && f.frame_id == "7b6" && f.sending_ecu == "LBC2"));
        assert_eq!(cat.find_ecu_json("AIRBAG").get("mnemonic").and_then(Json::as_str), Some("AIRBAG"));
        assert_eq!(json::stringify(&cat.find_ecu_json("missing")), "null");
        assert_eq!(json::stringify(&cat.lookup_dtc_json("missing")), "null");
    }

    // ---- Real K9K data ----------------------------------------------------

    #[test]
    fn real_k9k_counts_lookup_search_and_eval() {
        let Some(cat) = k9k() else { return; };
        assert_eq!(cat.file_summaries.len(), 4);
        assert_eq!(cat.pids.len(), 881);
        assert_eq!(cat.total_rows(), 885);
        assert_eq!(cat.total_parsed(), 881);
        assert_eq!(cat.total_skipped(), 4);

        let summaries: Vec<(String, usize, usize, usize)> = cat
            .file_summaries
            .iter()
            .map(|f| (f.file.clone(), f.rows, f.parsed, f.skipped))
            .collect();
        assert_eq!(
            summaries,
            vec![
                ("common_with_DPF/K9k_common.csv".to_string(), 196, 196, 0),
                ("k9k636/PR_7E0_7E8_11080_RU.csv".to_string(), 230, 230, 0),
                (
                    "k9k836/K9K_832_and_836_v.1.97.csv".to_string(),
                    255,
                    251,
                    4
                ),
                ("k9k837/PR_7E0_7E8_10706_RU.csv".to_string(), 204, 204, 0),
            ]
        );
        assert!(cat.pids.iter().all(|p| !p.name.contains("PR827")));
        assert!(cat.pids.iter().all(|p| !p.name.contains("PR828")));

        let pr064 = cat.find_by_short_name("PR064").expect("K9K PR064");
        assert_eq!(pr064.file, "common_with_DPF/K9k_common.csv");
        assert_eq!(pr064.name, "PR_ТЕМПЕРАТУРА ВОДЫ");
        assert_eq!(pr064.mode_and_pid, "222001");
        assert_eq!(pr064.did, Some(0x2001));
        assert_eq!(pr064.equation, "(1.0*((A*256+B)-2730))/10");
        assert_eq!(pr064.units, "*C");
        assert_eq!(pr064.header, "7E0");
        assert!(pr064.eval_ok);
        let eval = pr064.eval_bytes(&[0x0B, 0xB8]).expect("evaluate PR064");
        assert!((eval - 27.0).abs() < 1e-9);
        assert_eq!(cat.find_by_short_name("pr064").map(|p| p.name.as_str()), Some("PR_ТЕМПЕРАТУРА ВОДЫ"));
        assert_eq!(cat.find_by_short_name_all("PR064").len(), 3);
        assert!(cat.find_by_short_name("NO_SUCH_PID").is_none());

        let pr015 = cat.find_by_short_name("PR015").expect("K9K PR015");
        assert_eq!(pr015.mode_and_pid, "222004");
        assert_eq!(pr015.did, Some(0x2004));
        assert_eq!(pr015.equation, "(1.0*((A*256+B)-12800))/32");
        let pr015_eval = pr015.eval_bytes(&[0x32, 0x00]).unwrap();
        // (0x3200 - 12800) / 32 = (12800 - 12800) / 32 = 0 Nm
        assert!((pr015_eval - 0.0).abs() < 1e-9);

        let et001 = cat.find_by_short_name("Ignition").expect("K9K 836 valid row");
        assert_eq!(et001.file, "k9k836/K9K_832_and_836_v.1.97.csv");
        assert_eq!(et001.name, "[ET001] Плюс После Вкл. Зажиг. На Комп.");
        assert_eq!(et001.mode_and_pid, "22200E");
        assert_eq!(et001.did, Some(0x200E));
        assert_eq!(et001.header, "7E0");

        assert!(!cat.search("222001", 20).is_empty());
        assert!(cat.search("222001", 20).iter().any(|p| p.short_name == "PR064"));
        assert!(cat.search("PR_ТЕМПЕРАТУРА ВОДЫ", 5).iter().any(|p| p.short_name == "PR064"));
        assert!(cat.search("no such pid token", 5).is_empty());
        assert!(cat.search("PR064", 0).is_empty());
        let search_json = json::stringify(&cat.search_json("PR064", 2));
        assert!(search_json.starts_with("[{\"file\":"));
        assert!(json::parse(&search_json).is_ok());

        let summary = cat.summary_json();
        let parsed = parse_json_str(&summary);
        assert_eq!(parsed.get("files").and_then(Json::as_u32), Some(4));
        assert_eq!(parsed.get("rows").and_then(Json::as_u32), Some(885));
        assert_eq!(parsed.get("parsed").and_then(Json::as_u32), Some(881));
        assert_eq!(parsed.get("skipped").and_then(Json::as_u32), Some(4));
        assert_eq!(
            json::stringify(&cat.summary_json()),
            json::stringify(&summary)
        );
    }

    // ---- Real R5 E-Tech data ---------------------------------------------

    #[test]
    fn real_r5_counts_ecus_pids_lookup_search() {
        let Some(cat) = r5() else { return; };
        assert_eq!(cat.ecus.len(), 25);
        assert_eq!(cat.pids.len(), 2761);

        let db = cat.find_ecu_by_address("db").expect("R5 DB ECU");
        assert_eq!(db.bus, "29-bit");
        assert_eq!(db.request_id, "18DADBF1");
        assert_eq!(db.request_id_num, 0x18DADBF1);
        assert_eq!(db.response_id, "18DAF1DB");
        assert_eq!(db.response_id_num, 0x18DAF1DB);
        assert_eq!(db.renault_address, "DB");
        assert_eq!(db.ddt_acronym, "LBC");
        assert_eq!(db.function_en, "Traction battery BMS, energy control module");
        assert_eq!(db.supplier, "E2-CAD (e2cad)");
        assert_eq!(db.network_name_f011, "RE2CADBMS3");
        assert_eq!(db.part_number_f187, "293A00375R");
        assert_eq!(db.software_number_f188, "293867558R");
        assert_eq!(db.hardware_number_f191, "293A03395R");
        assert_eq!(db.vdiag_f1a0, "06");
        assert_eq!(db.readable_dids, "428");
        assert_eq!(db.confidence, Some(5));

        let inv = cat.find_ecu_by_acronym("inv-me").expect("R5 INV-ME");
        assert_eq!(inv.renault_address, "DF");
        assert_eq!(inv.request_id, "18DADFF1");
        assert_eq!(inv.response_id, "18DAF1DF");
        assert_eq!(inv.supplier, "Vitesco");
        assert_eq!(inv.part_number_f187, "291A51801R");
        assert_eq!(inv.software_number_f188, "291D71598R");
        assert_eq!(inv.hardware_number_f191, "291A53019R");
        assert_eq!(inv.vdiag_f1a0, "20");
        assert_eq!(inv.readable_dids, "663");
        assert_eq!(inv.confidence, Some(5));

        let last = cat.ecus.last().expect("last R5 ECU");
        assert_eq!(last.bus, "11-bit");
        assert_eq!(last.request_id, "7F1");
        assert_eq!(last.response_id, "7F9");
        assert_eq!(last.renault_address, "");
        assert!(last.function_en.starts_with("Unidentified"));
        assert_eq!(last.confidence, None);

        let soc = cat.lookup_did("DB", "9001").expect("R5 DB 9001 SOC");
        assert_eq!(soc.ecu, "DB");
        assert_eq!(soc.request_id, "18DADBF1");
        assert_eq!(soc.did, "9001");
        assert_eq!(soc.did_num, 0x9001);
        assert_eq!(soc.length_bytes, 2);
        assert_eq!(soc.status, "identified");
        assert_eq!(soc.confidence, Some(5));
        assert_eq!(soc.evidence, "measured");
        assert_eq!(
            soc.meaning_en,
            "Real state of charge of the pack, BSOC (%) (CanZE: Battery SOC(Zxx_bsoc_avg) ; Real State of Charge)"
        );
        assert!(soc.meaning_fr.starts_with("Charge réelle du pack, BSOC (%)"));
        assert_eq!(soc.decoding_en, "(raw - 300) x 0.01 [%]");
        assert_eq!(soc.example, "0x14B4 -> 50 %");
        assert!(!soc.notes_en.is_empty());
        assert_eq!(cat.lookup_did("LBC", "0x9001").map(|p| p.did.as_str()), Some("9001"));
        assert_eq!(cat.lookup_did("db", "9001").map(|p| p.did.as_str()), Some("9001"));

        let mask = cat.lookup_did("INV-ME", "0100").expect("R5 INV-ME 0100");
        assert_eq!(mask.ecu, "DF");
        assert_eq!(mask.length_bytes, 4);
        assert_eq!(mask.status, "identified");
        assert_eq!(mask.confidence, Some(5));
        assert_eq!(mask.evidence, "source");
        assert_eq!(mask.meaning_en, "Mask of supported DIDs 0101 to 0120");
        assert_eq!(mask.meaning_fr, "Masque des DIDs supportés 0101 à 0120");
        assert_eq!(mask.decoding_en, "");
        assert_eq!(mask.example, "");

        let motor = cat.lookup_did("DA", "019D").expect("R5 DA 019D motor speed");
        assert_eq!(motor.meaning_en, "Motor speed (rpm)");
        assert_eq!(motor.decoding_en, "raw-32768");
        assert_eq!(motor.length_bytes, 2);
        assert_eq!(motor.status, "identified");
        assert_eq!(motor.evidence, "measured");

        assert!(cat.lookup_did("DB", "FFFF").is_none());
        assert!(cat.lookup_did("NOPE", "9001").is_none());
        assert!(cat.find_ecu("no such function").is_none());

        assert_eq!(cat.pids_for_ecu("DB").len(), 428);
        assert_eq!(cat.pids_for_ecu("DA").len(), 1040);
        assert_eq!(cat.pids_for_ecu("DF").len(), 663);
        assert_eq!(cat.pids_for_ecu("DC").len(), 93);
        assert_eq!(cat.pids_for_ecu("2D").len(), 204);
        assert_eq!(cat.pids_for_ecu("98").len(), 82);
        assert_eq!(cat.pids_for_ecu("D4").len(), 118);
        assert_eq!(cat.pids_for_ecu("DD").len(), 133);
        assert_eq!(
            ["2D", "98", "D4", "DA", "DB", "DC", "DD", "DF"]
                .iter()
                .map(|a| cat.pids_for_ecu(a).len())
                .sum::<usize>(),
            2761
        );
        let count = |f: &dyn Fn(&R5Pid) -> bool| cat.pids.iter().filter(|p| f(p)).count();
        assert_eq!(count(&|p| p.status == "identified"), 801);
        assert_eq!(count(&|p| p.status == "probable"), 524);
        assert_eq!(count(&|p| p.status == "unknown"), 1436);
        assert_eq!(count(&|p| p.evidence == "measured"), 494);
        assert_eq!(count(&|p| p.evidence == "source"), 696);
        assert_eq!(count(&|p| p.evidence == "hypothesis"), 135);
        assert_eq!(count(&|p| p.evidence.is_empty()), 1436);

        let bsoc = cat.search("BSOC 9001", 10);
        assert!(bsoc.iter().any(|p| p.ecu == "DB" && p.did == "9001"));
        assert!(cat
            .search("state of charge", 10)
            .iter()
            .any(|p| p.ecu == "DB" && p.did == "9001"));
        assert!(cat
            .search("traction battery BMS", 10)
            .iter()
            .any(|p| p.ecu == "DB"));
        assert!(cat.search("no such token xyz", 5).is_empty());
        assert!(cat.search("BSOC", 0).is_empty());
        let search_text = json::stringify(&cat.search_json("BSOC 9001", 2));
        assert!(search_text.starts_with("[{\"ecu\":\"DB\""));
        assert!(json::parse(&search_text).is_ok());

        let summary = cat.summary_json();
        let parsed = parse_json_str(&summary);
        assert_eq!(parsed.get("ecus").and_then(Json::as_u32), Some(25));
        assert_eq!(parsed.get("pids").and_then(Json::as_u32), Some(2761));
        assert_eq!(
            parsed.get("statuses").and_then(|s| s.get("identified")).and_then(Json::as_u32),
            Some(801)
        );
        assert_eq!(
            parsed.get("statuses").and_then(|s| s.get("probable")).and_then(Json::as_u32),
            Some(524)
        );
        assert_eq!(
            parsed.get("statuses").and_then(|s| s.get("unknown")).and_then(Json::as_u32),
            Some(1436)
        );
        assert_eq!(
            parsed.get("evidence").and_then(|s| s.get("measured")).and_then(Json::as_u32),
            Some(494)
        );
        assert_eq!(
            parsed.get("evidence").and_then(|s| s.get("source")).and_then(Json::as_u32),
            Some(696)
        );
        assert_eq!(
            parsed.get("evidence").and_then(|s| s.get("hypothesis")).and_then(Json::as_u32),
            Some(135)
        );
        assert_eq!(
            parsed.get("evidence").and_then(|s| s.get("none")).and_then(Json::as_u32),
            Some(1436)
        );
        assert_eq!(
            parsed.get("buses").and_then(|s| s.get("29-bit")).and_then(Json::as_u32),
            Some(8)
        );
        assert_eq!(
            parsed.get("buses").and_then(|s| s.get("11-bit")).and_then(Json::as_u32),
            Some(17)
        );
        assert_eq!(json::stringify(&cat.summary_json()), json::stringify(&summary));
        assert!(json::stringify(&cat.lookup_did_json("missing", "0000")) == "null");
        assert!(json::stringify(&cat.find_ecu_json("DB")).contains("\"ddt_acronym\":\"LBC\""));
    }

    // ---- Real DF / DTC / P-code map --------------------------------------

    #[test]
    fn real_df_pcode_map_bidirectional_and_search() {
        let Some(map) = df_map() else { return; };
        assert_eq!(map.entries.len(), 61);
        assert_eq!(map.df_to_obd.len(), 61);
        assert_eq!(map.obd_to_df.len(), 113);
        assert_eq!(map.df_to_obd["DF002"], "DTC0613 / P0613");
        assert_eq!(map.df_to_obd["DF039"], "DTC0725 / P0725");
        assert_eq!(map.df_to_obd["DF059"], "DTCC100");
        assert_eq!(map.df_to_obd["DF057"], "—");
        assert_eq!(map.df_to_obd["DF066"], "—");

        assert_eq!(map.obd_to_df["DTC0613"], "DF002");
        assert_eq!(map.obd_to_df["P0613"], "DF002");
        assert_eq!(map.obd_to_df["DTC0725"], "DF039");
        assert_eq!(map.obd_to_df["P0725"], "DF039");
        assert_eq!(map.obd_to_df["DTCC100"], "DF059");
        assert_eq!(map.obd_to_df["DTCC073"], "DF062");
        assert_eq!(map.obd_to_df["DTCC121"], "DF185");
        assert_eq!(map.obd_to_df["DTCC140"], "DF122");
        assert_eq!(map.obd_to_df["DTCC155"], "DF150");
        assert!(!map.obd_to_df.contains_key("—"));
        assert!(!map.obd_to_df.contains_key("-"));

        let df002 = map.lookup_df("df002").expect("DF002");
        assert_eq!(df002.df_code, "DF002");
        assert_eq!(df002.obd_raw, "DTC0613 / P0613");
        assert_eq!(df002.dtc_code.as_deref(), Some("DTC0613"));
        assert_eq!(df002.p_code.as_deref(), Some("P0613"));
        assert_eq!(df002.obd_codes, vec!["DTC0613", "P0613"]);
        assert_eq!(df002.description, "ECU");
        assert_eq!(map.lookup("DTC0613").map(|e| e.df_code.as_str()), Some("DF002"));
        assert_eq!(map.lookup("p0613").map(|e| e.df_code.as_str()), Some("DF002"));
        assert_eq!(
            map.lookup("DTC0613 / P0613").map(|e| e.df_code.as_str()),
            Some("DF002")
        );

        let df039 = map.lookup("DF039").expect("DF039");
        assert_eq!(df039.dtc_code.as_deref(), Some("DTC0725"));
        assert_eq!(df039.p_code.as_deref(), Some("P0725"));
        assert_eq!(df039.description, "Wired engine speed information");
        assert_eq!(map.lookup_obd("p0725").map(|e| e.df_code.as_str()), Some("DF039"));
        assert_eq!(map.lookup_obd("DTC0725").map(|e| e.df_code.as_str()), Some("DF039"));

        let df059 = map.lookup_obd("dtcc100").expect("DF059 DTCC100");
        assert_eq!(df059.df_code, "DF059");
        assert_eq!(df059.obd_raw, "DTCC100");
        assert_eq!(df059.dtc_code.as_deref(), Some("DTCC100"));
        assert_eq!(df059.p_code, None);
        assert_eq!(df059.obd_codes, vec!["DTCC100"]);
        assert_eq!(
            df059.description,
            "Link injection (source label to be confirmed)"
        );
        let df150 = map.lookup("DTCC155").expect("DF150 DTCC155");
        assert_eq!(df150.df_code, "DF150");
        assert_eq!(df150.dtc_code.as_deref(), Some("DTCC155"));
        assert_eq!(df150.p_code, None);
        assert_eq!(df150.description, "Multiplexed instrument panel link");

        let df057 = map.lookup_df("DF057").expect("DF057 dash");
        assert_eq!(df057.obd_raw, "—");
        assert_eq!(df057.dtc_code, None);
        assert_eq!(df057.p_code, None);
        assert!(df057.obd_codes.is_empty());
        assert_eq!(df057.description, "Gearbox input speed sensor circuit");
        let df066 = map.lookup_df("DF066").expect("DF066 dash");
        assert_eq!(df066.description, "Starter relay circuit");
        assert_eq!(map.lookup_obd("—"), None);
        assert_eq!(map.lookup("NO_SUCH_CODE"), None);

        let hits = map.search("gearbox input speed", 10);
        assert!(hits.iter().any(|e| e.df_code == "DF057"));
        assert!(hits.iter().any(|e| e.df_code == "DF251"));
        let battery = map.search("battery voltage", 10);
        assert!(battery.iter().any(|e| e.df_code == "DF080"));
        assert!(map.search("df002", 10).iter().any(|e| e.df_code == "DF002"));
        assert_eq!(map.search("", 10).len(), 0);
        assert_eq!(map.search("DF", 0).len(), 0);
        let limited = map.search("DF", 1);
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].df_code, "DF002");

        let summary = map.summary_json();
        let parsed = parse_json_str(&summary);
        assert_eq!(parsed.get("entries").and_then(Json::as_u32), Some(61));
        assert_eq!(parsed.get("mapped").and_then(Json::as_u32), Some(59));
        assert_eq!(parsed.get("unmapped").and_then(Json::as_u32), Some(2));
        assert_eq!(parsed.get("obd_tokens").and_then(Json::as_u32), Some(113));
        assert_eq!(parsed.get("with_p_code").and_then(Json::as_u32), Some(54));
        assert_eq!(parsed.get("dtc_only").and_then(Json::as_u32), Some(5));
        assert_eq!(parsed.get("dtc_codes").and_then(Json::as_u32), Some(59));
        assert_eq!(json::stringify(&map.summary_json()), json::stringify(&summary));

        let search_text = json::stringify(&map.search_json("gearbox", 2));
        assert!(search_text.starts_with("[{\"df_code\":\"DF057\""));
        assert!(json::parse(&search_text).is_ok());
        assert_eq!(json::stringify(&map.lookup_json("missing")), "null");
        assert!(json::stringify(&map.lookup_json("P0613")).contains("\"df_code\":\"DF002\""));
    }

    // ---- Simulator smoke (grounded ids / DIDs only) ----------------------

    #[test]
    fn simulator_smoke_grounded_spring_k9k_r5_ids_and_dids() {
        let (Some(spring_cat), Some(k9k_cat), Some(r5_cat)) = (spring(), k9k(), r5()) else {
            return;
        };
        let airbag = spring_cat.find_ecu("AIRBAG").expect("Airbag ECU");
        let spring_field = spring_cat
            .fields
            .iter()
            .find(|f| f.file == "_Fields.csv" && f.did == Some(0x2243))
            .expect("Spring DID 0x2243");
        let spring_did = spring_field.did.expect("grounded Spring DID");
        assert_eq!(
            (airbag.from_id_num, airbag.to_id_num, spring_did),
            (0x772, 0x752, 0x2243)
        );
        let spring_response =
            crate::ddt4all_ecu::simulate_read_did(airbag.from_id_num, airbag.to_id_num, spring_did)
                .expect("simulate_read_did with grounded Spring TX/RX + DID");
        assert!(!spring_response.is_empty());

        let pr064 = k9k_cat.find_by_short_name("PR064").expect("K9K PR064");
        assert_eq!(pr064.header, "7E0");
        let k9k_did = pr064.did.expect("grounded K9K DID");
        assert_eq!(k9k_did, 0x2001);
        // TX/RX pair is grounded in Spring _Ecus.csv; the DID is grounded in
        // the parsed K9K PR064 ModeAndPID 222001 row. No ids are invented.
        let k9k_response =
            crate::ddt4all_ecu::simulate_read_did(airbag.from_id_num, airbag.to_id_num, k9k_did)
                .expect("simulate_read_did with grounded Spring pair + K9K DID");
        assert!(!k9k_response.is_empty());

        let db = r5_cat.find_ecu_by_address("DB").expect("R5 DB ECU");
        let soc = r5_cat.lookup_did("DB", "9001").expect("R5 DB 9001");
        assert_eq!(
            (db.request_id_num, db.response_id_num, soc.did_num),
            (0x18DADBF1, 0x18DAF1DB, 0x9001)
        );
        let r5_response = crate::ddt4all_ecu::simulate_read_did(
            db.request_id_num,
            db.response_id_num,
            soc.did_num,
        )
        .expect("simulate_read_did with grounded R5 29-bit TX/RX + DID");
        assert!(!r5_response.is_empty());

        let motor = r5_cat.lookup_did("DA", "019D").expect("R5 DA 019D");
        let da = r5_cat.find_ecu_by_address("DA").expect("R5 DA ECU");
        let motor_response = crate::ddt4all_ecu::simulate_read_did(
            da.request_id_num,
            da.response_id_num,
            motor.did_num,
        )
        .expect("simulate_read_did with grounded R5 DA TX/RX + DID");
        assert!(!motor_response.is_empty());
    }

    #[test]
    fn bundle_load_summary_and_search_json() {
        let Some(root) = renault_root() else { return; };
        let bundle = load_renault_wp9(&root.to_string_lossy()).expect("load full WP9 bundle");
        let summary = bundle.summary_json();
        let parsed = parse_json_str(&summary);
        assert_eq!(
            parsed
                .get("spring")
                .and_then(|s| s.get("ecus"))
                .and_then(Json::as_u32),
            Some(18)
        );
        assert_eq!(
            parsed.get("k9k").and_then(|s| s.get("parsed")).and_then(Json::as_u32),
            Some(881)
        );
        assert_eq!(
            parsed.get("r5").and_then(|s| s.get("pids")).and_then(Json::as_u32),
            Some(2761)
        );
        assert_eq!(
            parsed
                .get("df_pcode")
                .and_then(|s| s.get("entries"))
                .and_then(Json::as_u32),
            Some(61)
        );
        assert_eq!(
            json::stringify(&bundle.summary_json()),
            json::stringify(&summary)
        );
        let search = bundle.search_json("9001", 5);
        let parsed_search = parse_json_str(&search);
        assert!(parsed_search
            .get("r5_pids")
            .and_then(Json::as_array)
            .is_some_and(|a| !a.is_empty()));
        assert!(parsed_search
            .get("spring_fields")
            .and_then(Json::as_array)
            .is_some());
        assert_eq!(
            json::stringify(&bundle.search_json("9001", 5)),
            json::stringify(&search)
        );
    }

    // ---- Minimal valid fixtures & malformed input errors -----------------

    #[test]
    fn minimal_spring_fixture_quotes_and_counts() {
        let root = temp_root("spring-min");
        fs::write(
            root.join("_Ecus.csv"),
            "# comment\n\"Air Bag, Front\",756,V;E,772,752,AIRBAG,A1;A2,5902b9;5902ff,5003,1\n",
        )
        .unwrap();
        fs::write(
            root.join("A_Dtcs.csv"),
            "# dtc comment\n1234,\"Fault, quoted\" # inline\n",
        )
        .unwrap();
        fs::write(root.join("A_Tests.csv"), "0A,Test, quoted # inline\n").unwrap();
        fs::write(root.join("_Frames.csv"), "# f\n772,100,100,AIRBAG\n").unwrap();
        let cat = load_canze_spring_dir(root.to_str().unwrap()).expect("minimal Spring");
        assert_eq!(cat.ecus.len(), 1);
        assert_eq!(cat.ecus[0].name, "Air Bag, Front");
        assert_eq!(cat.ecus[0].networks, vec!["V".to_string(), "E".to_string()]);
        assert_eq!(cat.ecus[0].aliases, vec!["A1".to_string(), "A2".to_string()]);
        assert_eq!(
            cat.ecus[0].get_dtc_response_ids,
            vec!["5902b9".to_string(), "5902ff".to_string()]
        );
        assert!(cat.ecus[0].session_required);
        // DTC: quoted comma preserved, no space inserted before "quoted" in
        // the second description because only one field carries the comma.
        assert_eq!(cat.dtcs.len(), 1);
        assert_eq!(cat.dtcs[0].code, "1234");
        assert_eq!(cat.dtcs[0].description, "Fault, quoted");
        assert_eq!(cat.frames.len(), 1);
        assert_eq!(cat.frames[0].frame_id_num, 0x772);
        let summary = cat.summary_json();
        let parsed = parse_json_str(&summary);
        assert_eq!(
            parsed.get("dtcs").and_then(|j| j.get("entries")).and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            parsed.get("fields").and_then(|j| j.get("files")).and_then(Json::as_u32),
            Some(0)
        );
        // Ancestor path resolution: directory containing Spring/ also works.
        let parent = temp_root("spring-parent");
        fs::create_dir_all(parent.join("Spring")).unwrap();
        fs::write(
            parent.join("Spring/_Ecus.csv"),
            "Airbag,756,V,772,752,AIRBAG,-,5902b9,5003,0\n",
        )
        .unwrap();
        let via_parent = load_canze_spring_dir(parent.to_str().unwrap()).unwrap();
        assert_eq!(via_parent.ecus.len(), 1);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn malformed_spring_inputs_error() {
        assert!(load_canze_spring_dir("/tmp/opencode/no-such-spring-dir").is_err());

        let root = temp_root("spring-bad-cols");
        fs::write(root.join("_Ecus.csv"), "Broken,756,V,772,752\n").unwrap();
        let err = load_canze_spring_dir(root.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("_Ecus.csv"));
        assert!(err.to_string().contains("10"));
        let _ = fs::remove_dir_all(&root);

        let root = temp_root("spring-bad-hex");
        fs::write(
            root.join("_Ecus.csv"),
            "Bad,756,V,ZZZZ,752,AIRBAG,-,5902b9,5003,0\n",
        )
        .unwrap();
        let err = load_canze_spring_dir(root.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("invalid hex"));
        let _ = fs::remove_dir_all(&root);

        let root = temp_root("spring-bad-session");
        fs::write(
            root.join("_Ecus.csv"),
            "Bad,756,V,772,752,AIRBAG,-,5902b9,5003,2\n",
        )
        .unwrap();
        let err = load_canze_spring_dir(root.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("session required"));
        let _ = fs::remove_dir_all(&root);

        let root = temp_root("spring-bad-quote");
        fs::write(
            root.join("_Ecus.csv"),
            "\"Broken,756,V,772,752,AIRBAG,-,5902b9,5003,0\n",
        )
        .unwrap();
        let err = load_canze_spring_dir(root.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("unterminated"));
        let _ = fs::remove_dir_all(&root);

        let root = temp_root("spring-bad-dtc-quote");
        fs::write(
            root.join("_Ecus.csv"),
            "Airbag,756,V,772,752,AIRBAG,-,5902b9,5003,0\n",
        )
        .unwrap();
        fs::write(root.join("A_Dtcs.csv"), "1234,\"unterminated\n").unwrap();
        let err = load_canze_spring_dir(root.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("A_Dtcs.csv"));
        assert!(err.to_string().contains("unterminated"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn k9k_parser_fixture_and_malformed_inputs_error() {
        let header = "Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header\n";
        let fixture = format!(
            "{header}\"quoted, name\",TST1,222001,A,0,10,%,7E0\nshifted,a,b,222002,A,0,0,s,7E0,extra\nnoeq,TST2,222003,,0,0,,7E0\n"
        );
        let (pids, summary) =
            parse_k9k_pid_csv(&fixture, "fixture.csv").expect("fixture parse");
        assert_eq!(pids.len(), 1);
        assert_eq!(pids[0].name, "quoted, name");
        assert_eq!(pids[0].short_name, "TST1");
        assert_eq!(pids[0].did, Some(0x2001));
        assert_eq!(pids[0].min, Some(0.0));
        assert_eq!(pids[0].max, Some(10.0));
        assert_eq!(summary.rows, 3);
        assert_eq!(summary.parsed, 1);
        assert_eq!(summary.skipped, 2);

        let err = parse_k9k_pid_csv("Name,ShortName\nfoo,bar\n", "bad.csv").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("missing required CSV column"));
        let err = parse_k9k_pid_csv("# only comment\n", "bad.csv").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("missing CSV header"));
        let err = parse_k9k_pid_csv(
            "Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header\n\"bad,1,222001,A,0,0,,7E0\n",
            "bad.csv",
        )
        .unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("unterminated"));

        let empty = temp_root("k9k-empty");
        assert!(matches!(
            load_k9k_pids(empty.to_str().unwrap()),
            Err(Error::Io(_))
        ));
        fs::write(empty.join("bad.csv"), "Name,ShortName\nfoo,bar\n").unwrap();
        let err = load_k9k_pids(empty.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("bad.csv"));
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn r5_parsers_fixture_and_malformed_inputs_error() {
        let ecu_header = "bus,request_id,response_id,renault_address,function_en,function_fr,ddt_acronym,supplier,network_name_f011,part_number_f187,software_number_f188,hardware_number_f191,vdiag_f1a0,readable_dids,confidence\n";
        let ecu_row = "29-bit,18DADBF1,18DAF1DB,DB,\"BMS, traction\",\"BMS, traction\",LBC,E2-CAD,NET,PART,SW,HW,06,428,5\n";
        let ecus = parse_r5_ecus_csv(&format!("{ecu_header}{ecu_row}")).expect("fixture ecu");
        assert_eq!(ecus.len(), 1);
        assert_eq!(ecus[0].function_en, "BMS, traction");
        assert_eq!(ecus[0].request_id_num, 0x18DADBF1);
        assert_eq!(ecus[0].confidence, Some(5));

        let pid_header = "ecu,request_id,did,length_bytes,status,confidence,evidence,meaning_en,meaning_fr,decoding_en,decoding_fr,example,notes_en,notes_fr\n";
        let pid_row = "db,18DADBF1,9001,2,identified,5,measured,\"Real SOC, BSOC\",\"SOC réel\",raw x 0.01,\"raw x 0,01\",\"0x14B4 -> 50 %\",notes,notes\n";
        let pids = parse_r5_pids_csv(&format!("{pid_header}{pid_row}")).expect("fixture pid");
        assert_eq!(pids.len(), 1);
        assert_eq!(pids[0].ecu, "DB");
        assert_eq!(pids[0].did, "9001");
        assert_eq!(pids[0].did_num, 0x9001);
        assert_eq!(pids[0].meaning_en, "Real SOC, BSOC");
        assert_eq!(pids[0].decoding_fr, "raw x 0,01");

        let err = parse_r5_ecus_csv("bus,request_id\n29-bit,18DADBF1\n").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("missing required CSV column"));
        let bad_ecu_row = "29-bit,18DADBF1,18DAF1DB,DB,a,b,LBC,E2,N,P,S,H,06,428\n";
        let err = parse_r5_ecus_csv(&format!("{ecu_header}{bad_ecu_row}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("15 columns"));
        let bad_hex_row = "29-bit,ZZZZZZZZ,18DAF1DB,DB,a,b,LBC,E2,N,P,S,H,06,428,5\n";
        let err = parse_r5_ecus_csv(&format!("{ecu_header}{bad_hex_row}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("invalid hex"));
        let bad_conf_row = "29-bit,18DADBF1,18DAF1DB,DB,a,b,LBC,E2,N,P,S,H,06,428,x\n";
        let err = parse_r5_ecus_csv(&format!("{ecu_header}{bad_conf_row}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("confidence"));

        let err = parse_r5_pids_csv("ecu,did\nDB,9001\n").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("missing required CSV column"));
        let bad_len = "DB,18DADBF1,9001,2,identified\n";
        let err = parse_r5_pids_csv(&format!("{pid_header}{bad_len}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("14 columns"));
        let bad_did = "DB,18DADBF1,ZZZZ,2,identified,5,measured,a,b,c,d,e,f,g\n";
        let err = parse_r5_pids_csv(&format!("{pid_header}{bad_did}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("invalid hex"));
        let bad_length = "DB,18DADBF1,9001,x,identified,5,measured,a,b,c,d,e,f,g\n";
        let err = parse_r5_pids_csv(&format!("{pid_header}{bad_length}")).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("length_bytes"));
        let bad_quote = format!("{pid_header}\"unterminated\n");
        let err = parse_r5_pids_csv(&bad_quote).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        assert!(err.to_string().contains("unterminated"));

        assert!(matches!(
            load_r5_etech_pids("/tmp/opencode/no-such-r5-dir"),
            Err(Error::Io(_))
        ));
        let root = temp_root("r5-empty");
        assert!(matches!(
            load_r5_etech_pids(root.to_str().unwrap()),
            Err(Error::Io(_))
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn df_pcode_variants_and_malformed_inputs_error() {
        let valid = r#"[
          ["df001", "dtc0613 / p0613", " Desc "],
          ["DF002", "—", "No OBD"],
          ["DF003", "-", "Also no OBD"],
          ["DF004", "DTCC100", "CAN"]
        ]"#;
        let map = parse_renault_df_pcode_map(valid).expect("valid DF variants");
        assert_eq!(map.df_to_obd["DF001"], "dtc0613 / p0613");
        assert_eq!(map.obd_to_df["DTC0613"], "DF001");
        assert_eq!(map.obd_to_df["P0613"], "DF001");
        assert_eq!(map.entries["DF001"].description, "Desc");
        assert_eq!(map.obd_to_df["DTCC100"], "DF004");
        assert_eq!(map.entries["DF004"].dtc_code.as_deref(), Some("DTCC100"));
        assert_eq!(map.entries["DF004"].p_code, None);
        assert!(map.entries["DF002"].obd_codes.is_empty());
        assert_eq!(map.entries["DF003"].obd_raw, "-");
        let summary = parse_json_str(&map.summary_json());
        assert_eq!(summary.get("entries").and_then(Json::as_u32), Some(4));
        assert_eq!(summary.get("mapped").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("unmapped").and_then(Json::as_u32), Some(2));
        assert_eq!(summary.get("obd_tokens").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("with_p_code").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("dtc_only").and_then(Json::as_u32), Some(1));
        assert_eq!(summary.get("dtc_codes").and_then(Json::as_u32), Some(2));

        let bad_inputs = [
            ("invalid json", "not json"),
            ("root object", "{}"),
            ("root string", "\"x\""),
            ("row not array", "[1]"),
            ("short row", r#"[["DF001", "—"]]"#),
            ("long row", r#"[["DF001", "—", "d", "extra"]]"#),
            ("non-string df", r#"[[1, "—", "d"]]"#),
            ("non-string obd", r#"[["DF001", 2, "d"]]"#),
            ("non-string desc", r#"[["DF001", "—", 3]]"#),
            ("empty df", r#"[["", "—", "d"]]"#),
            ("bad df prefix", r#"[["XX001", "—", "d"]]"#),
            ("bad df body", r#"[["DF-1", "—", "d"]]"#),
            ("empty obd", r#"[["DF001", "", "d"]]"#),
            ("empty desc", r#"[["DF001", "—", "   "]]"#),
            ("bad dtc prefix", r#"[["DF001", "ABC123", "d"]]"#),
            ("bad dtc body", r#"[["DF001", "DTC-1", "d"]]"#),
            ("p only", r#"[["DF001", "P0613", "d"]]"#),
            ("bad p", r#"[["DF001", "DTC0613 / X0613", "d"]]"#),
            ("empty p", r#"[["DF001", "DTC0613 / ", "d"]]"#),
            ("empty dtc", r#"[["DF001", " / P0613", "d"]]"#),
            ("too many slash", r#"[["DF001", "DTC0613 / P0613 / X", "d"]]"#),
            (
                "duplicate df",
                r#"[["DF001", "DTC0613 / P0613", "a"], ["DF001", "DTCC100", "b"]]"#,
            ),
            (
                "duplicate obd",
                r#"[["DF001", "DTC0613 / P0613", "a"], ["DF002", "DTC0613 / P0725", "b"]]"#,
            ),
        ];
        for (label, input) in bad_inputs {
            let err = parse_renault_df_pcode_map(input)
                .map(|_| ())
                .expect_err(&format!("{label} must fail"));
            assert!(
                matches!(err, Error::Protocol(_)),
                "{label}: expected Protocol error, got {err:?}"
            );
        }
        assert!(load_renault_df_pcode_map("/tmp/opencode/no-such-df.json").is_err());
        assert!(parse_renault_df_pcode_map("[]")
            .expect("empty array is valid")
            .entries
            .is_empty());
    }
}
