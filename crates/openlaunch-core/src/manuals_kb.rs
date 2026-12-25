//! WP10 lane `wp10-manuals-kb`: local manuals / diagnostics / SSP knowledge base.
//!
//! Only local, text/JSON sources under `data/staged/manuals_pipeline/` are
//! read (std-only Rust, no network, no new crates):
//!
//! * `parsed/fiat_ducato_edc16c39_manual.json` — Fiat Auto training manual
//!   extract for Bosch EDC16C39 (`110` DTCs plus the raw `TEACH-IN RESET` /
//!   injector / lambda service-command extract). Confidence: `oem_manual`.
//! * `parsed/vag_pq25_vcds_coding.json` — community VCDS coding guide for
//!   PQ25 (Seat Ibiza 6J, VW Polo 6R, Skoda Fabia II, Audi A1 8X): `39`
//!   byte/bit rules. Confidence: `forum_reported`.
//! * `parsed/archive_diag_reports_dtcs.json` — `49` real diagnostic report
//!   text extracts with `56` `DF`/OBD code hits (`36` unique `DF`, `4` unique
//!   OBD). Confidence: `imported_unverified` (the diagnostic reports are
//!   screen/text exports, not OEM service documentation).
//! * `volkspage_ssp_catalog.json` — `61` VW Self-Study Program paths.
//!   Confidence: `imported_unverified` (the catalog only lists paths; no
//!   document titles or vehicle applicability are present in the file).
//! * `archive_pdfs/*.txt` — index summary (bytes/chars/lines/words and
//!   keyword hit counts) of the `10` archived PDF text extracts. Confidence:
//!   `imported_unverified` (derived extract statistics).
//!
//! Provenance rule: every record and every JSON output carries `source`
//! (the exact local file/archive path), `license` (`"unspecified"` because
//! none of the local files declares a reusable license), `confidence`
//! (exactly one of `oem_manual`, `multi_source_confirmed`,
//! `forum_reported`, `imported_unverified`) and `vehicle_verified: false`.
//! No record is ever marked vehicle-verified. Overlapping descriptions (for
//! example `P0102` in both the Fiat manual and diagnostic reports) stay in
//! their own sections; diagnostic code occurrences are kept per report with
//! their own source rather than overwritten.
//!
//! These five sources contain DTC descriptions, coding rules, diagnostic
//! report text extracts, SSP paths and text-index statistics only: no CAN
//! IDs, DIDs or request/response frames. The simulator smoke test therefore
//! uses only IDs already present in the existing VW `vag` brand pack
//! (`0x7E0`/`0x7E8`) and the simulator's existing VIN DID `0xF190`
//! (`crate::sim`), plus the `P0016` DTC that appears in both the Fiat manual
//! and the existing VAG brand pack; it does not invent any CAN ID or DID.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

/// License recorded when the local source file contains no explicit license.
pub const LICENSE_UNSPECIFIED: &str = "unspecified";

/// Fixed keyword list counted (case-insensitive, non-overlapping substring
/// occurrences) in every `archive_pdfs/*.txt` extract.
pub const ARCHIVE_KEYWORDS: &[&str] = &[
    "CAN", "DPF", "injector", "DSG", "UDS", "KWP", "PROXI", "OBD", "DTC", "0x", "EDC16",
    "VCDS", "byte", "reset",
];

// ---------------------------------------------------------------------------
// Provenance / confidence
// ---------------------------------------------------------------------------

/// Confidence tier attached to every knowledge-base record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

    /// Exact JSON string token for this confidence tier.
    pub fn as_str(self) -> &'static str {
        match self {
            Confidence::OemManual => "oem_manual",
            Confidence::MultiSourceConfirmed => "multi_source_confirmed",
            Confidence::ForumReported => "forum_reported",
            Confidence::ImportedUnverified => "imported_unverified",
        }
    }

    /// Parse one of the four exact confidence tokens.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|confidence| confidence.as_str() == raw.trim())
    }
}

impl fmt::Display for Confidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Mandatory provenance for a record or JSON output. `vehicle_verified` is
/// always `false` for imported knowledge-base data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub source: String,
    pub license: String,
    pub confidence: Confidence,
    pub vehicle_verified: bool,
}

impl Provenance {
    pub fn new(source: impl Into<String>, confidence: Confidence) -> Self {
        Provenance {
            source: source.into(),
            license: LICENSE_UNSPECIFIED.to_string(),
            confidence,
            vehicle_verified: false,
        }
    }

    /// Override the license only when a source explicitly declares one.
    pub fn with_license(mut self, license: impl Into<String>) -> Self {
        self.license = license.into();
        self
    }
}

// ---------------------------------------------------------------------------
// Small JSON helpers / shared parsers
// ---------------------------------------------------------------------------

fn jstr(s: &str) -> Json {
    Json::String(s.to_string())
}

fn jnum(n: usize) -> Json {
    Json::Number(n as f64)
}

fn count_map_json(map: &BTreeMap<String, usize>) -> Json {
    Json::Object(
        map.iter()
            .map(|(key, count)| (key.clone(), jnum(*count)))
            .collect(),
    )
}

fn json_with_provenance(
    provenance: &Provenance,
    fields: Vec<(&'static str, Json)>,
) -> Json {
    let mut entries: Vec<(String, Json)> = Vec::with_capacity(fields.len() + 4);
    entries.push(("source".to_string(), jstr(&provenance.source)));
    entries.push(("license".to_string(), jstr(&provenance.license)));
    entries.push((
        "confidence".to_string(),
        jstr(provenance.confidence.as_str()),
    ));
    // Always literal false, even if a caller constructed a mutable
    // Provenance and changed its public boolean field.
    entries.push(("vehicle_verified".to_string(), Json::Bool(false)));
    for (key, value) in fields {
        entries.push((key.to_string(), value));
    }
    Json::Object(entries)
}

fn string_array_json(items: &[String]) -> Json {
    Json::Array(items.iter().map(|item| jstr(item)).collect())
}

fn normalize_code(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn token_search(query: &str, haystack: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let haystack = haystack.to_lowercase();
    query.split_whitespace().all(|token| haystack.contains(token))
}

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| Error::Io(format!("read {}: {e}", path.display())))
}

fn path_context(err: Error, path: &str) -> Error {
    match err {
        Error::Protocol(message) => Error::Protocol(format!("{path}: {message}")),
        other => other,
    }
}

fn require_str_field<'a>(value: &'a Json, key: &str, ctx: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Json::as_str)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing or non-string field `{key}`")))
}

fn require_non_empty_str_field<'a>(value: &'a Json, key: &str, ctx: &str) -> Result<&'a str> {
    let text = require_str_field(value, key, ctx)?;
    if text.trim().is_empty() {
        return Err(Error::Protocol(format!(
            "{ctx}: field `{key}` must not be empty"
        )));
    }
    Ok(text)
}

fn require_u32_field(value: &Json, key: &str, ctx: &str) -> Result<u32> {
    value
        .get(key)
        .and_then(Json::as_u32)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing or non-integer field `{key}`")))
}

fn require_array_field<'a>(value: &'a Json, key: &str, ctx: &str) -> Result<&'a [Json]> {
    value
        .get(key)
        .and_then(Json::as_array)
        .ok_or_else(|| Error::Protocol(format!("{ctx}: missing or non-array field `{key}`")))
}

fn require_string_array_field(value: &Json, key: &str, ctx: &str) -> Result<Vec<String>> {
    let items = require_array_field(value, key, ctx)?;
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let text = item.as_str().ok_or_else(|| {
            Error::Protocol(format!("{ctx}.{key}[{index}]: expected string"))
        })?;
        out.push(text.to_string());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Fiat EDC16C39 manual (DTCs + service command extract)
// ---------------------------------------------------------------------------

/// One Fiat EDC16C39 DTC row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiatDtc {
    pub code: String,
    pub description: String,
    pub provenance: Provenance,
}

impl FiatDtc {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("code", jstr(&self.code)),
                ("description", jstr(&self.description)),
            ],
        )
    }
}

/// Raw Fiat service command extract from the EDC16C39 training manual.
/// The PDF text extraction interleaves the two columns, so the exact extract
/// is preserved verbatim rather than inventing a cleaned-up command split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiatServiceCommands {
    pub extract: String,
    pub provenance: Provenance,
}

impl FiatServiceCommands {
    pub fn char_count(&self) -> usize {
        self.extract.chars().count()
    }

    pub fn line_count(&self) -> usize {
        self.extract.lines().count()
    }

    pub fn contains(&self, query: &str) -> bool {
        token_search(query, &self.extract)
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("char_count", jnum(self.char_count())),
                ("line_count", jnum(self.line_count())),
                ("extract", jstr(&self.extract)),
            ],
        )
    }
}

/// Fiat EDC16C39 manual knowledge base (`110` DTCs + service commands).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiatEdc16Manual {
    pub ecu: String,
    pub dtcs: BTreeMap<String, FiatDtc>,
    pub service_commands: FiatServiceCommands,
    pub provenance: Provenance,
}

impl FiatEdc16Manual {
    pub fn parse_json(input: &str) -> Result<Self> {
        let root = json::parse(input).map_err(|e| path_context(e, "fiat_edc16c39"))?;
        if root.as_object().is_none() {
            return Err(Error::Protocol(
                "fiat_edc16c39: expected JSON object".into(),
            ));
        }
        let source = require_non_empty_str_field(&root, "source", "fiat_edc16c39")?;
        let ecu = require_non_empty_str_field(&root, "ecu", "fiat_edc16c39")?;
        let declared_count = require_u32_field(&root, "dtc_count", "fiat_edc16c39")?;
        let extract = require_non_empty_str_field(
            &root,
            "service_commands_extract",
            "fiat_edc16c39",
        )?;
        let dtc_object = root
            .get("dtcs")
            .and_then(Json::as_object)
            .ok_or_else(|| {
                Error::Protocol("fiat_edc16c39: missing or non-object field `dtcs`".into())
            })?;

        let provenance = Provenance::new(source, Confidence::OemManual);
        let mut dtcs = BTreeMap::new();
        for (raw_code, value) in dtc_object {
            let code = normalize_code(raw_code);
            if code.is_empty() {
                return Err(Error::Protocol(
                    "fiat_edc16c39: empty DTC code in `dtcs`".into(),
                ));
            }
            let description = value.as_str().ok_or_else(|| {
                Error::Protocol(format!(
                    "fiat_edc16c39: DTC `{code}` description must be a string"
                ))
            })?;
            if description.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "fiat_edc16c39: DTC `{code}` description is empty"
                )));
            }
            let dtc = FiatDtc {
                code: code.clone(),
                description: description.to_string(),
                provenance: provenance.clone(),
            };
            if dtcs.insert(code.clone(), dtc).is_some() {
                return Err(Error::Protocol(format!(
                    "fiat_edc16c39: duplicate DTC code `{code}`"
                )));
            }
        }
        if dtcs.len() != declared_count as usize {
            return Err(Error::Protocol(format!(
                "fiat_edc16c39: dtc_count={declared_count} does not match {} DTC rows",
                dtcs.len()
            )));
        }

        Ok(FiatEdc16Manual {
            ecu: ecu.to_string(),
            dtcs,
            service_commands: FiatServiceCommands {
                extract: extract.to_string(),
                provenance: provenance.clone(),
            },
            provenance,
        })
    }

    pub fn load(path: &str) -> Result<Self> {
        let text = read_text(Path::new(path))?;
        Self::parse_json(&text).map_err(|e| path_context(e, path))
    }

    pub fn lookup(&self, code: &str) -> Option<&FiatDtc> {
        self.dtcs.get(&normalize_code(code))
    }

    pub fn to_json(&self) -> Json {
        let dtcs = Json::Array(self.dtcs.values().map(FiatDtc::to_json).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                ("ecu", jstr(&self.ecu)),
                ("dtc_count", jnum(self.dtcs.len())),
                ("dtcs", dtcs),
                ("service_commands", self.service_commands.to_json()),
            ],
        )
    }

    pub fn lookup_json(&self, code: &str) -> Json {
        let query = code.trim();
        let dtc = self.lookup(query);
        json_with_provenance(
            &self.provenance,
            vec![
                ("query", jstr(query)),
                ("dtc_count", jnum(self.dtcs.len())),
                ("found", Json::Bool(dtc.is_some())),
                (
                    "dtc",
                    match dtc {
                        Some(dtc) => dtc.to_json(),
                        None => Json::Null,
                    },
                ),
            ],
        )
    }
}

// ---------------------------------------------------------------------------
// VAG PQ25 VCDS coding rules
// ---------------------------------------------------------------------------

/// One VAG PQ25 byte/bit coding rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pq25CodingEntry {
    pub component: String,
    pub byte: u8,
    pub bits: String,
    pub purpose: String,
    pub provenance: Provenance,
}

impl Pq25CodingEntry {
    pub fn matches(&self, filter: &str) -> bool {
        let haystack = format!(
            "{}\n{}\n{}\nbyte {}\n{}",
            self.component, self.bits, self.purpose, self.byte, self.byte
        );
        token_search(filter, &haystack)
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("component", jstr(&self.component)),
                ("byte", jnum(self.byte as usize)),
                ("bits", jstr(&self.bits)),
                ("purpose", jstr(&self.purpose)),
            ],
        )
    }
}

/// VAG PQ25 (Seat Ibiza 6J / VW Polo 6R / Skoda Fabia II / Audi A1 8X)
/// VCDS coding rule catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VagPq25Coding {
    pub platforms: Vec<String>,
    pub entries: Vec<Pq25CodingEntry>,
    pub provenance: Provenance,
}

impl VagPq25Coding {
    pub fn parse_json(input: &str) -> Result<Self> {
        let root = json::parse(input).map_err(|e| path_context(e, "vag_pq25"))?;
        if root.as_object().is_none() {
            return Err(Error::Protocol("vag_pq25: expected JSON object".into()));
        }
        let source = require_non_empty_str_field(&root, "source", "vag_pq25")?;
        let platforms = require_string_array_field(&root, "platforms", "vag_pq25")?;
        if platforms.is_empty() {
            return Err(Error::Protocol(
                "vag_pq25: `platforms` must not be empty".into(),
            ));
        }
        if platforms.iter().any(|platform| platform.trim().is_empty()) {
            return Err(Error::Protocol(
                "vag_pq25: `platforms` contains an empty entry".into(),
            ));
        }
        let declared_count = require_u32_field(&root, "entry_count", "vag_pq25")?;
        let items = require_array_field(&root, "entries", "vag_pq25")?;
        let provenance = Provenance::new(source, Confidence::ForumReported);

        let mut entries = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let ctx = format!("vag_pq25.entries[{index}]");
            if item.as_object().is_none() {
                return Err(Error::Protocol(format!("{ctx}: expected object")));
            }
            let component = require_non_empty_str_field(item, "component", &ctx)?;
            let byte_raw = require_u32_field(item, "byte", &ctx)?;
            let byte = u8::try_from(byte_raw)
                .map_err(|_| Error::Protocol(format!("{ctx}: byte {byte_raw} out of range")))?;
            let bits = require_non_empty_str_field(item, "bits", &ctx)?;
            let purpose = require_str_field(item, "purpose", &ctx)?;
            entries.push(Pq25CodingEntry {
                component: component.to_string(),
                byte,
                bits: bits.to_string(),
                purpose: purpose.to_string(),
                provenance: provenance.clone(),
            });
        }
        if entries.len() != declared_count as usize {
            return Err(Error::Protocol(format!(
                "vag_pq25: entry_count={declared_count} does not match {} entries",
                entries.len()
            )));
        }

        Ok(VagPq25Coding {
            platforms,
            entries,
            provenance,
        })
    }

    pub fn load(path: &str) -> Result<Self> {
        let text = read_text(Path::new(path))?;
        Self::parse_json(&text).map_err(|e| path_context(e, path))
    }

    pub fn search(&self, filter: &str) -> Vec<&Pq25CodingEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.matches(filter))
            .collect()
    }

    pub fn by_byte(&self, byte: u8) -> Vec<&Pq25CodingEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.byte == byte)
            .collect()
    }

    pub fn unique_bytes(&self) -> Vec<u8> {
        self.entries
            .iter()
            .map(|entry| entry.byte)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn filter_json(&self, filter: Option<&str>) -> Json {
        let filter_text = filter.map(str::trim).unwrap_or("");
        let matched = self.search(filter_text);
        let entries = Json::Array(matched.iter().map(|entry| entry.to_json()).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                (
                    "filter",
                    if filter_text.is_empty() {
                        Json::Null
                    } else {
                        jstr(filter_text)
                    },
                ),
                (
                    "platforms",
                    Json::Array(self.platforms.iter().map(|p| jstr(p)).collect()),
                ),
                ("entry_count", jnum(self.entries.len())),
                ("matched_count", jnum(matched.len())),
                ("entries", entries),
            ],
        )
    }

    pub fn to_json(&self) -> Json {
        self.filter_json(None)
    }
}

// ---------------------------------------------------------------------------
// Diagnostic reports DTC / DF index
// ---------------------------------------------------------------------------

/// Which code list a diagnostic report occurrence came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagCodeKind {
    Df,
    Obd,
}

impl DiagCodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DiagCodeKind::Df => "df",
            DiagCodeKind::Obd => "obd",
        }
    }
}

/// One real diagnostic report text extract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagReport {
    pub file: String,
    pub chars: u32,
    pub df_codes: Vec<String>,
    pub obd_codes: Vec<String>,
    pub provenance: Provenance,
}

impl DiagReport {
    pub fn matches(&self, filter: &str) -> bool {
        let haystack = format!(
            "{}\n{}\n{}",
            self.file,
            self.df_codes.join(" "),
            self.obd_codes.join(" ")
        );
        token_search(filter, &haystack)
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("file", jstr(&self.file)),
                ("chars", jnum(self.chars as usize)),
                ("df_codes", string_array_json(&self.df_codes)),
                ("obd_codes", string_array_json(&self.obd_codes)),
            ],
        )
    }
}

/// One report in which a DF/OBD code appears. Repeated codes keep one
/// occurrence per report (with that report's exact source) rather than being
/// collapsed into a single value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagCodeOccurrence {
    pub report_file: String,
    pub chars: u32,
    pub kind: DiagCodeKind,
    pub provenance: Provenance,
}

impl DiagCodeOccurrence {
    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("report_file", jstr(&self.report_file)),
                ("chars", jnum(self.chars as usize)),
                ("kind", jstr(self.kind.as_str())),
            ],
        )
    }
}

/// Diagnostic report DTC/DF index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagReportsIndex {
    pub reports: Vec<DiagReport>,
    pub code_index: BTreeMap<String, Vec<DiagCodeOccurrence>>,
    pub provenance: Provenance,
}

impl DiagReportsIndex {
    pub fn parse_json(input: &str, index_source: &str) -> Result<Self> {
        if index_source.trim().is_empty() {
            return Err(Error::Protocol(
                "diag_reports: source path must not be empty".into(),
            ));
        }
        let root = json::parse(input).map_err(|e| path_context(e, "diag_reports"))?;
        if root.as_object().is_none() {
            return Err(Error::Protocol(
                "diag_reports: expected JSON object".into(),
            ));
        }
        let declared_reports = require_u32_field(&root, "report_count", "diag_reports")?;
        let declared_hits = require_u32_field(&root, "total_code_hits", "diag_reports")?;
        let items = require_array_field(&root, "reports", "diag_reports")?;
        let provenance = Provenance::new(index_source, Confidence::ImportedUnverified);

        let mut reports = Vec::with_capacity(items.len());
        let mut code_index: BTreeMap<String, Vec<DiagCodeOccurrence>> = BTreeMap::new();
        let mut computed_hits = 0usize;
        for (index, item) in items.iter().enumerate() {
            let ctx = format!("diag_reports.reports[{index}]");
            if item.as_object().is_none() {
                return Err(Error::Protocol(format!("{ctx}: expected object")));
            }
            let file = require_non_empty_str_field(item, "file", &ctx)?.to_string();
            let chars = require_u32_field(item, "chars", &ctx)?;
            let df_raw = require_string_array_field(item, "df_codes", &ctx)?;
            let obd_raw = require_string_array_field(item, "obd_codes", &ctx)?;

            let mut df_codes = Vec::with_capacity(df_raw.len());
            for raw in df_raw {
                let code = normalize_code(&raw);
                if code.is_empty() {
                    return Err(Error::Protocol(format!(
                        "{ctx}: empty DF code in `df_codes`"
                    )));
                }
                df_codes.push(code);
            }
            let mut obd_codes = Vec::with_capacity(obd_raw.len());
            for raw in obd_raw {
                let code = normalize_code(&raw);
                if code.is_empty() {
                    return Err(Error::Protocol(format!(
                        "{ctx}: empty OBD code in `obd_codes`"
                    )));
                }
                obd_codes.push(code);
            }

            let report_source = format!("{index_source}#{file}");
            let report_provenance =
                Provenance::new(report_source, Confidence::ImportedUnverified);
            computed_hits += df_codes.len() + obd_codes.len();
            for code in &df_codes {
                code_index
                    .entry(code.clone())
                    .or_default()
                    .push(DiagCodeOccurrence {
                        report_file: file.clone(),
                        chars,
                        kind: DiagCodeKind::Df,
                        provenance: report_provenance.clone(),
                    });
            }
            for code in &obd_codes {
                code_index
                    .entry(code.clone())
                    .or_default()
                    .push(DiagCodeOccurrence {
                        report_file: file.clone(),
                        chars,
                        kind: DiagCodeKind::Obd,
                        provenance: report_provenance.clone(),
                    });
            }
            reports.push(DiagReport {
                file,
                chars,
                df_codes,
                obd_codes,
                provenance: report_provenance,
            });
        }
        if reports.len() != declared_reports as usize {
            return Err(Error::Protocol(format!(
                "diag_reports: report_count={declared_reports} does not match {} reports",
                reports.len()
            )));
        }
        if computed_hits != declared_hits as usize {
            return Err(Error::Protocol(format!(
                "diag_reports: total_code_hits={declared_hits} does not match {computed_hits} code hits"
            )));
        }

        Ok(DiagReportsIndex {
            reports,
            code_index,
            provenance,
        })
    }

    pub fn load(path: &str) -> Result<Self> {
        let text = read_text(Path::new(path))?;
        Self::parse_json(&text, path).map_err(|e| path_context(e, path))
    }

    pub fn report_count(&self) -> usize {
        self.reports.len()
    }

    pub fn total_code_hits(&self) -> usize {
        self.reports
            .iter()
            .map(|report| report.df_codes.len() + report.obd_codes.len())
            .sum()
    }

    pub fn unique_df_code_count(&self) -> usize {
        self.reports
            .iter()
            .flat_map(|report| report.df_codes.iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn unique_obd_code_count(&self) -> usize {
        self.reports
            .iter()
            .flat_map(|report| report.obd_codes.iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn reports_with_codes_count(&self) -> usize {
        self.reports
            .iter()
            .filter(|report| !report.df_codes.is_empty() || !report.obd_codes.is_empty())
            .count()
    }

    pub fn lookup_code(&self, code: &str) -> Option<&[DiagCodeOccurrence]> {
        self.code_index
            .get(&normalize_code(code))
            .map(Vec::as_slice)
    }

    pub fn lookup_code_json(&self, code: &str) -> Json {
        let query = normalize_code(code);
        let occurrences = self.lookup_code(&query);
        let occurrences_json = Json::Array(
            occurrences
                .map(|list| list.iter().map(DiagCodeOccurrence::to_json).collect())
                .unwrap_or_default(),
        );
        json_with_provenance(
            &self.provenance,
            vec![
                ("query", jstr(&query)),
                ("found", Json::Bool(occurrences.is_some())),
                (
                    "count",
                    jnum(occurrences.map_or(0, <[DiagCodeOccurrence]>::len)),
                ),
                ("occurrences", occurrences_json),
            ],
        )
    }

    fn code_index_array(&self, filter: Option<&str>) -> Json {
        let entries = self
            .code_index
            .iter()
            .filter(|(code, _)| match filter {
                Some(filter_text) => token_search(filter_text, code),
                None => true,
            })
            .map(|(code, occurrences)| {
                let occurrences_json = Json::Array(
                    occurrences
                        .iter()
                        .map(DiagCodeOccurrence::to_json)
                        .collect(),
                );
                json_with_provenance(
                    &self.provenance,
                    vec![
                        ("code", jstr(code)),
                        ("count", jnum(occurrences.len())),
                        ("occurrences", occurrences_json),
                    ],
                )
            })
            .collect();
        Json::Array(entries)
    }

    pub fn code_index_json(&self, filter: Option<&str>) -> Json {
        let filter_text = filter.map(str::trim).filter(|value| !value.is_empty());
        let entries = self.code_index_array(filter_text);
        let count = entries.as_array().map_or(0, <[Json]>::len);
        json_with_provenance(
            &self.provenance,
            vec![
                (
                    "filter",
                    match filter_text {
                        Some(value) => jstr(value),
                        None => Json::Null,
                    },
                ),
                ("unique_codes", jnum(count)),
                ("code_index", entries),
            ],
        )
    }

    pub fn reports_json(&self, filter: Option<&str>) -> Json {
        let filter_text = filter.map(str::trim).filter(|value| !value.is_empty());
        let matched: Vec<&DiagReport> = self
            .reports
            .iter()
            .filter(|report| match filter_text {
                Some(query) => report.matches(query),
                None => true,
            })
            .collect();
        let reports_json = Json::Array(matched.iter().map(|report| report.to_json()).collect());
        let code_index = self.code_index_array(filter_text);
        json_with_provenance(
            &self.provenance,
            vec![
                ("report_count", jnum(self.report_count())),
                ("total_code_hits", jnum(self.total_code_hits())),
                ("unique_df_codes", jnum(self.unique_df_code_count())),
                ("unique_obd_codes", jnum(self.unique_obd_code_count())),
                ("unique_codes", jnum(self.code_index.len())),
                (
                    "reports_with_codes",
                    jnum(self.reports_with_codes_count()),
                ),
                (
                    "filter",
                    match filter_text {
                        Some(value) => jstr(value),
                        None => Json::Null,
                    },
                ),
                ("matched_reports", jnum(matched.len())),
                ("reports", reports_json),
                ("code_index", code_index),
            ],
        )
    }

    pub fn to_json(&self) -> Json {
        self.reports_json(None)
    }
}

// ---------------------------------------------------------------------------
// VW SSP catalog
// ---------------------------------------------------------------------------

fn ssp_number_from_path(path: &str) -> Option<u32> {
    let file = path.rsplit(['/', '\\']).next()?;
    let lower = file.to_ascii_lowercase();
    let stem = lower.strip_suffix(".pdf")?;
    let digits = stem.strip_prefix("ssp_")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// One VW Self-Study Program catalog path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SspEntry {
    pub number: u32,
    pub path: String,
    pub provenance: Provenance,
}

impl SspEntry {
    pub fn matches(&self, filter: &str) -> bool {
        token_search(filter, &format!("{}\n{}", self.path, self.number))
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("number", jnum(self.number as usize)),
                ("path", jstr(&self.path)),
            ],
        )
    }
}

/// VW Self-Study Program catalog (`61` paths).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SspCatalog {
    pub entries: Vec<SspEntry>,
    pub provenance: Provenance,
}

impl SspCatalog {
    pub fn parse_json(input: &str, catalog_source: &str) -> Result<Self> {
        if catalog_source.trim().is_empty() {
            return Err(Error::Protocol(
                "ssp_catalog: source path must not be empty".into(),
            ));
        }
        let root = json::parse(input).map_err(|e| path_context(e, "ssp_catalog"))?;
        let items = root
            .as_array()
            .ok_or_else(|| Error::Protocol("ssp_catalog: expected JSON array".into()))?;
        let provenance = Provenance::new(catalog_source, Confidence::ImportedUnverified);
        let mut entries = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let path = item.as_str().ok_or_else(|| {
                Error::Protocol(format!("ssp_catalog[{index}]: expected string path"))
            })?;
            if path.trim().is_empty() {
                return Err(Error::Protocol(format!(
                    "ssp_catalog[{index}]: empty path"
                )));
            }
            let number = ssp_number_from_path(path).ok_or_else(|| {
                Error::Protocol(format!(
                    "ssp_catalog[{index}]: invalid SSP path `{path}`"
                ))
            })?;
            entries.push(SspEntry {
                number,
                path: path.to_string(),
                provenance: Provenance::new(
                    format!("{catalog_source}#{path}"),
                    Confidence::ImportedUnverified,
                ),
            });
        }
        Ok(SspCatalog {
            entries,
            provenance,
        })
    }

    pub fn load(path: &str) -> Result<Self> {
        let text = read_text(Path::new(path))?;
        Self::parse_json(&text, path).map_err(|e| path_context(e, path))
    }

    pub fn search(&self, filter: &str) -> Vec<&SspEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.matches(filter))
            .collect()
    }

    pub fn lookup(&self, number: u32) -> Option<&SspEntry> {
        self.entries.iter().find(|entry| entry.number == number)
    }

    pub fn min_number(&self) -> Option<u32> {
        self.entries.iter().map(|entry| entry.number).min()
    }

    pub fn max_number(&self) -> Option<u32> {
        self.entries.iter().map(|entry| entry.number).max()
    }

    pub fn filter_json(&self, filter: Option<&str>) -> Json {
        let filter_text = filter.map(str::trim).unwrap_or("");
        let matched = self.search(filter_text);
        let entries_json = Json::Array(matched.iter().map(|entry| entry.to_json()).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                (
                    "filter",
                    if filter_text.is_empty() {
                        Json::Null
                    } else {
                        jstr(filter_text)
                    },
                ),
                ("ssp_count", jnum(self.entries.len())),
                ("matched_count", jnum(matched.len())),
                ("entries", entries_json),
            ],
        )
    }

    pub fn to_json(&self) -> Json {
        self.filter_json(None)
    }
}

// ---------------------------------------------------------------------------
// Archive PDF text index
// ---------------------------------------------------------------------------

/// Text index summary for one `archive_pdfs/*.txt` extract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveTextSummary {
    pub file: String,
    pub bytes: usize,
    pub chars: usize,
    pub lines: usize,
    pub words: usize,
    pub keywords: BTreeMap<String, usize>,
    pub provenance: Provenance,
}

impl ArchiveTextSummary {
    pub fn keyword_count(&self, keyword: &str) -> usize {
        self.keywords
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(keyword.trim()))
            .map_or(0, |(_, count)| *count)
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("file", jstr(&self.file)),
                ("bytes", jnum(self.bytes)),
                ("chars", jnum(self.chars)),
                ("lines", jnum(self.lines)),
                ("words", jnum(self.words)),
                ("keywords", count_map_json(&self.keywords)),
            ],
        )
    }
}

/// Index of all archived PDF text extracts (`10` files in the local data).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveTextIndex {
    pub files: Vec<ArchiveTextSummary>,
    pub provenance: Provenance,
}

impl ArchiveTextIndex {
    pub fn load_dir(archive_dir: &Path) -> Result<Self> {
        let entries = fs::read_dir(archive_dir).map_err(|e| {
            Error::Io(format!(
                "read_dir {}: {e}",
                archive_dir.display()
            ))
        })?;
        let mut paths = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| {
                Error::Io(format!(
                    "read_dir {}: {e}",
                    archive_dir.display()
                ))
            })?;
            let path = entry.path();
            let is_txt = path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
            if is_txt {
                paths.push(path);
            }
        }
        paths.sort();
        if paths.is_empty() {
            return Err(Error::Protocol(format!(
                "archive_texts: no .txt files in {}",
                archive_dir.display()
            )));
        }

        let mut files = Vec::with_capacity(paths.len());
        for path in paths {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "archive_texts: invalid file name {}",
                        path.display()
                    ))
                })?
                .to_string();
            let raw = fs::read(&path)
                .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
            let bytes = raw.len();
            let text = String::from_utf8(raw).map_err(|e| {
                Error::Protocol(format!("{}: invalid UTF-8: {e}", path.display()))
            })?;
            let chars = text.chars().count();
            let lines = text.lines().count();
            let words = text.split_whitespace().count();
            let lower = text.to_lowercase();
            let mut keywords = BTreeMap::new();
            for keyword in ARCHIVE_KEYWORDS {
                let needle = keyword.to_ascii_lowercase();
                let hits = if needle.is_empty() {
                    0
                } else {
                    lower.matches(needle.as_str()).count()
                };
                keywords.insert((*keyword).to_string(), hits);
            }
            let source = path.to_string_lossy().into_owned();
            files.push(ArchiveTextSummary {
                file: file_name,
                bytes,
                chars,
                lines,
                words,
                keywords,
                provenance: Provenance::new(source, Confidence::ImportedUnverified),
            });
        }

        Ok(ArchiveTextIndex {
            files,
            provenance: Provenance::new(
                archive_dir.to_string_lossy().into_owned(),
                Confidence::ImportedUnverified,
            ),
        })
    }

    pub fn find_file(&self, file: &str) -> Option<&ArchiveTextSummary> {
        self.files
            .iter()
            .find(|summary| summary.file == file || summary.provenance.source == file)
    }

    pub fn total_bytes(&self) -> usize {
        self.files.iter().map(|summary| summary.bytes).sum()
    }

    pub fn total_chars(&self) -> usize {
        self.files.iter().map(|summary| summary.chars).sum()
    }

    pub fn total_lines(&self) -> usize {
        self.files.iter().map(|summary| summary.lines).sum()
    }

    pub fn total_words(&self) -> usize {
        self.files.iter().map(|summary| summary.words).sum()
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("file_count", jnum(self.files.len())),
                ("total_bytes", jnum(self.total_bytes())),
                ("total_chars", jnum(self.total_chars())),
                ("total_lines", jnum(self.total_lines())),
                ("total_words", jnum(self.total_words())),
                (
                    "files",
                    Json::Array(
                        self.files
                            .iter()
                            .map(ArchiveTextSummary::to_json)
                            .collect(),
                    ),
                ),
            ],
        )
    }
}

// ---------------------------------------------------------------------------
// Loaders
// ---------------------------------------------------------------------------

/// Load the archive text index from `<pipeline_dir>/archive_pdfs/*.txt`.
pub fn load_archive_text_index(pipeline_dir: &str) -> Result<ArchiveTextIndex> {
    let archive_dir = Path::new(pipeline_dir).join("archive_pdfs");
    ArchiveTextIndex::load_dir(&archive_dir)
}

/// One public OEM owner's manual entry (`turkey_public_manuals.json`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurkeyManualEntry {
    pub id: String,
    pub brand: String,
    pub model: String,
    pub language: String,
    pub title: String,
    pub url: String,
    pub landing: String,
    pub sha256: String,
    pub bytes: usize,
    pub pages: Option<u32>,
    pub chars: usize,
    pub ocr_used: bool,
    pub ocr_pages: usize,
    pub provenance: Provenance,
}

impl TurkeyManualEntry {
    fn matches(&self, filter: &str) -> bool {
        token_search(
            filter,
            &format!(
                "{} {} {} {} {} {}",
                self.id, self.brand, self.model, self.language, self.title, self.url
            ),
        )
    }

    pub fn to_json(&self) -> Json {
        json_with_provenance(
            &self.provenance,
            vec![
                ("id", jstr(&self.id)),
                ("brand", jstr(&self.brand)),
                ("model", jstr(&self.model)),
                ("language", jstr(&self.language)),
                ("title", jstr(&self.title)),
                ("url", jstr(&self.url)),
                ("landing", jstr(&self.landing)),
                ("sha256", jstr(&self.sha256)),
                ("bytes", jnum(self.bytes)),
                (
                    "pages",
                    match self.pages {
                        Some(p) => jnum(p as usize),
                        None => Json::Null,
                    },
                ),
                ("chars", jnum(self.chars)),
                ("ocr_used", Json::Bool(self.ocr_used)),
                ("ocr_pages", jnum(self.ocr_pages)),
            ],
        )
    }
}

/// Local index of public Turkey-market OEM owner's manuals downloaded by
/// `tools/manuals_fetch.py` (PDFs/text stay gitignored under `data/`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurkeyPublicManuals {
    pub manuals: Vec<TurkeyManualEntry>,
    pub blocked_sources: Vec<String>,
    pub errors: Vec<String>,
    pub provenance: Provenance,
}

impl TurkeyPublicManuals {
    pub fn parse_json(input: &str, source: &str) -> Result<Self> {
        if source.trim().is_empty() {
            return Err(Error::Protocol("turkey_public: source path must not be empty".into()));
        }
        let root = json::parse(input).map_err(|e| path_context(e, "turkey_public"))?;
        let _ = root.as_object().ok_or_else(|| {
            Error::Protocol("turkey_public: expected JSON object".into())
        })?;
        let items = root
            .get("manuals")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Protocol("turkey_public: expected 'manuals' array".into()))?;
        let mut manuals = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let ctx = format!("turkey_public.manuals[{index}]");
            let id = require_str_field(item, "id", &ctx)?.to_string();
            if id.trim().is_empty() {
                return Err(Error::Protocol(format!("{ctx}: empty id")));
            }
            let brand = require_str_field(item, "brand", &ctx)?.to_string();
            let model = require_str_field(item, "model", &ctx)?.to_string();
            let language = require_str_field(item, "language", &ctx)?.to_string();
            let title = require_str_field(item, "title", &ctx)?.to_string();
            let url = require_str_field(item, "url", &ctx)?.to_string();
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Err(Error::Protocol(format!("{ctx}: invalid url `{url}`")));
            }
            let landing = item
                .get("landing")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let sha256 = item
                .get("sha256")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let bytes = item.get("bytes").and_then(Json::as_u32).unwrap_or(0) as usize;
            let pages = item.get("pages").and_then(Json::as_u32);
            let chars = item.get("chars").and_then(Json::as_u32).unwrap_or(0) as usize;
            let ocr_used = matches!(item.get("ocr_used"), Some(Json::Bool(true)));
            let ocr_pages = item.get("ocr_pages").and_then(Json::as_u32).unwrap_or(0) as usize;
            let license = item
                .get("license")
                .and_then(Json::as_str)
                .unwrap_or(LICENSE_UNSPECIFIED);
            let mut provenance = Provenance::new(
                format!("{source}#{id}"),
                Confidence::OemManual,
            );
            if !license.trim().is_empty() {
                provenance = provenance.with_license(license);
            }
            manuals.push(TurkeyManualEntry {
                id,
                brand,
                model,
                language,
                title,
                url,
                landing,
                sha256,
                bytes,
                pages,
                chars,
                ocr_used,
                ocr_pages,
                provenance,
            });
        }
        let mut blocked_sources = Vec::new();
        if let Some(items) = root.get("blocked_sources").and_then(Json::as_array) {
            for item in items {
                if let Some(text) = item.as_str() {
                    blocked_sources.push(text.to_string());
                } else if let Some(obj) = item.as_object() {
                    let brand = obj
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("brand"))
                        .and_then(|(_, v)| v.as_str())
                        .unwrap_or("");
                    let reason = obj
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("reason"))
                        .and_then(|(_, v)| v.as_str())
                        .unwrap_or("");
                    blocked_sources.push(format!("{brand}: {reason}"));
                }
            }
        }
        let errors = root
            .get("errors")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Ok(TurkeyPublicManuals {
            manuals,
            blocked_sources,
            errors,
            provenance: Provenance::new(source, Confidence::OemManual),
        })
    }

    pub fn load(path: &str) -> Result<Self> {
        let text = read_text(Path::new(path))?;
        Self::parse_json(&text, path).map_err(|e| path_context(e, path))
    }

    pub fn search(&self, filter: &str) -> Vec<&TurkeyManualEntry> {
        self.manuals
            .iter()
            .filter(|entry| entry.matches(filter))
            .collect()
    }

    pub fn lookup(&self, id: &str) -> Option<&TurkeyManualEntry> {
        self.manuals
            .iter()
            .find(|entry| entry.id.eq_ignore_ascii_case(id.trim()))
    }

    pub fn filter_json(&self, filter: Option<&str>) -> Json {
        let filter_text = filter.map(str::trim).unwrap_or("");
        let matched = self.search(filter_text);
        let entries = Json::Array(matched.iter().map(|entry| entry.to_json()).collect());
        json_with_provenance(
            &self.provenance,
            vec![
                (
                    "filter",
                    if filter_text.is_empty() {
                        Json::Null
                    } else {
                        jstr(filter_text)
                    },
                ),
                ("manual_count", jnum(self.manuals.len())),
                ("matched_count", jnum(matched.len())),
                (
                    "blocked_sources",
                    Json::Array(self.blocked_sources.iter().map(|s| jstr(s)).collect()),
                ),
                (
                    "errors",
                    Json::Array(self.errors.iter().map(|s| jstr(s)).collect()),
                ),
                ("manuals", entries),
            ],
        )
    }

    pub fn to_json(&self) -> Json {
        self.filter_json(None)
    }
}

/// Complete manuals knowledge base for `<pipeline_dir>` (normally
/// `data/staged/manuals_pipeline`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManualsKb {
    pub root: String,
    pub fiat: FiatEdc16Manual,
    pub pq25: VagPq25Coding,
    pub reports: DiagReportsIndex,
    pub ssp: SspCatalog,
    pub archive_texts: ArchiveTextIndex,
    /// Optional public Turkey-market OEM manuals manifest; absent in minimal
    /// synthetic fixtures and clean checkouts without local `data/`.
    pub turkey_public: Option<TurkeyPublicManuals>,
    pub provenance: Provenance,
}

/// Load every manuals KB source under `<pipeline_dir>`.
pub fn load_manuals_kb(pipeline_dir: &str) -> Result<ManualsKb> {
    let root = Path::new(pipeline_dir);
    let parsed_dir = root.join("parsed");
    let fiat_path = parsed_dir.join("fiat_ducato_edc16c39_manual.json");
    let pq25_path = parsed_dir.join("vag_pq25_vcds_coding.json");
    let reports_path = parsed_dir.join("archive_diag_reports_dtcs.json");
    let ssp_path = root.join("volkspage_ssp_catalog.json");

    let fiat = FiatEdc16Manual::load(&fiat_path.to_string_lossy())?;
    let pq25 = VagPq25Coding::load(&pq25_path.to_string_lossy())?;
    let reports = DiagReportsIndex::load(&reports_path.to_string_lossy())?;
    let ssp = SspCatalog::load(&ssp_path.to_string_lossy())?;
    let archive_texts = load_archive_text_index(pipeline_dir)?;
    let turkey_path = parsed_dir.join("turkey_public_manuals.json");
    let turkey_public = if turkey_path.is_file() {
        Some(TurkeyPublicManuals::load(&turkey_path.to_string_lossy())?)
    } else {
        None
    };
    let root_string = root.to_string_lossy().into_owned();
    let provenance = Provenance::new(root_string.clone(), Confidence::ImportedUnverified);

    Ok(ManualsKb {
        root: root_string,
        fiat,
        pq25,
        reports,
        ssp,
        archive_texts,
        turkey_public,
        provenance,
    })
}

impl ManualsKb {
    pub fn load(pipeline_dir: &str) -> Result<Self> {
        load_manuals_kb(pipeline_dir)
    }

    pub fn summary_json(&self) -> Json {
        let fiat_summary = json_with_provenance(
            &self.fiat.provenance,
            vec![
                ("ecu", jstr(&self.fiat.ecu)),
                ("dtc_count", jnum(self.fiat.dtcs.len())),
                (
                    "service_command_chars",
                    jnum(self.fiat.service_commands.char_count()),
                ),
                (
                    "service_command_lines",
                    jnum(self.fiat.service_commands.line_count()),
                ),
            ],
        );
        let pq25_summary = json_with_provenance(
            &self.pq25.provenance,
            vec![
                ("entry_count", jnum(self.pq25.entries.len())),
                ("platform_count", jnum(self.pq25.platforms.len())),
                (
                    "platforms",
                    Json::Array(self.pq25.platforms.iter().map(|p| jstr(p)).collect()),
                ),
                ("unique_bytes", jnum(self.pq25.unique_bytes().len())),
            ],
        );
        let reports_summary = json_with_provenance(
            &self.reports.provenance,
            vec![
                ("report_count", jnum(self.reports.report_count())),
                (
                    "total_code_hits",
                    jnum(self.reports.total_code_hits()),
                ),
                (
                    "unique_df_codes",
                    jnum(self.reports.unique_df_code_count()),
                ),
                (
                    "unique_obd_codes",
                    jnum(self.reports.unique_obd_code_count()),
                ),
                ("unique_codes", jnum(self.reports.code_index.len())),
                (
                    "reports_with_codes",
                    jnum(self.reports.reports_with_codes_count()),
                ),
            ],
        );
        let ssp_summary = json_with_provenance(
            &self.ssp.provenance,
            vec![
                ("ssp_count", jnum(self.ssp.entries.len())),
                (
                    "min_number",
                    match self.ssp.min_number() {
                        Some(number) => jnum(number as usize),
                        None => Json::Null,
                    },
                ),
                (
                    "max_number",
                    match self.ssp.max_number() {
                        Some(number) => jnum(number as usize),
                        None => Json::Null,
                    },
                ),
            ],
        );
        json_with_provenance(
            &self.provenance,
            vec![
                ("root", jstr(&self.root)),
                ("fiat_edc16c39", fiat_summary),
                ("vag_pq25_coding", pq25_summary),
                ("diag_reports", reports_summary),
                ("ssp_catalog", ssp_summary),
                ("archive_text", self.archive_texts.to_json()),
                (
                    "turkey_public",
                    match &self.turkey_public {
                        Some(turkey) => turkey.to_json(),
                        None => Json::Null,
                    },
                ),
            ],
        )
    }

    pub fn edc16_json(&self, code: Option<&str>) -> Json {
        match code.map(str::trim).filter(|value| !value.is_empty()) {
            Some(code) => self.fiat.lookup_json(code),
            None => self.fiat.to_json(),
        }
    }

    pub fn pq25_json(&self, filter: Option<&str>) -> Json {
        self.pq25.filter_json(filter)
    }

    pub fn reports_json(&self, filter: Option<&str>) -> Json {
        self.reports.reports_json(filter)
    }

    pub fn ssp_json(&self, filter: Option<&str>) -> Json {
        self.ssp.filter_json(filter)
    }

    pub fn archive_texts_json(&self) -> Json {
        self.archive_texts.to_json()
    }

    pub fn turkey_public_json(&self, filter: Option<&str>) -> Json {
        match &self.turkey_public {
            Some(turkey) => turkey.filter_json(filter),
            None => json_with_provenance(
                &self.provenance,
                vec![
                    ("manual_count", jnum(0)),
                    ("matched_count", jnum(0)),
                    ("manuals", Json::Array(Vec::new())),
                ],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    fn manuals_root() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        [
            manifest.join("../../data/staged/manuals_pipeline"),
            PathBuf::from("data/staged/manuals_pipeline"),
            PathBuf::from("../../data/staged/manuals_pipeline"),
        ]
        .into_iter()
        .find(|path| path.is_dir())
    }

    fn real_kb() -> Option<&'static ManualsKb> {
        static CACHE: OnceLock<Option<ManualsKb>> = OnceLock::new();
        CACHE
            .get_or_init(|| {
                let root = manuals_root()?;
                Some(ManualsKb::load(&root.to_string_lossy()).expect("load real manuals KB"))
            })
            .as_ref()
    }

    fn parse_json_str(value: &Json) -> Json {
        json::parse(&json::stringify(value)).expect("JSON helper output must be valid JSON")
    }

    fn assert_provenance_fields(value: &Json, expected_confidence: &str) {
        assert_eq!(
            value.get("license").and_then(Json::as_str),
            Some(LICENSE_UNSPECIFIED)
        );
        assert_eq!(
            value.get("confidence").and_then(Json::as_str),
            Some(expected_confidence)
        );
        assert_eq!(
            value.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        let source = value
            .get("source")
            .and_then(Json::as_str)
            .expect("missing source");
        assert!(!source.trim().is_empty(), "empty source");
    }

    fn count_vehicle_verified_true(value: &Json) -> usize {
        match value {
            Json::Object(entries) => entries
                .iter()
                .map(|(key, item)| {
                    let own = usize::from(
                        key == "vehicle_verified" && matches!(item, Json::Bool(true)),
                    );
                    own + count_vehicle_verified_true(item)
                })
                .sum(),
            Json::Array(items) => items.iter().map(count_vehicle_verified_true).sum(),
            _ => 0,
        }
    }

    #[test]
    fn real_turkey_public_manuals_lookup_and_summary() {
        let Some(kb) = real_kb() else { return; };
        let Some(turkey) = &kb.turkey_public else { return; };
        assert_eq!(turkey.manuals.len(), 9);
        assert_eq!(turkey.blocked_sources.len(), 2);
        assert!(turkey.errors.is_empty());
        assert!(turkey.manuals.iter().all(|entry| {
            !entry.provenance.vehicle_verified
                && entry.provenance.confidence == Confidence::OemManual
                && entry.bytes > 1_000_000
                && entry.pages.is_some_and(|pages| pages > 100)
                && entry.chars > 100_000
                && entry.sha256.len() == 64
                && entry.url.starts_with("http")
        }));
        let togg = turkey.lookup("togg_t10x_tr").expect("Togg T10X TR manual");
        assert!(togg.title.contains("T10X"));
        assert!(togg.url.contains("togg.cloud"));
        assert_eq!(togg.language, "tr");
        let clio = turkey.lookup("renault_clio_tr").expect("Clio TR manual");
        assert!(clio.brand == "Renault" && clio.model.contains("Clio"));
        assert_eq!(turkey.search("Duster").len(), 1);
        assert_eq!(turkey.search("Togg").len(), 2);
        assert_eq!(turkey.search("fiat tipo").len(), 2);
        assert!(turkey.search("no-such-manual").is_empty());

        let filtered = parse_json_str(&kb.turkey_public_json(Some("Clio")));
        assert_eq!(filtered.get("matched_count").and_then(Json::as_u32), Some(1));
        assert_eq!(filtered.get("manual_count").and_then(Json::as_u32), Some(9));
        assert_provenance_fields(&filtered, "oem_manual");
        let items = filtered.get("manuals").and_then(Json::as_array).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("id").and_then(Json::as_str), Some("renault_clio_tr"));
        assert_eq!(items[0].get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(count_vehicle_verified_true(&filtered), 0);
        let summary = parse_json_str(&kb.summary_json());
        assert_eq!(
            summary
                .get("turkey_public")
                .and_then(|v| v.get("manual_count"))
                .and_then(Json::as_u32),
            Some(9)
        );
    }

    #[test]
    fn turkey_public_missing_file_is_optional_and_parse_errors_are_clear() {
        let err = TurkeyPublicManuals::parse_json("[]", "x.json").unwrap_err();
        assert!(err.to_string().contains("expected JSON object"), "{err}");
        let err = TurkeyPublicManuals::parse_json("{}", "x.json").unwrap_err();
        assert!(err.to_string().contains("manuals"), "{err}");
        let err = TurkeyPublicManuals::parse_json(
            r#"{"manuals":[{"id":"x","brand":"B","model":"M","language":"tr","title":"T","url":"ftp://bad"}]}"#,
            "x.json",
        )
        .unwrap_err();
        assert!(err.to_string().contains("invalid url"), "{err}");
    }

    // ---- Real Fiat EDC16C39 data -----------------------------------------

    #[test]
    fn real_fiat_edc16c39_counts_lookup_and_provenance() {
        let Some(kb) = real_kb() else { return; };
        let fiat = &kb.fiat;
        assert_eq!(fiat.dtcs.len(), 110);
        assert_eq!(fiat.provenance.confidence, Confidence::OemManual);
        assert_eq!(fiat.provenance.confidence.as_str(), "oem_manual");
        assert!(!fiat.provenance.vehicle_verified);
        assert_eq!(fiat.provenance.license, LICENSE_UNSPECIFIED);
        assert!(fiat
            .provenance
            .source
            .contains("fiat_ducato_course_outline.pdf"));
        assert_eq!(
            fiat.ecu,
            "Bosch EDC16C39 (Fiat Ducato / Croma / Alfa 159 / Doblo JTD family)"
        );
        assert_eq!(
            fiat.service_commands.char_count(),
            8_134
        );
        assert_eq!(fiat.service_commands.line_count(), 130);
        assert!(fiat.service_commands.contains("TEACH-IN RESET"));
        assert!(fiat.service_commands.contains("INJECTOR REPLACEMENT"));
        assert!(fiat.service_commands.contains("LAMBDA SENSOR"));
        assert!(fiat.service_commands.contains("AIR FLOW METER"));

        let p0016 = fiat.lookup("P0016").expect("P0016");
        assert_eq!(p0016.description, "Timing/rpm synchronisation");
        assert_eq!(p0016.provenance.confidence, Confidence::OemManual);
        assert!(!p0016.provenance.vehicle_verified);
        assert_eq!(
            fiat.lookup("p0271").map(|dtc| dtc.description.as_str()),
            Some("Cylinder 4 injector")
        );
        assert_eq!(
            fiat.lookup("P0401").map(|dtc| dtc.description.as_str()),
            Some("EGR valve")
        );
        assert_eq!(
            fiat.lookup("P1219").map(|dtc| dtc.description.as_str()),
            Some("Regeneration time too long")
        );
        assert_eq!(
            fiat.lookup("P2084").map(|dtc| dtc.description.as_str()),
            Some("Temp snsr at particulate filter inlet presetting")
        );
        assert_eq!(
            fiat.lookup("P0102").map(|dtc| dtc.description.as_str()),
            Some("Air flow meter adapt offset")
        );
        assert_eq!(
            fiat.lookup("P2A00").map(|dtc| dtc.description.as_str()),
            Some("Lambda sensor")
        );
        assert!(fiat.lookup("P9999").is_none());
        assert!(fiat.lookup("").is_none());

        assert!(fiat
            .dtcs
            .values()
            .all(|dtc| dtc.provenance.confidence == Confidence::OemManual
                && !dtc.provenance.vehicle_verified));
    }

    #[test]
    fn real_fiat_edc16c39_json_helpers() {
        let Some(kb) = real_kb() else { return; };
        let full = parse_json_str(&kb.edc16_json(None));
        assert_provenance_fields(&full, "oem_manual");
        assert_eq!(full.get("dtc_count").and_then(Json::as_u32), Some(110));
        assert_eq!(
            full.get("ecu").and_then(Json::as_str),
            Some("Bosch EDC16C39 (Fiat Ducato / Croma / Alfa 159 / Doblo JTD family)")
        );
        let dtcs = full.get("dtcs").and_then(Json::as_array).unwrap();
        assert_eq!(dtcs.len(), 110);
        // Sorted by code in BTreeMap order.
        assert_eq!(dtcs[0].get("code").and_then(Json::as_str), Some("P0016"));
        assert_provenance_fields(&dtcs[0], "oem_manual");
        let commands = full.get("service_commands").unwrap();
        assert_provenance_fields(commands, "oem_manual");
        assert_eq!(commands.get("char_count").and_then(Json::as_u32), Some(8_134));
        assert_eq!(commands.get("line_count").and_then(Json::as_u32), Some(130));
        assert!(commands
            .get("extract")
            .and_then(Json::as_str)
            .is_some_and(|text| text.contains("TEACH-IN RESET")));
        assert_eq!(count_vehicle_verified_true(&full), 0);

        let lookup = parse_json_str(&kb.edc16_json(Some("p1219")));
        assert_provenance_fields(&lookup, "oem_manual");
        assert_eq!(lookup.get("query").and_then(Json::as_str), Some("p1219"));
        assert_eq!(lookup.get("found"), Some(&Json::Bool(true)));
        let dtc = lookup.get("dtc").unwrap();
        assert_eq!(dtc.get("code").and_then(Json::as_str), Some("P1219"));
        assert_eq!(
            dtc.get("description").and_then(Json::as_str),
            Some("Regeneration time too long")
        );
        assert_provenance_fields(dtc, "oem_manual");

        let unknown = parse_json_str(&kb.edc16_json(Some("P9999")));
        assert_eq!(unknown.get("found"), Some(&Json::Bool(false)));
        assert_eq!(unknown.get("dtc"), Some(&Json::Null));
        assert_provenance_fields(&unknown, "oem_manual");
    }

    // ---- Real VAG PQ25 VCDS coding ---------------------------------------

    #[test]
    fn real_pq25_counts_platforms_and_lookup() {
        let Some(kb) = real_kb() else { return; };
        let pq25 = &kb.pq25;
        assert_eq!(pq25.entries.len(), 39);
        assert_eq!(
            pq25.platforms,
            vec![
                "Seat Ibiza 6J".to_string(),
                "VW Polo 6R".to_string(),
                "Skoda Fabia II".to_string(),
                "Audi A1 8X (PQ25)".to_string(),
            ]
        );
        assert_eq!(pq25.provenance.confidence, Confidence::ForumReported);
        assert_eq!(pq25.provenance.confidence.as_str(), "forum_reported");
        assert!(!pq25.provenance.vehicle_verified);
        assert!(pq25
            .provenance
            .source
            .contains("seat_ibiza_6j_vcds_options.pdf"));
        assert_eq!(
            pq25.unique_bytes(),
            vec![0, 1, 2, 3, 4, 5, 10, 11, 12, 13, 14, 15, 17, 21, 22, 23]
        );

        let first = &pq25.entries[0];
        assert_eq!(first.component, "BCM PQ25 (09 - Cent. Elect.)");
        assert_eq!(first.byte, 0);
        assert_eq!(first.bits, "0");
        assert!(first.purpose.starts_with("Switch bit 0 to 1"));
        assert_eq!(
            first.provenance.source,
            pq25.provenance.source
        );
        assert_eq!(
            pq25.entries[3].purpose,
            "Switch bit 5 to 1 to disable this option. This way the doors won't re-lock 30 seconds after you unlocked the doors through the remote and haven't opened a door yet. The description in the screenshot states the opposite, it IS active when the bit is 0, at least in my car! VCDS options Seat Ibiza 6J. Refer to Seat-online.nl Back to Index Page 4 of 29"
        );
        // Empty-source purpose and empty list-valued fields are preserved as-is.
        let empty_purpose = pq25
            .entries
            .iter()
            .find(|entry| entry.byte == 4 && entry.bits == "6")
            .unwrap();
        assert_eq!(empty_purpose.purpose, "");
        let several = pq25
            .entries
            .iter()
            .find(|entry| entry.byte == 11)
            .unwrap();
        assert_eq!(several.bits, "Several.");
        assert_eq!(pq25.by_byte(14).len(), 3);
        assert_eq!(pq25.by_byte(0).len(), 9);
        assert!(pq25.by_byte(255).is_empty());
        assert!(pq25
            .entries
            .iter()
            .all(|entry| entry.provenance.confidence == Confidence::ForumReported
                && !entry.provenance.vehicle_verified));
    }

    #[test]
    fn real_pq25_search_and_json_helpers() {
        let Some(kb) = real_kb() else { return; };
        assert_eq!(kb.pq25.search("").len(), 39);
        assert_eq!(kb.pq25.search("KOMBI").len(), 2);
        assert_eq!(kb.pq25.search("kombi").len(), 2);
        assert_eq!(kb.pq25.search("TELEFON").len(), 6);
        assert_eq!(kb.pq25.search("gateway").len(), 1);
        assert_eq!(kb.pq25.search("mirror").len(), 1);
        assert_eq!(kb.pq25.search("byte 14").len(), 6);
        assert_eq!(kb.pq25.search("unlock").len(), 5);
        assert_eq!(kb.pq25.search("rain sensor").len(), 4);
        assert!(kb.pq25.search("nonexistent-pq25-filter").is_empty());

        let filtered = parse_json_str(&kb.pq25_json(Some("KOMBI")));
        assert_provenance_fields(&filtered, "forum_reported");
        assert_eq!(filtered.get("filter").and_then(Json::as_str), Some("KOMBI"));
        assert_eq!(filtered.get("entry_count").and_then(Json::as_u32), Some(39));
        assert_eq!(
            filtered.get("matched_count").and_then(Json::as_u32),
            Some(2)
        );
        let entries = filtered.get("entries").and_then(Json::as_array).unwrap();
        assert_eq!(entries.len(), 2);
        assert_provenance_fields(&entries[0], "forum_reported");
        assert!(entries[0]
            .get("component")
            .and_then(Json::as_str)
            .is_some_and(|component| component.starts_with("KOMBI")));
        assert_eq!(entries[0].get("byte").and_then(Json::as_u32), Some(1));
        assert_eq!(
            entries[0].get("purpose").and_then(Json::as_str),
            Some(
                "Disable/enable the seat belt warning. When you drive faster than 15 km/h without wearing a seat belt the car gives a warning sound. (Thanks to Torque for pointing this out). VCDS options Seat Ibiza 6J. Refer to Seat-online.nl Back to Index Page 22 of 29"
            )
        );
        assert_eq!(count_vehicle_verified_true(&filtered), 0);

        let all = parse_json_str(&kb.pq25_json(None));
        assert_eq!(all.get("filter"), Some(&Json::Null));
        assert_eq!(
            all.get("entries").and_then(Json::as_array).map(<[Json]>::len),
            Some(39)
        );
        let empty = parse_json_str(&kb.pq25_json(Some("nonexistent-pq25-filter")));
        assert_eq!(empty.get("matched_count").and_then(Json::as_u32), Some(0));
        assert!(empty.get("entries").and_then(Json::as_array).unwrap().is_empty());
    }

    // ---- Real diagnostic reports -----------------------------------------

    #[test]
    fn real_diag_reports_counts_and_code_index() {
        let Some(kb) = real_kb() else { return; };
        let reports = &kb.reports;
        assert_eq!(reports.report_count(), 49);
        assert_eq!(reports.total_code_hits(), 56);
        assert_eq!(reports.unique_df_code_count(), 36);
        assert_eq!(reports.unique_obd_code_count(), 4);
        assert_eq!(reports.code_index.len(), 40);
        assert_eq!(reports.reports_with_codes_count(), 23);
        assert_eq!(reports.provenance.confidence, Confidence::ImportedUnverified);
        assert_eq!(reports.provenance.confidence.as_str(), "imported_unverified");
        assert!(!reports.provenance.vehicle_verified);
        assert!(reports
            .provenance
            .source
            .ends_with("parsed/archive_diag_reports_dtcs.json"));
        assert!(reports
            .reports
            .iter()
            .all(|report| report.provenance.confidence == Confidence::ImportedUnverified
                && !report.provenance.vehicle_verified));

        let sum_df: usize = reports.reports.iter().map(|r| r.df_codes.len()).sum();
        let sum_obd: usize = reports.reports.iter().map(|r| r.obd_codes.len()).sum();
        assert_eq!((sum_df, sum_obd), (49, 7));

        let clio = reports
            .reports
            .iter()
            .find(|report| report.file == "Renault_Clio_III_X85_2005_Diesel_General_CAN.pdf")
            .expect("Clio 2005 diesel report");
        assert_eq!(clio.chars, 2_869);
        assert_eq!(
            clio.df_codes,
            vec!["DF008", "DF009", "DF025", "DF038"]
        );
        assert!(clio.obd_codes.is_empty());
        assert!(clio.provenance.source.ends_with(
            "parsed/archive_diag_reports_dtcs.json#Renault_Clio_III_X85_2005_Diesel_General_CAN.pdf"
        ));

        let peugeot = reports
            .reports
            .iter()
            .find(|report| report.file == "Peugeot_807_V2_2003_Diesel_Bosch_EDC15C2.pdf")
            .unwrap();
        assert_eq!(peugeot.chars, 2_131);
        assert!(peugeot.df_codes.is_empty());
        assert_eq!(peugeot.obd_codes, vec!["P0102", "P0483", "P0704"]);

        let honda = reports
            .reports
            .iter()
            .find(|report| report.file == "honda_crv_III_2007_diesel.pdf.pdf")
            .unwrap();
        assert_eq!(honda.obd_codes, vec!["P1401"]);

        let df025 = reports.lookup_code("df025").expect("DF025 index");
        assert_eq!(df025.len(), 3);
        assert!(df025.iter().all(|occ| occ.kind == DiagCodeKind::Df));
        let sources: BTreeSet<&str> = df025
            .iter()
            .map(|occ| occ.provenance.source.as_str())
            .collect();
        assert_eq!(sources.len(), 3);
        assert!(df025.iter().all(|occ| occ.report_file.contains("Renault_")));
        assert_eq!(reports.lookup_code("DF436").map(<[DiagCodeOccurrence]>::len), Some(3));
        assert_eq!(reports.lookup_code("P0102").map(<[DiagCodeOccurrence]>::len), Some(2));
        let p1401 = reports.lookup_code("P1401").expect("P1401");
        assert_eq!(p1401.len(), 1);
        assert_eq!(p1401[0].kind, DiagCodeKind::Obd);
        assert_eq!(p1401[0].report_file, "honda_crv_III_2007_diesel.pdf.pdf");
        assert!(reports.lookup_code("DF999").is_none());

        // The Fiat manual has its own P0102 row; overlaps stay separate and
        // both keep their own sources (no overwriting).
        assert_eq!(
            kb.fiat.lookup("P0102").map(|dtc| dtc.description.as_str()),
            Some("Air flow meter adapt offset")
        );
        assert_eq!(reports.lookup_code("P0102").unwrap().len(), 2);
        assert_eq!(reports.lookup_code("P0102").unwrap()[0].kind, DiagCodeKind::Obd);
    }

    #[test]
    fn real_diag_reports_json_search_and_lookup() {
        let Some(kb) = real_kb() else { return; };
        let all = parse_json_str(&kb.reports_json(None));
        assert_provenance_fields(&all, "imported_unverified");
        assert_eq!(all.get("report_count").and_then(Json::as_u32), Some(49));
        assert_eq!(all.get("total_code_hits").and_then(Json::as_u32), Some(56));
        assert_eq!(all.get("unique_df_codes").and_then(Json::as_u32), Some(36));
        assert_eq!(all.get("unique_obd_codes").and_then(Json::as_u32), Some(4));
        assert_eq!(all.get("unique_codes").and_then(Json::as_u32), Some(40));
        assert_eq!(all.get("reports_with_codes").and_then(Json::as_u32), Some(23));
        assert_eq!(all.get("filter"), Some(&Json::Null));
        assert_eq!(
            all.get("reports").and_then(Json::as_array).map(<[Json]>::len),
            Some(49)
        );
        let code_index = all.get("code_index").and_then(Json::as_array).unwrap();
        assert_eq!(code_index.len(), 40);
        assert_provenance_fields(&code_index[0], "imported_unverified");
        assert_eq!(code_index[0].get("code").and_then(Json::as_str), Some("DF001"));
        assert_eq!(count_vehicle_verified_true(&all), 0);

        let df025 = parse_json_str(&kb.reports_json(Some("DF025")));
        assert_provenance_fields(&df025, "imported_unverified");
        assert_eq!(df025.get("filter").and_then(Json::as_str), Some("DF025"));
        assert_eq!(df025.get("matched_reports").and_then(Json::as_u32), Some(3));
        let matched = df025.get("reports").and_then(Json::as_array).unwrap();
        assert_eq!(matched.len(), 3);
        assert_provenance_fields(&matched[0], "imported_unverified");
        assert_eq!(
            df025.get("code_index").and_then(Json::as_array).map(<[Json]>::len),
            Some(1)
        );

        let clio = parse_json_str(&kb.reports_json(Some("Clio")));
        assert_eq!(clio.get("matched_reports").and_then(Json::as_u32), Some(26));
        assert_eq!(
            clio.get("code_index").and_then(Json::as_array).map(<[Json]>::len),
            Some(0)
        );

        let renault = parse_json_str(&kb.reports_json(Some("renault")));
        assert_eq!(
            renault.get("matched_reports").and_then(Json::as_u32),
            Some(36)
        );
        let dacia = parse_json_str(&kb.reports_json(Some("Dacia")));
        assert_eq!(
            dacia.get("matched_reports").and_then(Json::as_u32),
            Some(4)
        );
        let p1401 = parse_json_str(&kb.reports_json(Some("P1401")));
        assert_eq!(p1401.get("matched_reports").and_then(Json::as_u32), Some(1));
        let peugeot_807 = parse_json_str(&kb.reports_json(Some("Peugeot 807")));
        assert_eq!(
            peugeot_807.get("matched_reports").and_then(Json::as_u32),
            Some(1)
        );
        let none = parse_json_str(&kb.reports_json(Some("ZZZ")));
        assert_eq!(none.get("matched_reports").and_then(Json::as_u32), Some(0));
        assert!(none.get("reports").and_then(Json::as_array).unwrap().is_empty());

        let lookup = parse_json_str(&kb.reports.lookup_code_json("df025"));
        assert_provenance_fields(&lookup, "imported_unverified");
        assert_eq!(lookup.get("found"), Some(&Json::Bool(true)));
        assert_eq!(lookup.get("count").and_then(Json::as_u32), Some(3));
        let occurrences = lookup.get("occurrences").and_then(Json::as_array).unwrap();
        assert_eq!(occurrences.len(), 3);
        assert_provenance_fields(&occurrences[0], "imported_unverified");
        assert!(occurrences[0]
            .get("source")
            .and_then(Json::as_str)
            .unwrap()
            .contains("#"));
        let unknown = parse_json_str(&kb.reports.lookup_code_json("DF999"));
        assert_eq!(unknown.get("found"), Some(&Json::Bool(false)));
        assert_eq!(unknown.get("count").and_then(Json::as_u32), Some(0));
    }

    // ---- Real VW SSP catalog ---------------------------------------------

    #[test]
    fn real_ssp_catalog_counts_and_search() {
        let Some(kb) = real_kb() else { return; };
        let ssp = &kb.ssp;
        assert_eq!(ssp.entries.len(), 61);
        assert_eq!(ssp.entries[0].number, 201);
        assert_eq!(ssp.entries[0].path, "ssp/SSP_201.pdf");
        assert_eq!(ssp.entries[60].number, 299);
        assert_eq!(ssp.entries[60].path, "ssp/SSP_299.pdf");
        assert_eq!(ssp.min_number(), Some(201));
        assert_eq!(ssp.max_number(), Some(299));
        let unique_numbers: BTreeSet<u32> = ssp.entries.iter().map(|e| e.number).collect();
        assert_eq!(unique_numbers.len(), 61);
        assert_eq!(ssp.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!ssp.provenance.vehicle_verified);
        assert!(ssp
            .provenance
            .source
            .ends_with("volkspage_ssp_catalog.json"));
        assert!(ssp
            .entries
            .iter()
            .all(|entry| entry.provenance.confidence == Confidence::ImportedUnverified
                && !entry.provenance.vehicle_verified));
        // Upper-case `.PDF` suffixes in the catalog are preserved verbatim.
        let ssp216 = ssp.lookup(216).expect("SSP 216");
        assert_eq!(ssp216.path, "ssp/SSP_216.PDF");
        assert!(ssp216
            .provenance
            .source
            .ends_with("volkspage_ssp_catalog.json#ssp/SSP_216.PDF"));
        assert!(ssp.lookup(308).is_none());

        assert_eq!(ssp.search("").len(), 61);
        assert_eq!(ssp.search("238").len(), 1);
        assert_eq!(ssp.search("238")[0].path, "ssp/SSP_238.pdf");
        assert_eq!(ssp.search("ssp_238.pdf").len(), 1);
        assert_eq!(ssp.search("SSP_2").len(), 61);
        assert_eq!(ssp.search("ssp").len(), 61);
        assert_eq!(ssp.search(".pdf").len(), 61);
        assert_eq!(ssp.search("201").len(), 1);
        assert!(ssp.search("999").is_empty());

        let all = parse_json_str(&kb.ssp_json(None));
        assert_provenance_fields(&all, "imported_unverified");
        assert_eq!(all.get("ssp_count").and_then(Json::as_u32), Some(61));
        assert_eq!(
            all.get("entries").and_then(Json::as_array).map(<[Json]>::len),
            Some(61)
        );
        assert_eq!(all.get("filter"), Some(&Json::Null));
        assert_provenance_fields(
            &all.get("entries").and_then(Json::as_array).unwrap()[0],
            "imported_unverified",
        );
        let filtered = parse_json_str(&kb.ssp_json(Some("238")));
        assert_eq!(filtered.get("matched_count").and_then(Json::as_u32), Some(1));
        let entries = filtered.get("entries").and_then(Json::as_array).unwrap();
        assert_eq!(entries[0].get("number").and_then(Json::as_u32), Some(238));
        assert_eq!(
            entries[0].get("path").and_then(Json::as_str),
            Some("ssp/SSP_238.pdf")
        );
        assert_provenance_fields(&entries[0], "imported_unverified");
        assert_eq!(count_vehicle_verified_true(&all), 0);
    }

    // ---- Real archive text index -----------------------------------------

    #[test]
    fn real_archive_text_index_counts_keywords_and_summary() {
        let Some(kb) = real_kb() else { return; };
        let archive = &kb.archive_texts;
        assert_eq!(archive.files.len(), 10);
        assert_eq!(archive.total_bytes(), 1_379_870);
        assert_eq!(archive.total_chars(), 1_369_396);
        assert_eq!(archive.total_lines(), 30_162);
        assert_eq!(archive.total_words(), 132_005);
        assert_eq!(archive.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!archive.provenance.vehicle_verified);
        assert!(archive.provenance.source.ends_with("archive_pdfs"));
        let names: Vec<&str> = archive.files.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "AutomotiveStandardEcuProgramming_283__StandardEcuReprogramming-Part1-GeneralDescription.pdf.txt",
                "ecu_reprog_part2.pdf.txt",
                "ecu_reprog_part4_bootloader.pdf.txt",
                "fiat_500_manuale_ocr.pdf.txt",
                "fiat_ducato_course_outline.pdf.txt",
                "kwp2000_plus_manual.pdf.txt",
                "magneti_marelli_2011.pdf.txt",
                "manualzilla-id-6215982__6215982.pdf.txt",
                "renault-clio-iii-x-85-2012-diesel-general-can-2023.09.24-17.47.04__honda crv III 2007 diesel.pdf.txt",
                "seat_ibiza_6j_vcds_options.pdf.txt",
            ]
        );

        let ducato = archive
            .find_file("fiat_ducato_course_outline.pdf.txt")
            .expect("Fiat Ducato course outline text");
        assert_eq!(
            (ducato.bytes, ducato.chars, ducato.lines, ducato.words),
            (344_468, 342_663, 7_424, 34_898)
        );
        assert_eq!(ducato.keyword_count("CAN"), 60);
        assert_eq!(ducato.keyword_count("can"), 60);
        assert_eq!(ducato.keyword_count("injector"), 82);
        assert_eq!(ducato.keyword_count("PROXI"), 4);
        assert_eq!(ducato.keyword_count("EDC16"), 3);
        assert_eq!(ducato.keyword_count("DPF"), 2);
        assert_eq!(ducato.keyword_count("reset"), 19);
        assert_eq!(ducato.keyword_count("OBD"), 2);
        assert_eq!(ducato.keyword_count("DTC"), 3);
        assert_eq!(ducato.keyword_count("VCDS"), 0);
        assert_eq!(ducato.provenance.confidence, Confidence::ImportedUnverified);
        assert!(!ducato.provenance.vehicle_verified);
        assert!(ducato
            .provenance
            .source
            .ends_with("archive_pdfs/fiat_ducato_course_outline.pdf.txt"));

        let ibiza = archive
            .find_file("seat_ibiza_6j_vcds_options.pdf.txt")
            .expect("Seat Ibiza VCDS text");
        assert_eq!(
            (ibiza.bytes, ibiza.chars, ibiza.lines, ibiza.words),
            (32_746, 32_692, 832, 4_564)
        );
        assert_eq!(ibiza.keyword_count("CAN"), 39);
        assert_eq!(ibiza.keyword_count("VCDS"), 41);
        assert_eq!(ibiza.keyword_count("byte"), 85);

        let k9k = archive
            .find_file("manualzilla-id-6215982__6215982.pdf.txt")
            .expect("N.T.6006A K9K text");
        assert_eq!(k9k.bytes, 789_516);
        assert_eq!(k9k.chars, 782_120);
        assert_eq!(k9k.lines, 17_574);
        assert_eq!(k9k.words, 74_240);
        assert_eq!(k9k.keyword_count("CAN"), 91);
        assert_eq!(k9k.keyword_count("PROXI"), 5);
        // Document identifiers present in the extract itself.
        let k9k_text = fs::read_to_string(&k9k.provenance.source).unwrap();
        assert!(k9k_text.contains("N.T.6006A"));
        assert!(k9k_text.contains("K9K"));

        let marelli = archive
            .find_file("magneti_marelli_2011.pdf.txt")
            .expect("Magneti Marelli 2011 text");
        assert_eq!(marelli.bytes, 32_534);
        assert_eq!(marelli.keyword_count("CAN"), 16);
        assert_eq!(marelli.keyword_count("injector"), 16);
        assert_eq!(marelli.keyword_count("DPF"), 2);
        assert_eq!(marelli.keyword_count("OBD"), 9);
        assert_eq!(marelli.keyword_count("reset"), 5);
        assert!(marelli.keywords.contains_key("0x"));
        assert_eq!(marelli.keyword_count("unknown-keyword"), 0);

        let summary = parse_json_str(&kb.summary_json());
        assert_provenance_fields(&summary, "imported_unverified");
        assert_eq!(summary.get("root").and_then(Json::as_str), Some(kb.root.as_str()));
        let fiat = summary.get("fiat_edc16c39").unwrap();
        assert_provenance_fields(fiat, "oem_manual");
        assert_eq!(fiat.get("dtc_count").and_then(Json::as_u32), Some(110));
        assert_eq!(fiat.get("service_command_lines").and_then(Json::as_u32), Some(130));
        let pq25 = summary.get("vag_pq25_coding").unwrap();
        assert_provenance_fields(pq25, "forum_reported");
        assert_eq!(pq25.get("entry_count").and_then(Json::as_u32), Some(39));
        assert_eq!(pq25.get("unique_bytes").and_then(Json::as_u32), Some(16));
        let reports = summary.get("diag_reports").unwrap();
        assert_provenance_fields(reports, "imported_unverified");
        assert_eq!(reports.get("report_count").and_then(Json::as_u32), Some(49));
        assert_eq!(reports.get("total_code_hits").and_then(Json::as_u32), Some(56));
        assert_eq!(reports.get("unique_codes").and_then(Json::as_u32), Some(40));
        let ssp = summary.get("ssp_catalog").unwrap();
        assert_provenance_fields(ssp, "imported_unverified");
        assert_eq!(ssp.get("ssp_count").and_then(Json::as_u32), Some(61));
        let archive_json = summary.get("archive_text").unwrap();
        assert_provenance_fields(archive_json, "imported_unverified");
        assert_eq!(archive_json.get("file_count").and_then(Json::as_u32), Some(10));
        assert_eq!(archive_json.get("total_bytes").and_then(Json::as_u32), Some(1_379_870));
        let files = archive_json.get("files").and_then(Json::as_array).unwrap();
        assert_eq!(files.len(), 10);
        assert_provenance_fields(&files[0], "imported_unverified");
        assert_eq!(count_vehicle_verified_true(&summary), 0);

        let archive_only = parse_json_str(&kb.archive_texts_json());
        assert_eq!(archive_only.get("file_count").and_then(Json::as_u32), Some(10));
        assert_eq!(count_vehicle_verified_true(&archive_only), 0);
    }

    // ---- Malformed inputs -------------------------------------------------

    #[test]
    fn malformed_fiat_inputs_are_rejected() {
        assert!(matches!(
            FiatEdc16Manual::parse_json("{"),
            Err(Error::Protocol(_))
        ));
        assert!(FiatEdc16Manual::parse_json("[]").is_err());
        // Missing source.
        assert!(FiatEdc16Manual::parse_json(
            r#"{"ecu":"e","dtc_count":0,"dtcs":{},"service_commands_extract":"x"}"#
        )
        .is_err());
        // dtc_count mismatch.
        assert!(FiatEdc16Manual::parse_json(
            r#"{"source":"s","ecu":"e","dtc_count":2,"dtcs":{"P0016":"x"},"service_commands_extract":"y"}"#
        )
        .is_err());
        // Non-string description.
        assert!(FiatEdc16Manual::parse_json(
            r#"{"source":"s","ecu":"e","dtc_count":1,"dtcs":{"P0016":7},"service_commands_extract":"y"}"#
        )
        .is_err());
        // Duplicate normalized code.
        assert!(FiatEdc16Manual::parse_json(
            r#"{"source":"s","ecu":"e","dtc_count":2,"dtcs":{"P0016":"a","p0016":"b"},"service_commands_extract":"y"}"#
        )
        .is_err());
        // Empty description / empty service extract.
        assert!(FiatEdc16Manual::parse_json(
            r#"{"source":"s","ecu":"e","dtc_count":1,"dtcs":{"P0016":" "},"service_commands_extract":"y"}"#
        )
        .is_err());
        assert!(FiatEdc16Manual::parse_json(
            r#"{"source":"s","ecu":"e","dtc_count":1,"dtcs":{"P0016":"a"},"service_commands_extract":""}"#
        )
        .is_err());
    }

    #[test]
    fn malformed_pq25_inputs_are_rejected() {
        assert!(VagPq25Coding::parse_json("not json").is_err());
        assert!(VagPq25Coding::parse_json("[]").is_err());
        assert!(VagPq25Coding::parse_json(
            r#"{"source":"s","platforms":["Polo 6R"],"entry_count":1,"entries":[]}"#
        )
        .is_err());
        // Out-of-range byte.
        assert!(VagPq25Coding::parse_json(
            r#"{"source":"s","platforms":["Polo 6R"],"entry_count":1,"entries":[{"component":"BCM","byte":256,"bits":"0","purpose":"x"}]}"#
        )
        .is_err());
        // Non-integer byte.
        assert!(VagPq25Coding::parse_json(
            r#"{"source":"s","platforms":["Polo 6R"],"entry_count":1,"entries":[{"component":"BCM","byte":"0","bits":"0","purpose":"x"}]}"#
        )
        .is_err());
        // Missing purpose string.
        assert!(VagPq25Coding::parse_json(
            r#"{"source":"s","platforms":["Polo 6R"],"entry_count":1,"entries":[{"component":"BCM","byte":0,"bits":"0"}]}"#
        )
        .is_err());
        // Empty platforms.
        assert!(VagPq25Coding::parse_json(
            r#"{"source":"s","platforms":[],"entry_count":0,"entries":[]}"#
        )
        .is_err());
    }

    #[test]
    fn malformed_diag_report_inputs_are_rejected() {
        assert!(DiagReportsIndex::parse_json("{", "x.json").is_err());
        assert!(DiagReportsIndex::parse_json("[]", "x.json").is_err());
        assert!(DiagReportsIndex::parse_json("{}", "").is_err());
        // report_count mismatch.
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":0,"reports":[]}"#,
            "x.json"
        )
        .is_err());
        // total_code_hits mismatch.
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":2,"reports":[{"file":"a.pdf","chars":5,"df_codes":["DF001"],"obd_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
        // Missing code arrays / non-string code.
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":0,"reports":[{"file":"a.pdf","chars":5,"df_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":1,"reports":[{"file":"a.pdf","chars":5,"df_codes":[1],"obd_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
        // Empty code / negative chars / missing file.
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":1,"reports":[{"file":"a.pdf","chars":5,"df_codes":[""],"obd_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":0,"reports":[{"file":"a.pdf","chars":-1,"df_codes":[],"obd_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
        assert!(DiagReportsIndex::parse_json(
            r#"{"report_count":1,"total_code_hits":0,"reports":[{"chars":0,"df_codes":[],"obd_codes":[]}]}"#,
            "x.json"
        )
        .is_err());
    }

    #[test]
    fn malformed_ssp_inputs_are_rejected() {
        assert!(SspCatalog::parse_json("{", "catalog.json").is_err());
        assert!(SspCatalog::parse_json("{}", "catalog.json").is_err());
        assert!(SspCatalog::parse_json("[1]", "catalog.json").is_err());
        assert!(SspCatalog::parse_json(r#"[""]"#, "catalog.json").is_err());
        assert!(SspCatalog::parse_json(
            r#"["ssp/not_an_ssp.pdf"]"#,
            "catalog.json"
        )
        .is_err());
        assert!(SspCatalog::parse_json(
            r#"["ssp/SSP_ABC.pdf"]"#,
            "catalog.json"
        )
        .is_err());
        assert!(SspCatalog::parse_json(r#"["ssp/SSP_201.pdf"]"#, "").is_err());
        // Valid minimal catalog still parses.
        let ok = SspCatalog::parse_json(r#"["ssp/SSP_201.pdf"]"#, "catalog.json").unwrap();
        assert_eq!(ok.entries.len(), 1);
        assert_eq!(ok.entries[0].number, 201);
    }

    #[test]
    fn malformed_archive_directories_are_rejected() {
        let base = PathBuf::from("/tmp/opencode");
        fs::create_dir_all(&base).unwrap();
        let root = base.join(format!(
            "openlaunch-manuals-kb-{}-{}",
            std::process::id(),
            "bad-archive"
        ));
        let _ = fs::remove_dir_all(&root);
        let archive_dir = root.join("archive_pdfs");
        fs::create_dir_all(&archive_dir).unwrap();

        // Empty archive_pdfs directory.
        assert!(matches!(
            load_archive_text_index(&root.to_string_lossy()),
            Err(Error::Protocol(_))
        ));

        // Invalid UTF-8 text file.
        fs::write(archive_dir.join("broken.pdf.txt"), [0xFF, 0xFE, 0x00]).unwrap();
        assert!(matches!(
            load_archive_text_index(&root.to_string_lossy()),
            Err(Error::Protocol(_))
        ));

        // Missing pipeline directory.
        assert!(matches!(
            load_archive_text_index("/nonexistent-manuals-pipeline"),
            Err(Error::Io(_))
        ));
        assert!(ManualsKb::load("/nonexistent-manuals-pipeline").is_err());

        let _ = fs::remove_dir_all(&root);
    }

    // ---- Grounded simulator smoke ----------------------------------------

    #[test]
    fn simulator_smoke_uses_existing_vag_pack_and_manual_dtc_overlap() {
        let Some(kb) = real_kb() else { return; };
        // These manual files contain no CAN IDs/DIDs; use the existing VAG
        // brand pack IDs (Engine 0x7E0 request / 0x7E8 response) and the
        // simulator's standard VIN DID 0xF190. P0016 is present both in the
        // Fiat manual and in the existing VAG brand pack.
        let brand = by_id("vag").expect("existing vag brand pack");
        let engine = brand.ecus[0];
        assert_eq!(engine.name, "Engine");
        assert_eq!((engine.request_id, engine.response_id), (0x7E0, 0x7E8));

        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let dtcs = client.read_dtcs(engine.request_id).unwrap();
        assert!(dtcs.iter().any(|code| code == "P0016"), "{dtcs:?}");
        assert_eq!(
            kb.fiat.lookup("P0016").map(|dtc| dtc.description.as_str()),
            Some("Timing/rpm synchronisation")
        );
        let vin = client.read_did(engine.request_id, 0xF190).unwrap();
        assert_eq!(vin, brand.vin.as_bytes());
        assert_eq!(std::str::from_utf8(&vin).unwrap(), brand.vin);

        // ddt4all synthetic single-DID smoke: same grounded VAG IDs + VIN DID.
        let simulated =
            crate::ddt4all_ecu::simulate_read_did(engine.request_id, engine.response_id, 0xF190)
                .unwrap();
        assert!(!simulated.is_empty());
    }

    // ---- Confidence tokens / provenance invariants -----------------------

    #[test]
    fn confidence_tokens_are_exact_and_vehicle_verified_is_always_false() {
        assert_eq!(Confidence::OemManual.as_str(), "oem_manual");
        assert_eq!(
            Confidence::MultiSourceConfirmed.as_str(),
            "multi_source_confirmed"
        );
        assert_eq!(Confidence::ForumReported.as_str(), "forum_reported");
        assert_eq!(
            Confidence::ImportedUnverified.as_str(),
            "imported_unverified"
        );
        for confidence in Confidence::ALL {
            assert_eq!(Confidence::parse(confidence.as_str()), Some(confidence));
            assert_eq!(confidence.to_string(), confidence.as_str());
        }
        assert_eq!(Confidence::parse("verified"), None);

        let provenance = Provenance::new("some/file.json", Confidence::OemManual);
        assert!(!provenance.vehicle_verified);
        assert_eq!(provenance.license, LICENSE_UNSPECIFIED);
        let mut mutated = provenance.clone();
        mutated.vehicle_verified = true;
        let json = json_with_provenance(&mutated, vec![("code", jstr("P0016"))]);
        assert_eq!(json.get("vehicle_verified"), Some(&Json::Bool(false)));
    }
}
