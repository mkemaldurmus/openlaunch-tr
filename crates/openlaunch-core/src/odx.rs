//! ODX-D (ASAM MCD-2 D / ISO 22901) importer skeleton.
//!
//! Parses the XML subset used by real diagnostic databases (grounded in
//! the `somersault` examples from mercedes-benz/odxtools, MIT): base
//! variant metadata, data-object properties with coded/physical types
//! and LINEAR / TEXTTABLE compu-methods, request/response parameters, and
//! diag services linking them. Byte-aligned response parameters convert
//! to [`SignalDef`], sub-byte parameters to [`BitSignalDef`];
//! RoutineControl requests are classified for the service catalog.
//!
//! A `.pdx` archive is a ZIP of ODX XML files: [`OdxDatabase::parse_dir`]
//! merges every `*.odx-d` file in an unpacked `.pdx` directory and
//! [`OdxDatabase::parse_pdx`] reads the `*.odx-d` entries of a `.pdx`
//! archive through the system `unzip` tool (no zip crate, std-only).
//!
//! Deliberately a skeleton: heuristics for SID/DID/routine-id extraction
//! (constant parameter sequences) are documented at each helper and
//! cover the common 0x22/0x31 shapes; full ODX semantics (non-linear
//! compu methods beyond LINEAR/TEXTTABLE) are future work. DTC-DOP
//! parsing covers inline/`DTC-REF` DTCs, `TROUBLE-CODE`/`DISPLAY-TROUBLE-CODE`/
//! `TEXT`/`LEVEL`/`IS-TEMPORARY` fields and `LINKED-DTC-DOPS` inheritance
//! with `NOT-INHERITED-DTC-SNREFS`.

use crate::ddt4all_ecu::ServiceAction;
use crate::signals::{BitSignalDef, Endian, SignalDef};
use crate::sim::SESSION_EXTENDED;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use crate::xml::{self, Element};
use std::collections::{BTreeMap, BTreeSet};

/// One `<DATA-OBJECT-PROP>` definition.
#[derive(Clone, Debug, PartialEq)]
pub struct OdxDataObject {
    pub id: String,
    pub short_name: String,
    /// `DIAG-CODED-TYPE/@BASE-DATA-TYPE` (e.g. "A_UINT32").
    pub base_data_type: String,
    pub bit_length: usize,
    pub signed: bool,
    /// Folded linear scale (`FACTOR/DENOMINATOR`; 1.0 for IDENTICAL).
    pub scale: f64,
    pub offset: f64,
    /// `COMPU-METHOD/CATEGORY` ("IDENTICAL", "LINEAR", "TEXTTABLE", ...).
    pub compu_category: String,
    /// TEXTTABLE entries: `(lower, upper, label)` raw ranges → text.
    pub text_table: Vec<(i64, i64, String)>,
    /// Resolved unit short name, if the DOP references a unit.
    pub unit: Option<String>,
}

impl OdxDataObject {
    /// Label for a raw value when a TEXTTABLE compu-method covers it.
    pub fn text_for(&self, raw: i64) -> Option<&str> {
        self.text_table
            .iter()
            .find(|(lo, hi, _)| raw >= *lo && raw <= *hi)
            .map(|(_, _, text)| text.as_str())
    }
}

/// One `<PARAM>` inside a request or response.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OdxParam {
    pub short_name: String,
    /// `xsi:type` (VALUE, CODED-CONST, ...).
    pub param_type: String,
    pub byte_position: usize,
    pub bit_position: usize,
    pub bit_length: Option<usize>,
    pub coded_value: Option<i64>,
    pub dop_ref: Option<String>,
}

/// One `<REQUEST>` or `<POS-RESPONSE>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OdxMessage {
    pub id: String,
    pub short_name: String,
    pub params: Vec<OdxParam>,
}

/// One `<DIAG-SERVICE>` linking a request to positive responses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OdxService {
    pub id: String,
    pub short_name: String,
    pub semantic: String,
    pub request_ref: String,
    pub response_refs: Vec<String>,
}

/// One `<BASE-VARIANT>` or `<ECU-VARIANT>` definition metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OdxVariant {
    pub id: String,
    pub short_name: String,
    /// True for `<BASE-VARIANT>`, false for `<ECU-VARIANT>`.
    pub is_base: bool,
    /// `PARENT-REF/@ID-REF` targets in order (other variants or
    /// non-variant layers such as PROTOCOL-REF, which are ignored when
    /// flattening).
    pub parents: Vec<String>,
    /// Service short names listed under `NOT-INHERITED-DIAG-COMMS`.
    pub excluded_services: Vec<String>,
    /// DOP short names listed under `NOT-INHERITED-DOPS`.
    pub excluded_dops: Vec<String>,
}

/// One `<DTC>` definition (`DTC-DOP/DTCS/DTC`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxDtc {
    pub id: String,
    pub short_name: String,
    /// Numeric `TROUBLE-CODE` (e.g. `0x0301` for P0301).
    pub trouble_code: u32,
    /// `DISPLAY-TROUBLE-CODE` when the document provides one.
    pub display_code: Option<String>,
    /// `TEXT` description (fallback `DESC`), trimmed.
    pub text: String,
    pub level: Option<i32>,
    pub is_temporary: bool,
}

impl OdxDtc {
    /// 5-character DTC code: the explicit `DISPLAY-TROUBLE-CODE` when
    /// present, otherwise the 2-byte SAE J2012 decoding of `TROUBLE-CODE`
    /// (e.g. `0x0301` → `P0301`); larger values fall back to `0xNNNNNN`.
    pub fn code(&self) -> String {
        if let Some(display) = self.display_code.as_deref() {
            if !display.is_empty() {
                return display.to_string();
            }
        }
        if let Ok(tc) = u16::try_from(self.trouble_code) {
            crate::dtc::decode_sae((tc >> 8) as u8, tc as u8)
        } else {
            format!("0x{:06X}", self.trouble_code)
        }
    }

    fn matches(&self, code_or_name: &str) -> bool {
        self.short_name.eq_ignore_ascii_case(code_or_name)
            || self.code().eq_ignore_ascii_case(code_or_name)
            || self
                .display_code
                .as_deref()
                .is_some_and(|d| d.eq_ignore_ascii_case(code_or_name))
    }
}

/// One `<DTC-DOP>` with its effective (resolved) DTC list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxDtcDop {
    pub id: String,
    pub short_name: String,
    /// Local DTCs, resolved `DTC-REF` targets, then DTCs inherited from
    /// `LINKED-DTC-DOPS` (local/short-name duplicates win first).
    pub dtcs: Vec<OdxDtc>,
}

impl OdxDtcDop {
    pub fn dtc_by_code(&self, code: &str) -> Option<&OdxDtc> {
        self.dtcs.iter().find(|d| d.matches(code))
    }

    pub fn dtc_by_short_name(&self, name: &str) -> Option<&OdxDtc> {
        self.dtcs
            .iter()
            .find(|d| d.short_name.eq_ignore_ascii_case(name))
    }
}

/// Raw per-document DTC-DOP before `DTC-REF` / linked-DOP resolution
/// (references may point at definitions in another `.odx-d` file).
#[derive(Clone, Debug, Default, PartialEq)]
struct RawDtcDop {
    id: String,
    short_name: String,
    local_dtcs: Vec<OdxDtc>,
    dtc_refs: Vec<String>,
    /// `(target DTC-DOP ID, NOT-INHERITED-DTC-SNREF short names)`.
    linked_dops: Vec<(String, Vec<String>)>,
}

/// Own (non-inherited) definitions of one variant.
#[derive(Clone, Debug, Default, PartialEq)]
struct VariantOwn {
    data_objects: Vec<OdxDataObject>,
    requests: Vec<OdxMessage>,
    responses: Vec<OdxMessage>,
    services: Vec<OdxService>,
    dtc_raw: Vec<RawDtcDop>,
}

/// Parsed ODX-D database (single diag-layer container).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OdxDatabase {
    pub ecu_name: String,
    pub data_objects: Vec<OdxDataObject>,
    pub requests: Vec<OdxMessage>,
    pub responses: Vec<OdxMessage>,
    pub services: Vec<OdxService>,
    /// CAN physical request id (`COMPARAM` `CP_CanPhysReqId`), if present.
    pub can_request_id: Option<u32>,
    /// CAN USDT response id (`COMPARAM` `CP_CanRespUSDTId`), if present.
    pub can_response_id: Option<u32>,
    /// `<DTC-DOP>` definitions with resolved inheritance (document order).
    pub dtc_dops: Vec<OdxDtcDop>,
    units: BTreeMap<String, String>,
    /// Variant metadata (base + ECU variants) in document order.
    variants: Vec<OdxVariant>,
    /// Per-variant own elements, keyed by variant ODX ID.
    variant_own: BTreeMap<String, VariantOwn>,
    /// Unresolved DTC-DOP definitions (kept so cross-file references can
    /// resolve once all `.odx-d` files are merged).
    dtc_raw: Vec<RawDtcDop>,
}

fn child_text(el: &Element, name: &str) -> String {
    el.child(name)
        .map(|c| c.text_trimmed().to_string())
        .unwrap_or_default()
}

fn parse_f64(raw: &str) -> Option<f64> {
    raw.trim().replace(',', ".").parse::<f64>().ok()
}

fn parse_usize(raw: &str) -> Option<usize> {
    raw.trim().parse::<usize>().ok()
}

fn parse_i64(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<i64>().ok()
    }
}

/// ODX limits may be written as integers or floats ("0.0"); accept both.
fn parse_limit_i64(raw: &str) -> Option<i64> {
    parse_i64(raw).or_else(|| parse_f64(raw).map(|v| v as i64))
}

/// `COMPARAM` numeric value: direct `<PHYSICAL-DEFAULT-VALUE>` or `<VALUE>`
/// holding a hex (`0x...`) or decimal integer.
fn parse_comparam_u32(comparam: &Element) -> Option<u32> {
    let parse_value = |el: &Element| -> Option<u32> {
        let text = el.text_trimmed();
        let raw = if text.is_empty() {
            el.child("VALUE")?.text_trimmed()
        } else {
            text
        };
        u32::try_from(parse_i64(raw)?).ok()
    };
    comparam
        .child("PHYSICAL-DEFAULT-VALUE")
        .and_then(parse_value)
        .or_else(|| comparam.child("VALUE").and_then(parse_value))
}

fn base_type_bits(base: &str) -> usize {
    match base {
        "A_UINT8" | "A_INT8" => 8,
        "A_UINT16" | "A_INT16" => 16,
        "A_UINT32" | "A_INT32" | "A_FLOAT32" => 32,
        "A_UINT64" | "A_INT64" | "A_FLOAT64" => 64,
        "A_BOOLEAN" => 1,
        _ => 0,
    }
}

fn parse_data_object(el: &Element, units: &BTreeMap<String, String>) -> OdxDataObject {
    let coded = el.child("DIAG-CODED-TYPE");
    let base_data_type = coded
        .and_then(|c| c.attr("BASE-DATA-TYPE"))
        .unwrap_or("")
        .to_string();
    let bit_length = coded
        .and_then(|c| c.child("BIT-LENGTH"))
        .and_then(|b| parse_usize(b.text_trimmed()))
        .filter(|n| *n > 0)
        .unwrap_or_else(|| base_type_bits(&base_data_type));
    let signed = base_data_type.starts_with("A_INT");
    let mut compu_category = String::new();
    let mut text_table: Vec<(i64, i64, String)> = Vec::new();
    let (scale, offset) = match el.child("COMPU-METHOD") {
        Some(method) => {
            let category = child_text(method, "CATEGORY");
            compu_category = category.clone();
            if category == "LINEAR" {
                let scale_el = method.find_descendant("COMPU-SCALE");
                let factor = scale_el
                    .and_then(|s| s.child("FACTOR"))
                    .and_then(|f| parse_f64(f.text_trimmed()))
                    .unwrap_or(1.0);
                let denominator = scale_el
                    .and_then(|s| s.child("DENOMINATOR"))
                    .and_then(|d| parse_f64(d.text_trimmed()))
                    .unwrap_or(1.0);
                let offset = scale_el
                    .and_then(|s| s.child("OFFSET"))
                    .and_then(|o| parse_f64(o.text_trimmed()))
                    .unwrap_or(0.0);
                let scale = if denominator != 0.0 {
                    factor / denominator
                } else {
                    factor
                };
                (scale, offset)
            } else if category == "TEXTTABLE" {
                // Each COMPU-SCALE maps a raw range to a text label
                // (COMPU-CONST/VT, or V in older exports).
                for scale_el in method.find_all("COMPU-SCALE") {
                    let lower = scale_el
                        .child("LOWER-LIMIT")
                        .and_then(|v| parse_limit_i64(v.text_trimmed()))
                        .or_else(|| {
                            scale_el
                                .child("CODED-VALUE")
                                .and_then(|v| parse_limit_i64(v.text_trimmed()))
                        });
                    let upper = scale_el
                        .child("UPPER-LIMIT")
                        .and_then(|v| parse_limit_i64(v.text_trimmed()))
                        .or(lower);
                    let label = scale_el
                        .find_descendant("COMPU-CONST")
                        .and_then(|c| c.child("VT").or_else(|| c.child("V")))
                        .map(|t| t.text_trimmed().to_string());
                    if let (Some(lo), Some(hi), Some(text)) = (lower, upper, label) {
                        text_table.push((lo, hi, text));
                    }
                }
                (1.0, 0.0)
            } else {
                (1.0, 0.0)
            }
        }
        None => (1.0, 0.0),
    };
    let unit = el
        .child("UNIT-REF")
        .and_then(|u| u.attr("ID-REF"))
        .and_then(|id| units.get(id))
        .cloned();
    OdxDataObject {
        id: el.attr("ID").unwrap_or("").to_string(),
        short_name: child_text(el, "SHORT-NAME"),
        base_data_type,
        bit_length,
        signed,
        scale,
        offset,
        compu_category,
        text_table,
        unit,
    }
}

fn parse_param(el: &Element) -> OdxParam {
    OdxParam {
        short_name: child_text(el, "SHORT-NAME"),
        param_type: el.attr("xsi:type").unwrap_or("").to_string(),
        byte_position: el
            .child("BYTE-POSITION")
            .and_then(|b| parse_usize(b.text_trimmed()))
            .unwrap_or(0),
        bit_position: el
            .child("BIT-POSITION")
            .and_then(|b| parse_usize(b.text_trimmed()))
            .unwrap_or(0),
        bit_length: el
            .child("BIT-LENGTH")
            .and_then(|b| parse_usize(b.text_trimmed()))
            .or_else(|| {
                el.child("DIAG-CODED-TYPE")
                    .and_then(|c| c.child("BIT-LENGTH"))
                    .and_then(|b| parse_usize(b.text_trimmed()))
            }),
        coded_value: el
            .child("CODED-VALUE")
            .and_then(|c| parse_i64(c.text_trimmed())),
        dop_ref: el
            .child("DOP-REF")
            .and_then(|d| d.attr("ID-REF"))
            .map(|s| s.to_string()),
    }
}

fn parse_message(el: &Element) -> OdxMessage {
    OdxMessage {
        id: el.attr("ID").unwrap_or("").to_string(),
        short_name: child_text(el, "SHORT-NAME"),
        params: el
            .child("PARAMS")
            .map(|p| p.children_named("PARAM").map(parse_param).collect())
            .unwrap_or_default(),
    }
}

fn parse_service(el: &Element) -> OdxService {
    OdxService {
        id: el.attr("ID").unwrap_or("").to_string(),
        short_name: child_text(el, "SHORT-NAME"),
        semantic: el.attr("SEMANTIC").unwrap_or("").to_string(),
        request_ref: el
            .child("REQUEST-REF")
            .and_then(|r| r.attr("ID-REF"))
            .unwrap_or("")
            .to_string(),
        response_refs: el
            .find_all("POS-RESPONSE-REF")
            .iter()
            .filter_map(|r| r.attr("ID-REF").map(|s| s.to_string()))
            .collect(),
    }
}

fn parse_odx_u32(raw: &str) -> Option<u32> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u32>().ok()
    }
}

fn parse_dtc(el: &Element) -> Option<OdxDtc> {
    let trouble_code = el
        .child("TROUBLE-CODE")
        .and_then(|c| parse_odx_u32(c.text_trimmed()))?;
    let display_code = el
        .child("DISPLAY-TROUBLE-CODE")
        .map(|d| d.text_trimmed().to_string())
        .filter(|s| !s.is_empty());
    let mut text = child_text(el, "TEXT");
    if text.is_empty() {
        text = child_text(el, "DESC");
    }
    let level = el
        .child("LEVEL")
        .and_then(|c| c.text_trimmed().parse::<i32>().ok());
    let truthy = |v: &str| v.eq_ignore_ascii_case("true") || v == "1";
    let is_temporary = el
        .attr("IS-TEMPORARY")
        .map(truthy)
        .or_else(|| el.child("IS-TEMPORARY").map(|c| truthy(c.text_trimmed())))
        .unwrap_or(false);
    Some(OdxDtc {
        id: el.attr("ID").unwrap_or("").to_string(),
        short_name: child_text(el, "SHORT-NAME"),
        trouble_code,
        display_code,
        text,
        level,
        is_temporary,
    })
}

fn parse_raw_dtc_dop(el: &Element) -> RawDtcDop {
    let mut local_dtcs = Vec::new();
    let mut dtc_refs = Vec::new();
    if let Some(dtcs) = el.child("DTCS") {
        for child in &dtcs.children {
            match child.name.as_str() {
                "DTC" => {
                    if let Some(dtc) = parse_dtc(child) {
                        local_dtcs.push(dtc);
                    }
                }
                "DTC-REF" => {
                    if let Some(id) = child.attr("ID-REF") {
                        dtc_refs.push(id.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    let mut linked_dops = Vec::new();
    if let Some(links) = el.child("LINKED-DTC-DOPS") {
        for linked in links.children_named("LINKED-DTC-DOP") {
            let Some(target) = linked
                .child("DTC-DOP-REF")
                .and_then(|r| r.attr("ID-REF"))
            else {
                continue;
            };
            let not_inherited: Vec<String> = linked
                .find_all("NOT-INHERITED-DTC-SNREF")
                .iter()
                .filter_map(|s| s.attr("SHORT-NAME").map(|n| n.to_string()))
                .collect();
            linked_dops.push((target.to_string(), not_inherited));
        }
    }
    RawDtcDop {
        id: el.attr("ID").unwrap_or("").to_string(),
        short_name: child_text(el, "SHORT-NAME"),
        local_dtcs,
        dtc_refs,
        linked_dops,
    }
}

/// Resolve `DTC-REF` targets and `LINKED-DTC-DOPS` inheritance into
/// effective DTC lists. Local DTCs come first; a short name already
/// present wins over `DTC-REF`/inherited entries; names listed under
/// `NOT-INHERITED-DTC-SNREFS` are skipped; linked-DOP cycles error.
fn resolve_dtc_raws(raws: &[RawDtcDop]) -> Result<Vec<OdxDtcDop>> {
    fn resolve_one<'a>(
        idx: usize,
        raws: &'a [RawDtcDop],
        index: &BTreeMap<&'a str, usize>,
        all_dtcs: &BTreeMap<&'a str, &'a OdxDtc>,
        done: &mut [Option<Vec<OdxDtc>>],
        visiting: &mut Vec<usize>,
    ) -> Result<Vec<OdxDtc>> {
        if let Some(cached) = &done[idx] {
            return Ok(cached.clone());
        }
        if visiting.contains(&idx) {
            return Err(Error::Protocol(format!(
                "cyclic ODX DTC-DOP inheritance involving '{}'",
                raws[idx].id
            )));
        }
        visiting.push(idx);
        let raw = &raws[idx];
        let mut effective: Vec<OdxDtc> = raw.local_dtcs.clone();
        let mut seen: BTreeSet<String> =
            effective.iter().map(|d| d.short_name.clone()).collect();
        for r in &raw.dtc_refs {
            if let Some(dtc) = all_dtcs.get(r.as_str()) {
                if seen.insert(dtc.short_name.clone()) {
                    effective.push((*dtc).clone());
                }
            }
        }
        for (target, not_inherited) in &raw.linked_dops {
            let Some(&target_idx) = index.get(target.as_str()) else {
                continue;
            };
            let inherited = resolve_one(target_idx, raws, index, all_dtcs, done, visiting)?;
            for dtc in inherited {
                if not_inherited
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(&dtc.short_name))
                {
                    continue;
                }
                if seen.insert(dtc.short_name.clone()) {
                    effective.push(dtc);
                }
            }
        }
        visiting.pop();
        done[idx] = Some(effective.clone());
        Ok(effective)
    }

    let index: BTreeMap<&str, usize> = raws
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.id.is_empty())
        .map(|(i, r)| (r.id.as_str(), i))
        .collect();
    let mut all_dtcs: BTreeMap<&str, &OdxDtc> = BTreeMap::new();
    for raw in raws {
        for dtc in &raw.local_dtcs {
            if !dtc.id.is_empty() {
                all_dtcs.entry(dtc.id.as_str()).or_insert(dtc);
            }
        }
    }
    let mut done: Vec<Option<Vec<OdxDtc>>> = vec![None; raws.len()];
    for i in 0..raws.len() {
        let mut visiting = Vec::new();
        resolve_one(i, raws, &index, &all_dtcs, &mut done, &mut visiting)?;
    }
    Ok(raws
        .iter()
        .enumerate()
        .map(|(i, raw)| OdxDtcDop {
            id: raw.id.clone(),
            short_name: raw.short_name.clone(),
            dtcs: done[i].clone().unwrap_or_default(),
        })
        .collect())
}

/// Merge one variant's own items into a flattened accumulator (entries
/// are `(depth, order, id, short_name, item)`). `excluded` short names
/// drop inherited entries; same-ID entries are replaced by the child.
fn merge_items<T: Clone>(
    acc: &mut Vec<(usize, usize, String, String, T)>,
    own: &[T],
    depth: usize,
    order: &mut usize,
    excluded: &[String],
    keys: impl Fn(&T) -> (String, String),
) {
    if !excluded.is_empty() {
        acc.retain(|(_, _, _, short_name, _)| {
            !excluded
                .iter()
                .any(|e| short_name.eq_ignore_ascii_case(e))
        });
    }
    for item in own {
        let (id, short_name) = keys(item);
        acc.retain(|(_, _, existing_id, _, _)| *existing_id != id);
        acc.push((depth, *order, id, short_name, item.clone()));
        *order += 1;
    }
}

/// Most-derived (highest depth) entries first; document order within a
/// depth is preserved.
fn finish_items<T>(mut acc: Vec<(usize, usize, String, String, T)>) -> Vec<T> {
    acc.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    acc.into_iter().map(|(_, _, _, _, item)| item).collect()
}

impl OdxDatabase {
    /// Parse one ODX XML document (`.odx-d` content, not a `.pdx` zip).
    pub fn parse(input: &str) -> Result<Self> {
        let mut db = OdxDatabase::default();
        db.parse_into(input)?;
        Ok(db)
    }

    /// Parse one ODX XML document and merge its definitions into this
    /// database (units, data objects, requests, responses, services;
    /// `ecu_name` keeps the first non-empty base-variant name).
    pub fn parse_into(&mut self, input: &str) -> Result<()> {
        let root = xml::parse(input)?;
        for unit in root.find_all("UNIT") {
            if let Some(id) = unit.attr("ID") {
                self.units
                    .entry(id.to_string())
                    .or_insert_with(|| child_text(unit, "SHORT-NAME"));
            }
        }
        let ecu_name = root
            .find_descendant("BASE-VARIANT")
            .map(|b| child_text(b, "SHORT-NAME"))
            .unwrap_or_default();
        if self.ecu_name.is_empty() && !ecu_name.is_empty() {
            self.ecu_name = ecu_name;
        }
        let comparam_id = |name: &str| -> Option<u32> {
            root.find_all("COMPARAM")
                .into_iter()
                .find(|comparam| child_text(comparam, "SHORT-NAME").trim() == name)
                .and_then(parse_comparam_u32)
        };
        if self.can_request_id.is_none() {
            self.can_request_id = comparam_id("CP_CanPhysReqId");
        }
        if self.can_response_id.is_none() {
            self.can_response_id = comparam_id("CP_CanRespUSDTId");
        }
        let units = self.units.clone();
        let data_objects: Vec<OdxDataObject> = root
            .find_all("DATA-OBJECT-PROP")
            .iter()
            .map(|el| parse_data_object(el, &units))
            .collect();
        self.data_objects.extend(data_objects);
        for el in root.find_all("REQUEST") {
            self.requests.push(parse_message(el));
        }
        for el in root.find_all("POS-RESPONSE") {
            self.responses.push(parse_message(el));
        }
        for el in root.find_all("DIAG-SERVICE") {
            self.services.push(parse_service(el));
        }
        for el in root.find_all("DTC-DOP") {
            let raw = parse_raw_dtc_dop(el);
            if raw.id.is_empty() {
                continue;
            }
            if let Some(pos) = self.dtc_raw.iter().position(|r| r.id == raw.id) {
                self.dtc_raw[pos] = raw;
            } else {
                self.dtc_raw.push(raw);
            }
        }
        // Re-resolve after every file so cross-file DTC-REF/linked-DOP
        // references settle once all parts are merged.
        self.dtc_dops = resolve_dtc_raws(&self.dtc_raw)?;
        // Variant metadata and per-variant own definitions (base variants
        // first, then ECU variants that may inherit from them).
        for el in root.find_all("BASE-VARIANT") {
            self.parse_variant_into(el, true, &units);
        }
        for el in root.find_all("ECU-VARIANT") {
            self.parse_variant_into(el, false, &units);
        }
        Ok(())
    }

    fn parse_variant_into(
        &mut self,
        el: &Element,
        is_base: bool,
        units: &BTreeMap<String, String>,
    ) {
        let id = el.attr("ID").unwrap_or("").to_string();
        if id.is_empty() {
            return;
        }
        let short_name = child_text(el, "SHORT-NAME");
        let mut parents = Vec::new();
        let mut excluded_services = Vec::new();
        let mut excluded_dops = Vec::new();
        if let Some(refs) = el.child("PARENT-REFS") {
            for pref in refs.find_all("PARENT-REF") {
                if let Some(parent) = pref.attr("ID-REF") {
                    parents.push(parent.to_string());
                }
                for sn in pref.find_all("DIAG-COMM-SNREF") {
                    if let Some(name) = sn.attr("SHORT-NAME") {
                        excluded_services.push(name.to_string());
                    }
                }
                for sn in pref.find_all("DOP-BASE-SNREF") {
                    if let Some(name) = sn.attr("SHORT-NAME") {
                        excluded_dops.push(name.to_string());
                    }
                }
            }
        }
        let own = VariantOwn {
            data_objects: el
                .find_all("DATA-OBJECT-PROP")
                .iter()
                .map(|e| parse_data_object(e, units))
                .collect(),
            requests: el
                .find_all("REQUEST")
                .iter()
                .map(|e| parse_message(e))
                .collect(),
            responses: el
                .find_all("POS-RESPONSE")
                .iter()
                .map(|e| parse_message(e))
                .collect(),
            services: el
                .find_all("DIAG-SERVICE")
                .iter()
                .map(|e| parse_service(e))
                .collect(),
            dtc_raw: el
                .find_all("DTC-DOP")
                .iter()
                .map(|e| parse_raw_dtc_dop(e))
                .collect(),
        };
        self.variants.retain(|v| v.id != id);
        self.variants.push(OdxVariant {
            id: id.clone(),
            short_name,
            is_base,
            parents,
            excluded_services,
            excluded_dops,
        });
        self.variant_own.insert(id, own);
    }

    /// Declared variants (base variants first, then ECU variants).
    pub fn variants(&self) -> &[OdxVariant] {
        &self.variants
    }

    /// Find a variant by ODX ID or (case-insensitive) short name.
    pub fn variant_by_name(&self, name_or_id: &str) -> Option<&OdxVariant> {
        self.variants
            .iter()
            .find(|v| v.id == name_or_id)
            .or_else(|| {
                self.variants
                    .iter()
                    .find(|v| v.short_name.eq_ignore_ascii_case(name_or_id))
            })
    }

    fn collect_variant_chain<'a>(
        &'a self,
        id: &str,
        visiting: &mut Vec<String>,
        chain: &mut Vec<&'a OdxVariant>,
    ) -> Result<()> {
        let Some(variant) = self.variants.iter().find(|v| v.id == id) else {
            // PARENT-REFS may point at non-variant layers (e.g.
            // PROTOCOL-REF): unresolved references are ignored.
            return Ok(());
        };
        if chain.iter().any(|v| v.id == id) {
            return Ok(()); // already merged via another path
        }
        if visiting.iter().any(|v| v == id) {
            return Err(Error::Protocol(format!(
                "cyclic ODX variant inheritance involving '{id}'"
            )));
        }
        visiting.push(id.to_string());
        for parent in &variant.parents {
            self.collect_variant_chain(parent, visiting, chain)?;
        }
        visiting.pop();
        chain.push(variant);
        Ok(())
    }

    /// Effective database for one variant (ID or short name): ancestors
    /// are merged parent-first, a variant's own items override inherited
    /// ones by ODX ID, `NOT-INHERITED-*` short names on a variant drop
    /// matching inherited items, and on a short-name collision (different
    /// IDs) the most-derived item is listed first. Unresolved parent refs
    /// (e.g. PROTOCOL-REF) are ignored; cycles are an error.
    pub fn flatten_variant(&self, name_or_id: &str) -> Result<OdxDatabase> {
        let target = self
            .variant_by_name(name_or_id)
            .ok_or_else(|| Error::Protocol(format!("unknown ODX variant '{name_or_id}'")))?;
        let mut chain: Vec<&OdxVariant> = Vec::new();
        let mut visiting: Vec<String> = Vec::new();
        self.collect_variant_chain(&target.id, &mut visiting, &mut chain)?;

        let empty = VariantOwn::default();
        let mut dops: Vec<(usize, usize, String, String, OdxDataObject)> = Vec::new();
        let mut requests: Vec<(usize, usize, String, String, OdxMessage)> = Vec::new();
        let mut responses: Vec<(usize, usize, String, String, OdxMessage)> = Vec::new();
        let mut services: Vec<(usize, usize, String, String, OdxService)> = Vec::new();
        let mut dtc_raws: Vec<(usize, usize, String, String, RawDtcDop)> = Vec::new();
        let mut order = 0usize;
        for (depth, variant) in chain.iter().enumerate() {
            let own = self.variant_own.get(&variant.id).unwrap_or(&empty);
            merge_items(
                &mut dops,
                &own.data_objects,
                depth,
                &mut order,
                &variant.excluded_dops,
                |d| (d.id.clone(), d.short_name.clone()),
            );
            merge_items(
                &mut requests,
                &own.requests,
                depth,
                &mut order,
                &[],
                |m| (m.id.clone(), m.short_name.clone()),
            );
            merge_items(
                &mut responses,
                &own.responses,
                depth,
                &mut order,
                &[],
                |m| (m.id.clone(), m.short_name.clone()),
            );
            merge_items(
                &mut services,
                &own.services,
                depth,
                &mut order,
                &variant.excluded_services,
                |s| (s.id.clone(), s.short_name.clone()),
            );
            merge_items(
                &mut dtc_raws,
                &own.dtc_raw,
                depth,
                &mut order,
                &variant.excluded_dops,
                |d| (d.id.clone(), d.short_name.clone()),
            );
        }
        let raw_dtc_dops: Vec<RawDtcDop> = finish_items(dtc_raws);
        let dtc_dops = resolve_dtc_raws(&raw_dtc_dops)?;
        Ok(OdxDatabase {
            ecu_name: target.short_name.clone(),
            data_objects: finish_items(dops),
            requests: finish_items(requests),
            responses: finish_items(responses),
            services: finish_items(services),
            can_request_id: self.can_request_id,
            can_response_id: self.can_response_id,
            dtc_dops,
            units: self.units.clone(),
            variants: Vec::new(),
            variant_own: BTreeMap::new(),
            dtc_raw: Vec::new(),
        })
    }

    /// Parse every `*.odx-d` file in an unpacked `.pdx` directory and
    /// merge them into one database (cross-file references resolve).
    pub fn parse_dir(dir: &str) -> Result<Self> {
        let entries =
            std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?;
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?;
            let path = entry.path();
            let is_odx_d = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase().ends_with(".odx-d"))
                .unwrap_or(false);
            if is_odx_d && path.is_file() {
                files.push(path);
            }
        }
        files.sort();
        if files.is_empty() {
            return Err(Error::Protocol(format!(
                "no .odx-d files in directory {dir}"
            )));
        }
        let mut db = OdxDatabase::default();
        for path in files {
            let input = std::fs::read_to_string(&path)
                .map_err(|e| Error::Io(format!("read {}: {e}", path.display())))?;
            db.parse_into(&input)
                .map_err(|e| Error::Protocol(format!("{}: {e}", path.display())))?;
        }
        Ok(db)
    }

    /// Parse the `*.odx-d` entries of a `.pdx` archive through the system
    /// `unzip` tool (no zip crate; std-only). Requires `unzip` on PATH.
    pub fn parse_pdx(path: &str) -> Result<Self> {
        use std::process::Command;
        let list = Command::new("unzip")
            .args(["-Z1", path])
            .output()
            .map_err(|e| {
                Error::Io(format!(
                    "unzip -Z1 {path}: {e} (system unzip is required for .pdx archives)"
                ))
            })?;
        if !list.status.success() {
            return Err(Error::Protocol(format!(
                ".pdx listing failed for {path}: {}",
                String::from_utf8_lossy(&list.stderr).trim()
            )));
        }
        let mut entries: Vec<String> = String::from_utf8_lossy(&list.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| l.to_ascii_lowercase().ends_with(".odx-d"))
            .collect();
        entries.sort();
        if entries.is_empty() {
            return Err(Error::Protocol(format!(
                "no .odx-d entries in .pdx archive {path}"
            )));
        }
        let mut db = OdxDatabase::default();
        for entry in entries {
            let out = Command::new("unzip")
                .args(["-p", path, &entry])
                .output()
                .map_err(|e| Error::Io(format!("unzip -p {path} {entry}: {e}")))?;
            if !out.status.success() {
                return Err(Error::Protocol(format!(
                    "unzip -p {path} {entry} failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )));
            }
            let text = String::from_utf8_lossy(&out.stdout);
            db.parse_into(&text)
                .map_err(|e| Error::Protocol(format!("{entry}: {e}")))?;
        }
        Ok(db)
    }

    pub fn data_object(&self, id: &str) -> Option<&OdxDataObject> {
        self.data_objects.iter().find(|d| d.id == id)
    }

    pub fn request_by_id(&self, id: &str) -> Option<&OdxMessage> {
        self.requests.iter().find(|r| r.id == id)
    }

    pub fn response_by_id(&self, id: &str) -> Option<&OdxMessage> {
        self.responses.iter().find(|r| r.id == id)
    }

    /// Find a DTC-DOP by ODX ID or (case-insensitive) short name.
    pub fn dtc_dop(&self, name_or_id: &str) -> Option<&OdxDtcDop> {
        self.dtc_dops
            .iter()
            .find(|d| d.id == name_or_id)
            .or_else(|| {
                self.dtc_dops
                    .iter()
                    .find(|d| d.short_name.eq_ignore_ascii_case(name_or_id))
            })
    }

    /// First DTC matching a 5-character code (or DTC short name) across
    /// all DTC-DOPs in order.
    pub fn dtc_by_code(&self, code: &str) -> Option<&OdxDtc> {
        self.dtc_dops.iter().find_map(|dop| dop.dtc_by_code(code))
    }

    /// Service id byte from the request's constant at byte position 0.
    pub fn service_id(&self, request: &OdxMessage) -> Option<u8> {
        const_values(request)
            .first()
            .and_then(|(_, v)| u8::try_from(*v).ok())
    }

    /// DID of a 0x22 read request: constant bytes at positions 1..3.
    pub fn did_of(&self, request: &OdxMessage) -> Option<u16> {
        if self.service_id(request) != Some(0x22) {
            return None;
        }
        let consts = const_values(request);
        let hi = consts.iter().find(|(pos, _)| *pos == 1).map(|(_, v)| *v)?;
        let lo = consts.iter().find(|(pos, _)| *pos == 2).map(|(_, v)| *v)?;
        Some(((hi as u16) << 8) | (lo as u16 & 0xFF))
    }

    /// Convert a service's first positive response into live signals
    /// (byte-aligned and bit-field sets). The data area starts after
    /// the response header (SID + DID echo parameters); parameters
    /// before the first DOP-referencing parameter are header bytes.
    pub fn service_signals(
        &self,
        service: &OdxService,
    ) -> (Vec<SignalDef<'_>>, Vec<BitSignalDef<'_>>) {
        let Some(request) = self.request_by_id(&service.request_ref) else {
            return (Vec::new(), Vec::new());
        };
        let Some(did) = self.did_of(request) else {
            return (Vec::new(), Vec::new());
        };
        let Some(response_id) = service.response_refs.first() else {
            return (Vec::new(), Vec::new());
        };
        let Some(response) = self.response_by_id(response_id) else {
            return (Vec::new(), Vec::new());
        };
        let header_len = response
            .params
            .iter()
            .filter(|p| p.dop_ref.is_some())
            .map(|p| p.byte_position)
            .min()
            .unwrap_or(0);
        let mut byte_defs = Vec::new();
        let mut bit_defs = Vec::new();
        for param in &response.params {
            let Some(dop_id) = &param.dop_ref else {
                continue;
            };
            let Some(dop) = self.data_object(dop_id) else {
                continue;
            };
            if dop.base_data_type.contains("FLOAT")
                || dop.base_data_type.contains("ASCII")
                || dop.bit_length == 0
            {
                continue;
            }
            let total_bits = param.bit_length.unwrap_or(dop.bit_length);
            if total_bits == 0 || total_bits > 64 {
                continue;
            }
            let abs_bit = param.byte_position * 8 + param.bit_position;
            if abs_bit < header_len * 8 {
                continue;
            }
            let data_bit = abs_bit - header_len * 8;
            let name = if param.short_name.is_empty() {
                dop.short_name.as_str()
            } else {
                param.short_name.as_str()
            };
            let unit = dop.unit.as_deref().unwrap_or("");
            if data_bit % 8 == 0 && total_bits % 8 == 0 {
                byte_defs.push(SignalDef {
                    did,
                    name,
                    unit,
                    byte_offset: data_bit / 8,
                    byte_length: total_bits / 8,
                    signed: dop.signed,
                    endian: Endian::Big,
                    scale: dop.scale,
                    offset: dop.offset,
                });
            } else {
                bit_defs.push(BitSignalDef {
                    did,
                    name,
                    unit,
                    bit_offset: data_bit,
                    bit_length: total_bits,
                    signed: dop.signed,
                    endian: Endian::Big,
                    scale: dop.scale,
                    offset: dop.offset,
                });
            }
        }
        (byte_defs, bit_defs)
    }

    /// Services that are RoutineControl-shaped (SID 0x31) with their
    /// routine id from the request constant parameters at bytes 2..4.
    pub fn routine_services(&self) -> Vec<(&OdxService, Option<u16>)> {
        self.services
            .iter()
            .filter_map(|service| {
                let request = self.request_by_id(&service.request_ref)?;
                if self.service_id(request) != Some(0x31) {
                    return None;
                }
                let consts = const_values(request);
                let hi = consts.iter().find(|(pos, _)| *pos == 2).map(|(_, v)| *v);
                let lo = consts.iter().find(|(pos, _)| *pos == 3).map(|(_, v)| *v);
                let rid = match (hi, lo) {
                    (Some(h), Some(l)) => Some(((h as u16) << 8) | (l as u16 & 0xFF)),
                    (Some(h), None) => Some(h as u16),
                    _ => None,
                };
                Some((service, rid))
            })
            .collect()
    }

    /// Build the on-wire request payload: constant parameters written
    /// big-endian at their byte positions, value parameters zero-filled
    /// (v1 takes no user input values).
    pub fn build_request_payload(&self, request: &OdxMessage) -> Vec<u8> {
        let mut size = 0usize;
        for p in &request.params {
            let bits = p.bit_length.unwrap_or(8);
            size = size.max(p.byte_position + bits.div_ceil(8).max(1));
        }
        let mut buf = vec![0u8; size];
        for p in &request.params {
            if let Some(value) = p.coded_value {
                let nbytes = p.bit_length.unwrap_or(8).div_ceil(8).max(1);
                let raw = value as u64;
                for i in 0..nbytes {
                    let shift = 8 * (nbytes - 1 - i);
                    let pos = p.byte_position + i;
                    if pos < buf.len() {
                        buf[pos] = ((raw >> shift) & 0xFF) as u8;
                    }
                }
            }
        }
        buf
    }

    fn response_header_len(&self, service: &OdxService) -> usize {
        let Some(resp_id) = service.response_refs.first() else {
            return 0;
        };
        let Some(resp) = self.response_by_id(resp_id) else {
            return 0;
        };
        resp.params
            .iter()
            .filter(|p| p.dop_ref.is_some())
            .map(|p| p.byte_position)
            .min()
            .unwrap_or(0)
    }

    /// Decode a service's positive response payload (full bytes including
    /// the echoed header) into readings. Parameters whose DOP has a
    /// TEXTTABLE compu-method get the mapped label as `text` and an empty
    /// unit; LINEAR/IDENTICAL parameters keep numeric text + unit.
    pub fn decode_service_response(
        &self,
        service: &OdxService,
        response: &[u8],
    ) -> Vec<OdxReading> {
        let Some(request) = self.request_by_id(&service.request_ref) else {
            return Vec::new();
        };
        let did = self.did_of(request).unwrap_or(0);
        let header_len = self.response_header_len(service);
        if response.len() <= header_len {
            return Vec::new();
        }
        let Some(resp_id) = service.response_refs.first() else {
            return Vec::new();
        };
        let Some(resp) = self.response_by_id(resp_id) else {
            return Vec::new();
        };
        let data = &response[header_len..];
        let mut readings = Vec::new();
        for param in &resp.params {
            let Some(dop_id) = &param.dop_ref else {
                continue;
            };
            let Some(dop) = self.data_object(dop_id) else {
                continue;
            };
            if dop.base_data_type.contains("FLOAT")
                || dop.base_data_type.contains("ASCII")
                || dop.bit_length == 0
            {
                continue;
            }
            let total_bits = param.bit_length.unwrap_or(dop.bit_length);
            if total_bits == 0 || total_bits > 64 {
                continue;
            }
            let abs_bit = param.byte_position * 8 + param.bit_position;
            if abs_bit < header_len * 8 {
                continue;
            }
            let data_bit = abs_bit - header_len * 8;
            // Truncation rule: a parameter that does not fully fit in the
            // received record stops decoding (truncated ECUs may omit
            // trailing parameters); the prefix decoded so far is kept.
            if data_bit + total_bits > data.len() * 8 {
                break;
            }
            let name = if param.short_name.is_empty() {
                dop.short_name.clone()
            } else {
                param.short_name.clone()
            };
            let unit = dop.unit.clone().unwrap_or_default();
            let decoded: Option<(i64, f64, String)> =
                if data_bit.is_multiple_of(8) && total_bits % 8 == 0 {
                    let def = SignalDef {
                        did,
                        name: &name,
                        unit: &unit,
                        byte_offset: data_bit / 8,
                        byte_length: total_bits / 8,
                        signed: dop.signed,
                        endian: Endian::Big,
                        scale: dop.scale,
                        offset: dop.offset,
                    };
                    crate::signals::decode_signal(&def, data)
                        .ok()
                        .map(|r| (r.raw_value, r.value, r.text))
                } else {
                    let def = BitSignalDef {
                        did,
                        name: &name,
                        unit: &unit,
                        bit_offset: data_bit,
                        bit_length: total_bits,
                        signed: dop.signed,
                        endian: Endian::Big,
                        scale: dop.scale,
                        offset: dop.offset,
                    };
                    crate::signals::decode_bit_signal(&def, data)
                        .ok()
                        .map(|r| (r.raw_value, r.value, r.text))
                };
            let Some((raw_value, value, text)) = decoded else {
                continue;
            };
            let (text, unit) = match dop.text_for(raw_value) {
                Some(label) => (label.to_string(), String::new()),
                None => (text, unit),
            };
            readings.push(OdxReading {
                did,
                name,
                value: if value.is_finite() { Some(value) } else { None },
                unit,
                text,
                raw_value,
            });
        }
        readings
    }

    /// Execute a service end-to-end through the guided flow: in
    /// simulation mode the extended session + SecurityAccess (client
    /// deriver, see `UdsClient::security_access_auto`) run first, then
    /// the built payload is sent (RoutineControl subfunction rewritten
    /// for start/stop/results actions) and the response is decoded
    /// against the service's convertible signals.
    pub fn run_service<T: Transport>(
        &self,
        client: &mut UdsClient<T>,
        service: &OdxService,
        request_id: u32,
        action: ServiceAction,
    ) -> Result<OdxRun> {
        let request = self.request_by_id(&service.request_ref).ok_or_else(|| {
            Error::Protocol(format!(
                "service '{}' references unknown request '{}'",
                service.short_name, service.request_ref
            ))
        })?;
        if matches!(client.mode(), SafetyMode::Simulation | SafetyMode::RealWrite) {
            client.diagnostic_session_control(request_id, SESSION_EXTENDED)?;
            client.security_access_auto(request_id, 0x01)?;
        }
        let mut payload = self.build_request_payload(request);
        if payload.is_empty() {
            return Err(Error::Protocol(format!(
                "request '{}' has no parameters",
                request.short_name
            )));
        }
        let sub = match action {
            ServiceAction::Template => None,
            ServiceAction::Start => Some(0x01),
            ServiceAction::Stop => Some(0x02),
            ServiceAction::Results => Some(0x03),
        };
        if let Some(sub) = sub {
            if payload[0] == 0x31 && payload.len() > 1 {
                payload[1] = sub;
            }
        }
        let (_, response) = client.request_with_id(request_id, &payload)?;
        let status = if response.len() >= 5 && response[0] == 0x71 {
            response[4]
        } else {
            0
        };
        let routine_id = self
            .routine_services()
            .iter()
            .find(|(s, _)| s.id == service.id)
            .and_then(|(_, rid)| *rid);
        let readings = self.decode_service_response(service, &response);
        Ok(OdxRun {
            service_name: service.short_name.clone(),
            routine_id,
            action,
            response,
            status,
            readings,
        })
    }
}

/// One `<INFO-COMPONENT>` inside an ODX `VEHICLE-INFO-SPEC`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxInfoComponent {
    pub id: String,
    /// `xsi:type` (OEM, VEHICLE-MODEL, MODEL-YEAR, ...).
    pub component_type: String,
    pub short_name: String,
    pub long_name: String,
}

/// One `<VEHICLE-CONNECTOR-PIN>` (diagnostic connector pin assignment).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxVehiclePin {
    pub id: String,
    /// `TYPE` attribute (e.g. `HI`, `LOW`).
    pub pin_type: String,
    pub short_name: String,
    pub long_name: String,
    pub pin_number: Option<u32>,
}

/// One `<PHYSICAL-VEHICLE-LINK>` (e.g. `CAN1 (500kBit)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxPhysicalLink {
    pub id: String,
    /// `TYPE` attribute (e.g. `ISO_11898_2_DWCAN`).
    pub link_type: String,
    pub short_name: String,
    pub long_name: String,
    pub pin_refs: Vec<String>,
}

/// One `<LINK-COMPARAM-REF>` override attached to a logical link.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxLinkComparam {
    pub id_ref: String,
    pub doc_ref: String,
    pub value: String,
}

/// One `<LOGICAL-LINK>` (functional group / base-variant / protocol link).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxLogicalLink {
    pub id: String,
    /// `xsi:type` (e.g. `MEMBER-LOGICAL-LINK`).
    pub link_type: String,
    pub short_name: String,
    pub long_name: String,
    pub physical_link_ref: String,
    pub protocol_ref: String,
    pub base_variant_ref: String,
    pub functional_group_ref: String,
    pub comparams: Vec<OdxLinkComparam>,
}

/// ODX `VEHICLE-INFO-SPEC` (vehicle information / logical links).
///
/// This is the non-diagnostic ODX document type (e.g. the VW36X platform
/// `VI_VW36X_001001.odx`): it lists vehicle info components, connector pins,
/// physical buses and logical links with protocol/comparam references. It
/// carries no DTCs or service definitions, so it is parsed separately from
/// [`OdxDatabase`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OdxVehicleInfo {
    pub id: String,
    pub short_name: String,
    pub long_name: String,
    pub description: String,
    pub revision_label: String,
    pub state: String,
    pub date: String,
    pub tool: String,
    pub info_components: Vec<OdxInfoComponent>,
    pub pins: Vec<OdxVehiclePin>,
    pub physical_links: Vec<OdxPhysicalLink>,
    pub logical_links: Vec<OdxLogicalLink>,
}

impl OdxVehicleInfo {
    /// Parse an ODX document containing `<VEHICLE-INFO-SPEC>`.
    pub fn parse(input: &str) -> Result<Self> {
        Self::parse_if_present(input)?
            .ok_or_else(|| Error::Protocol("ODX document has no VEHICLE-INFO-SPEC".into()))
    }

    /// Parse the `<VEHICLE-INFO-SPEC>` when present; return `Ok(None)` for
    /// ODX-D/diag-layer documents.
    pub fn parse_if_present(input: &str) -> Result<Option<Self>> {
        let root = xml::parse(input)?;
        Ok(root
            .find_descendant("VEHICLE-INFO-SPEC")
            .map(Self::from_spec))
    }

    /// Whether the XML text contains a `<VEHICLE-INFO-SPEC>` element.
    pub fn is_vehicle_info(input: &str) -> bool {
        Self::parse_if_present(input)
            .map(|v| v.is_some())
            .unwrap_or(false)
    }

    fn from_spec(spec: &Element) -> Self {
        let mut out = OdxVehicleInfo {
            id: spec.attr("ID").unwrap_or_default().to_string(),
            short_name: child_text(spec, "SHORT-NAME"),
            long_name: child_text(spec, "LONG-NAME"),
            description: spec
                .child("DESC")
                .map(|d| {
                    let paras: Vec<&str> = d
                        .find_all("p")
                        .iter()
                        .map(|p| p.text_trimmed())
                        .filter(|t| !t.is_empty())
                        .collect();
                    if paras.is_empty() {
                        d.text_trimmed().to_string()
                    } else {
                        paras.join(" ")
                    }
                })
                .unwrap_or_default(),
            ..Default::default()
        };
        if let Some(rev) = spec.find_descendant("DOC-REVISION") {
            out.revision_label = child_text(rev, "REVISION-LABEL");
            out.state = child_text(rev, "STATE");
            out.date = child_text(rev, "DATE");
            out.tool = child_text(rev, "TOOL");
        }
        for comp in spec.find_all("INFO-COMPONENT") {
            out.info_components.push(OdxInfoComponent {
                id: comp.attr("ID").unwrap_or_default().to_string(),
                component_type: comp
                    .attr("xsi:type")
                    .or_else(|| comp.attr("TYPE"))
                    .unwrap_or_default()
                    .to_string(),
                short_name: child_text(comp, "SHORT-NAME"),
                long_name: child_text(comp, "LONG-NAME"),
            });
        }
        for pin in spec.find_all("VEHICLE-CONNECTOR-PIN") {
            out.pins.push(OdxVehiclePin {
                id: pin.attr("ID").unwrap_or_default().to_string(),
                pin_type: pin.attr("TYPE").unwrap_or_default().to_string(),
                short_name: child_text(pin, "SHORT-NAME"),
                long_name: child_text(pin, "LONG-NAME"),
                pin_number: pin
                    .child("PIN_NUMBER")
                    .and_then(|n| n.text_trimmed().parse::<u32>().ok()),
            });
        }
        for link in spec.find_all("PHYSICAL-VEHICLE-LINK") {
            out.physical_links.push(OdxPhysicalLink {
                id: link.attr("ID").unwrap_or_default().to_string(),
                link_type: link.attr("TYPE").unwrap_or_default().to_string(),
                short_name: child_text(link, "SHORT-NAME"),
                long_name: child_text(link, "LONG-NAME"),
                pin_refs: link
                    .find_all("VEHICLE-CONNECTOR-PIN-REF")
                    .iter()
                    .filter_map(|r| r.attr("ID-REF").map(str::to_string))
                    .collect(),
            });
        }
        for link in spec.find_all("LOGICAL-LINK") {
            let comparams = link
                .find_all("LINK-COMPARAM-REF")
                .iter()
                .map(|c| OdxLinkComparam {
                    id_ref: c.attr("ID-REF").unwrap_or_default().to_string(),
                    doc_ref: c.attr("DOCREF").unwrap_or_default().to_string(),
                    value: c
                        .child("VALUE")
                        .map(|v| v.text_trimmed().to_string())
                        .unwrap_or_default(),
                })
                .collect();
            out.logical_links.push(OdxLogicalLink {
                id: link.attr("ID").unwrap_or_default().to_string(),
                link_type: link
                    .attr("xsi:type")
                    .or_else(|| link.attr("TYPE"))
                    .unwrap_or_default()
                    .to_string(),
                short_name: child_text(link, "SHORT-NAME"),
                long_name: child_text(link, "LONG-NAME"),
                physical_link_ref: link
                    .child("PHYSICAL-VEHICLE-LINK-REF")
                    .and_then(|r| r.attr("ID-REF"))
                    .unwrap_or_default()
                    .to_string(),
                protocol_ref: link
                    .child("PROTOCOL-REF")
                    .and_then(|r| r.attr("ID-REF"))
                    .unwrap_or_default()
                    .to_string(),
                base_variant_ref: link
                    .child("BASE-VARIANT-REF")
                    .and_then(|r| r.attr("ID-REF"))
                    .unwrap_or_default()
                    .to_string(),
                functional_group_ref: link
                    .child("FUNCTIONAL-GROUP-REF")
                    .and_then(|r| r.attr("ID-REF"))
                    .unwrap_or_default()
                    .to_string(),
                comparams,
            });
        }
        out
    }

    /// Look up a logical link by ODX ID or short name (case-insensitive).
    pub fn logical_link(&self, id_or_name: &str) -> Option<&OdxLogicalLink> {
        self.logical_links.iter().find(|link| {
            link.id.eq_ignore_ascii_case(id_or_name)
                || link.short_name.eq_ignore_ascii_case(id_or_name)
        })
    }

    /// Look up a physical link by ODX ID or short name (case-insensitive).
    pub fn physical_link(&self, id_or_name: &str) -> Option<&OdxPhysicalLink> {
        self.physical_links.iter().find(|link| {
            link.id.eq_ignore_ascii_case(id_or_name)
                || link.short_name.eq_ignore_ascii_case(id_or_name)
        })
    }
}

/// One decoded signal reading from an ODX service run.
#[derive(Clone, Debug, PartialEq)]
pub struct OdxReading {
    pub did: u16,
    pub name: String,
    pub value: Option<f64>,
    pub unit: String,
    pub text: String,
    pub raw_value: i64,
}

/// Result of executing one ODX service.
#[derive(Clone, Debug, PartialEq)]
pub struct OdxRun {
    pub service_name: String,
    pub routine_id: Option<u16>,
    pub action: ServiceAction,
    pub response: Vec<u8>,
    pub status: u8,
    pub readings: Vec<OdxReading>,
}

fn const_values(message: &OdxMessage) -> Vec<(usize, i64)> {
    message
        .params
        .iter()
        .filter_map(|p| p.coded_value.map(|v| (p.byte_position, v)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed ODX-D mirroring the somersault sample structure.
    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="no" ?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <DIAG-LAYER-CONTAINER ID="DLC.ems">
  <SHORT-NAME>ems</SHORT-NAME>
  <BASE-VARIANTS>
   <BASE-VARIANT ID="ems.variant">
    <SHORT-NAME>EMS_TEST</SHORT-NAME>
    <DIAG-DATA-DICTIONARY>
     <DATA-OBJECT-PROPS>
      <DATA-OBJECT-PROP ID="ems.DOP.rpm">
       <SHORT-NAME>rpm</SHORT-NAME>
       <COMPU-METHOD>
        <CATEGORY>LINEAR</CATEGORY>
        <COMPU-INTERNAL-TO-PHYS>
         <COMPU-SCALES>
          <COMPU-SCALE>
           <LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT>
           <FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR>
          </COMPU-SCALE>
         </COMPU-SCALES>
        </COMPU-INTERNAL-TO-PHYS>
       </COMPU-METHOD>
       <DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE>
       <PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" />
       <UNIT-REF ID-REF="ems.unit.rpm" />
      </DATA-OBJECT-PROP>
      <DATA-OBJECT-PROP ID="ems.DOP.coolant">
       <SHORT-NAME>coolant</SHORT-NAME>
       <COMPU-METHOD>
        <CATEGORY>LINEAR</CATEGORY>
        <COMPU-INTERNAL-TO-PHYS>
         <COMPU-SCALES>
          <COMPU-SCALE>
           <LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>255</UPPER-LIMIT>
           <FACTOR>1</FACTOR><OFFSET>-40</OFFSET><DENOMINATOR>1</DENOMINATOR>
          </COMPU-SCALE>
         </COMPU-SCALES>
        </COMPU-INTERNAL-TO-PHYS>
       </COMPU-METHOD>
       <DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE>
       <PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" />
       <UNIT-REF ID-REF="ems.unit.celsius" />
      </DATA-OBJECT-PROP>
      <DATA-OBJECT-PROP ID="ems.DOP.flag">
       <SHORT-NAME>flag</SHORT-NAME>
       <COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD>
       <DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>4</BIT-LENGTH></DIAG-CODED-TYPE>
       <PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" />
      </DATA-OBJECT-PROP>
     </DATA-OBJECT-PROPS>
     <ENV-DATA-DESCS>
     </ENV-DATA-DESCS>
    </DIAG-DATA-DICTIONARY>
    <REQUESTS>
     <REQUEST ID="ems.RQ.read_rpm">
      <SHORT-NAME>read_rpm</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
      </PARAMS>
     </REQUEST>
     <REQUEST ID="ems.RQ.oil_reset">
      <SHORT-NAME>oil_reset</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>49</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sub</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_hi</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>255</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_lo</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><CODED-VALUE>0</CODED-VALUE></PARAM>
       <PARAM xsi:type="VALUE"><SHORT-NAME>confirm</SHORT-NAME><BYTE-POSITION>4</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.flag"/></PARAM>
      </PARAMS>
     </REQUEST>
    </REQUESTS>
    <POS-RESPONSES>
     <POS-RESPONSE ID="ems.PR.read_rpm">
      <SHORT-NAME>read_rpm</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
       <PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM>
       <PARAM xsi:type="VALUE"><SHORT-NAME>flag</SHORT-NAME><BYTE-POSITION>5</BYTE-POSITION><BIT-POSITION>4</BIT-POSITION><DOP-REF ID-REF="ems.DOP.flag"/></PARAM>
      </PARAMS>
     </POS-RESPONSE>
    </POS-RESPONSES>
    <DIAG-SERVICES>
     <DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ">
      <SHORT-NAME>read_rpm</SHORT-NAME>
      <REQUEST-REF ID-REF="ems.RQ.read_rpm"/>
      <POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS>
     </DIAG-SERVICE>
     <DIAG-SERVICE ID="ems.service.oil_reset" SEMANTIC="ROUTINE">
      <SHORT-NAME>oil_reset</SHORT-NAME>
      <REQUEST-REF ID-REF="ems.RQ.oil_reset"/>
     </DIAG-SERVICE>
    </DIAG-SERVICES>
   </BASE-VARIANT>
  </BASE-VARIANTS>
  <UNITS>
   <UNIT ID="ems.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT>
   <UNIT ID="ems.unit.celsius"><SHORT-NAME>°C</SHORT-NAME></UNIT>
  </UNITS>
 </DIAG-LAYER-CONTAINER>
</ODX>"#;

    #[test]
    fn parses_odx_structure() {
        let db = OdxDatabase::parse(FIXTURE).unwrap();
        assert_eq!(db.ecu_name, "EMS_TEST");
        assert_eq!(db.data_objects.len(), 3);
        let rpm = db.data_object("ems.DOP.rpm").unwrap();
        assert_eq!(rpm.short_name, "rpm");
        assert_eq!(rpm.bit_length, 16);
        assert_eq!(rpm.scale, 0.25); // LINEAR: FACTOR 1 / DENOMINATOR 4
        assert_eq!(rpm.unit.as_deref(), Some("rpm"));
        let coolant = db.data_object("ems.DOP.coolant").unwrap();
        assert_eq!(coolant.scale, 1.0);
        assert_eq!(coolant.offset, -40.0);
        assert_eq!(coolant.unit.as_deref(), Some("°C"));
        assert_eq!(db.requests.len(), 2);
        assert_eq!(db.services.len(), 2);
        let req = db.request_by_id("ems.RQ.read_rpm").unwrap();
        assert_eq!(db.service_id(req), Some(0x22));
        assert_eq!(db.did_of(req), Some(0x2001));
        assert_eq!(db.can_request_id, None);
        assert_eq!(db.can_response_id, None);
    }

    #[test]
    fn parses_can_id_comparams() {
        let xml = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT>
        <SHORT-NAME>EMS_CAN</SHORT-NAME>
        <COMPARAMS>
          <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME>
            <PHYSICAL-DEFAULT-VALUE>0x700</PHYSICAL-DEFAULT-VALUE></COMPARAM>
          <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanRespUSDTId</SHORT-NAME>
            <PHYSICAL-DEFAULT-VALUE>1833</PHYSICAL-DEFAULT-VALUE></COMPARAM>
        </COMPARAMS>
        </BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        let db = OdxDatabase::parse(xml).unwrap();
        assert_eq!(db.ecu_name, "EMS_CAN");
        assert_eq!(db.can_request_id, Some(0x700));
        assert_eq!(db.can_response_id, Some(0x729)); // decimal 1833

        // `<VALUE>` form and the first matching COMPARAM in document order.
        let value_xml = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="ems.base2">
        <SHORT-NAME>EMS_CAN2</SHORT-NAME>
        <COMPARAMS>
          <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME>
            <VALUE>0x7E0</VALUE></COMPARAM>
          <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME>
            <VALUE>0x701</VALUE></COMPARAM>
          <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanRespUSDTId</SHORT-NAME>
            <PHYSICAL-DEFAULT-VALUE><VALUE>2024</VALUE></PHYSICAL-DEFAULT-VALUE></COMPARAM>
        </COMPARAMS>
        </BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        let db = OdxDatabase::parse(value_xml).unwrap();
        assert_eq!(db.can_request_id, Some(0x7E0));
        assert_eq!(db.can_response_id, Some(0x7E8)); // decimal 2024
        let flat = db.flatten_variant("EMS_CAN2").unwrap();
        assert_eq!(flat.can_request_id, Some(0x7E0));
        assert_eq!(flat.can_response_id, Some(0x7E8));
    }

    #[test]
    fn service_signals_convert_aligned_and_bit() {
        let db = OdxDatabase::parse(FIXTURE).unwrap();
        let svc = db
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        let (byte_defs, bit_defs) = db.service_signals(svc);
        assert_eq!(byte_defs.len(), 1);
        assert_eq!(byte_defs[0].did, 0x2001);
        assert_eq!(byte_defs[0].name, "rpm");
        assert_eq!(byte_defs[0].byte_offset, 0);
        assert_eq!(byte_defs[0].byte_length, 2);
        assert_eq!(byte_defs[0].unit, "rpm");
        assert_eq!(bit_defs.len(), 1);
        assert_eq!(bit_defs[0].name, "flag");
        assert_eq!(bit_defs[0].bit_offset, 20); // byte5 -> data bit 16, +bitpos 4
        assert_eq!(bit_defs[0].bit_length, 4);
    }

    #[test]
    fn routine_services_extracted() {
        let db = OdxDatabase::parse(FIXTURE).unwrap();
        let routines = db.routine_services();
        assert_eq!(routines.len(), 1);
        assert_eq!(routines[0].0.short_name, "oil_reset");
        assert_eq!(routines[0].1, Some(0xFF00));
    }

    #[test]
    fn odx_signals_read_against_simulator() {
        use crate::brands::by_id;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;
        let db = OdxDatabase::parse(FIXTURE).unwrap();
        let svc = db
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        let (byte_defs, _bits) = db.service_signals(svc);
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let refs: Vec<&SignalDef> = byte_defs.iter().collect();
        let readings =
            crate::signals::read_live_signals(&mut client, brand.ecus[0].request_id, &refs)
                .unwrap();
        assert_eq!(readings[0].text, "780 rpm");
    }

    #[test]
    fn builds_request_payloads_from_constants() {
        let db = OdxDatabase::parse(FIXTURE).unwrap();
        let read = db.request_by_id("ems.RQ.read_rpm").unwrap();
        assert_eq!(db.build_request_payload(read), vec![0x22, 0x20, 0x01]);
        let oil = db.request_by_id("ems.RQ.oil_reset").unwrap();
        // VALUE params are zero-filled (v1 takes no user input values).
        assert_eq!(
            db.build_request_payload(oil),
            vec![0x31, 0x01, 0xFF, 0x00, 0x00]
        );
    }

    #[test]
    fn run_service_executes_read_and_routine_on_simulator() {
        use crate::brands::by_id;
        use crate::ddt4all_ecu::ServiceAction;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;

        let db = OdxDatabase::parse(FIXTURE).unwrap();
        let brand = by_id("renault").unwrap();
        let req_id = brand.ecus[0].request_id;
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);

        let read_svc = db
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        let run = db
            .run_service(&mut client, read_svc, req_id, ServiceAction::Template)
            .unwrap();
        // Guided prep consumes simulator ticks 0..2; the read lands on
        // tick 3 -> (780 + 3*15) * 4 = 3300 = 0x0CE4.
        assert_eq!(run.response, vec![0x62, 0x20, 0x01, 0x0C, 0xE4]);
        assert_eq!(run.readings.len(), 1);
        assert_eq!(run.readings[0].text, "825 rpm");
        assert_eq!(run.readings[0].did, 0x2001);

        let oil_svc = db
            .services
            .iter()
            .find(|s| s.short_name == "oil_reset")
            .unwrap();
        let run = db
            .run_service(&mut client, oil_svc, req_id, ServiceAction::Template)
            .unwrap();
        assert_eq!(run.routine_id, Some(0xFF00));
        assert_eq!(run.status, 1);
        assert_eq!(run.response, vec![0x71, 0x01, 0xFF, 0x00, 0x01]);

        // Real mode blocks the routine at the core gate.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        assert!(matches!(
            db.run_service(&mut client, oil_svc, req_id, ServiceAction::Template),
            Err(crate::transport::Error::Blocked(_))
        ));
    }

    /// Small ODX-D with a TEXTTABLE compu-method (park/reverse/drive).
    const TEXTTABLE_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <DIAG-LAYER-CONTAINER ID="DLC.gear">
  <BASE-VARIANTS>
   <BASE-VARIANT ID="gear.variant">
    <SHORT-NAME>GEARBOX</SHORT-NAME>
    <DIAG-DATA-DICTIONARY>
     <DATA-OBJECT-PROPS>
      <DATA-OBJECT-PROP ID="gear.DOP.state">
       <SHORT-NAME>selector</SHORT-NAME>
       <COMPU-METHOD>
        <CATEGORY>TEXTTABLE</CATEGORY>
        <COMPU-INTERNAL-TO-PHYS>
         <COMPU-SCALES>
          <COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>0</UPPER-LIMIT><COMPU-CONST><VT>park</VT></COMPU-CONST></COMPU-SCALE>
          <COMPU-SCALE><LOWER-LIMIT>1</LOWER-LIMIT><UPPER-LIMIT>1</UPPER-LIMIT><COMPU-CONST><VT>reverse</VT></COMPU-CONST></COMPU-SCALE>
          <COMPU-SCALE><LOWER-LIMIT>2</LOWER-LIMIT><UPPER-LIMIT>5</UPPER-LIMIT><COMPU-CONST><VT>drive</VT></COMPU-CONST></COMPU-SCALE>
         </COMPU-SCALES>
        </COMPU-INTERNAL-TO-PHYS>
       </COMPU-METHOD>
       <DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE>
       <PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" />
      </DATA-OBJECT-PROP>
     </DATA-OBJECT-PROPS>
    </DIAG-DATA-DICTIONARY>
    <REQUESTS>
     <REQUEST ID="gear.RQ.state">
      <SHORT-NAME>read_selector</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM>
      </PARAMS>
     </REQUEST>
    </REQUESTS>
    <POS-RESPONSES>
     <POS-RESPONSE ID="gear.PR.state">
      <SHORT-NAME>read_selector</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM>
       <PARAM xsi:type="VALUE"><SHORT-NAME>selector</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="gear.DOP.state"/></PARAM>
      </PARAMS>
     </POS-RESPONSE>
    </POS-RESPONSES>
    <DIAG-SERVICES>
     <DIAG-SERVICE ID="gear.service.state" SEMANTIC="READ">
      <SHORT-NAME>read_selector</SHORT-NAME>
      <REQUEST-REF ID-REF="gear.RQ.state"/>
      <POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="gear.PR.state"/></POS-RESPONSE-REFS>
     </DIAG-SERVICE>
    </DIAG-SERVICES>
   </BASE-VARIANT>
  </BASE-VARIANTS>
 </DIAG-LAYER-CONTAINER>
</ODX>"#;

    #[test]
    fn texttable_compu_method_maps_raw_values() {
        let db = OdxDatabase::parse(TEXTTABLE_FIXTURE).unwrap();
        let dop = db.data_object("gear.DOP.state").unwrap();
        assert_eq!(dop.compu_category, "TEXTTABLE");
        assert_eq!(dop.text_table.len(), 3);
        assert_eq!(dop.text_for(0), Some("park"));
        assert_eq!(dop.text_for(1), Some("reverse"));
        assert_eq!(dop.text_for(4), Some("drive"));
        assert_eq!(dop.text_for(9), None);

        let svc = &db.services[0];
        let readings = db.decode_service_response(svc, &[0x62, 0x20, 0x02, 0x04]);
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].name, "selector");
        assert_eq!(readings[0].raw_value, 4);
        assert_eq!(readings[0].text, "drive");
        assert_eq!(readings[0].unit, "");

        // LINEAR/IDENTICAL responses keep numeric text + unit.
        let db2 = OdxDatabase::parse(FIXTURE).unwrap();
        let rpm_svc = db2
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        let readings = db2.decode_service_response(rpm_svc, &[0x62, 0x20, 0x01, 0x0C, 0xE4]);
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].text, "825 rpm");
        assert_eq!(readings[0].unit, "rpm");
    }

    #[test]
    fn parse_dir_merges_split_odx_d_files() {
        let base = std::env::temp_dir().join(format!("openlaunch-odx-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // File 1: data objects + requests + units.
        let part1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><DIAG-LAYER-CONTAINER ID="dlc"><BASE-VARIANTS><BASE-VARIANT ID="v"><SHORT-NAME>SPLIT_ECU</SHORT-NAME>
<DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS>
<DATA-OBJECT-PROP ID="s.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="s.unit.rpm" /></DATA-OBJECT-PROP>
<DATA-OBJECT-PROP ID="s.DOP.state"><SHORT-NAME>selector</SHORT-NAME><COMPU-METHOD><CATEGORY>TEXTTABLE</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>0</UPPER-LIMIT><COMPU-CONST><VT>park</VT></COMPU-CONST></COMPU-SCALE><COMPU-SCALE><LOWER-LIMIT>2</LOWER-LIMIT><UPPER-LIMIT>5</UPPER-LIMIT><COMPU-CONST><VT>drive</VT></COMPU-CONST></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP>
</DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY>
<REQUESTS>
<REQUEST ID="s.RQ.rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST>
<REQUEST ID="s.RQ.state"><SHORT-NAME>read_selector</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM></PARAMS></REQUEST>
</REQUESTS></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID="s.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>"#;
        // File 2: responses + services referencing file-1 IDs.
        let part2 = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><DIAG-LAYER-CONTAINER ID="dlc2"><BASE-VARIANTS><BASE-VARIANT ID="v2"><SHORT-NAME>SPLIT_ECU</SHORT-NAME>
<POS-RESPONSES>
<POS-RESPONSE ID="s.PR.rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="s.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE>
<POS-RESPONSE ID="s.PR.state"><SHORT-NAME>read_selector</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>selector</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="s.DOP.state"/></PARAM></PARAMS></POS-RESPONSE>
</POS-RESPONSES>
<DIAG-SERVICES>
<DIAG-SERVICE ID="s.service.rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="s.RQ.rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="s.PR.rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE>
<DIAG-SERVICE ID="s.service.state" SEMANTIC="READ"><SHORT-NAME>read_selector</SHORT-NAME><REQUEST-REF ID-REF="s.RQ.state"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="s.PR.state"/></POS-RESPONSE-REFS></DIAG-SERVICE>
</DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        std::fs::write(base.join("01_objects.odx-d"), part1).unwrap();
        std::fs::write(base.join("02_services.odx-d"), part2).unwrap();
        std::fs::write(base.join("readme.txt"), "junk").unwrap();
        let dir = base.to_string_lossy().to_string();
        let db = OdxDatabase::parse_dir(&dir).unwrap();
        assert_eq!(db.data_objects.len(), 2);
        assert_eq!(db.requests.len(), 2);
        assert_eq!(db.responses.len(), 2);
        assert_eq!(db.services.len(), 2);
        // Cross-file references resolve: request in file 1, DOP in file 1,
        // response + service in file 2.
        let svc = db
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        assert_eq!(
            db.did_of(db.request_by_id(&svc.request_ref).unwrap()),
            Some(0x2001)
        );
        let readings = db.decode_service_response(svc, &[0x62, 0x20, 0x01, 0x0C, 0xE4]);
        assert_eq!(readings[0].text, "825 rpm");
        assert_eq!(readings[0].unit, "rpm");
        let gear = db
            .services
            .iter()
            .find(|s| s.short_name == "read_selector")
            .unwrap();
        let readings = db.decode_service_response(gear, &[0x62, 0x20, 0x02, 0x03]);
        assert_eq!(readings[0].text, "drive");

        // Empty and nonexistent directories error clearly.
        let empty = base.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(OdxDatabase::parse_dir(&empty.to_string_lossy()).is_err());
        assert!(OdxDatabase::parse_dir("/nonexistent/openlaunch-odx-dir").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn pdx_archive_reads_odx_d_entries_via_system_unzip() {
        // Requires system unzip + a zip writer (python zipfile); skip
        // silently where the tools are unavailable (e.g. minimal Windows).
        if std::process::Command::new("unzip").arg("-v").output().is_err() {
            return;
        }
        let python = ["python3", "python"].iter().find(|p| {
            std::process::Command::new(p)
                .args(["-c", "import zipfile"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        });
        let Some(python) = python else { return };
        let dir = std::env::temp_dir().join(format!("openlaunch-odx-pdx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let odx = dir.join("gear.odx-d");
        let index = dir.join("index.xml");
        std::fs::write(&odx, TEXTTABLE_FIXTURE).unwrap();
        std::fs::write(&index, "<index/>").unwrap();
        let pdx = dir.join("gear.pdx");
        let script = "import sys, zipfile\nz = zipfile.ZipFile(sys.argv[1], 'w')\nz.write(sys.argv[2], 'gear.odx-d')\nz.write(sys.argv[3], 'index.xml')\nz.close()\n";
        let out = std::process::Command::new(python)
            .args(["-c", script])
            .arg(&pdx)
            .arg(&odx)
            .arg(&index)
            .output()
            .unwrap();
        assert!(out.status.success(), "zip writer failed: {out:?}");
        let db = OdxDatabase::parse_pdx(&pdx.to_string_lossy()).unwrap();
        assert_eq!(db.ecu_name, "GEARBOX");
        assert_eq!(db.services.len(), 1);
        let readings = db.decode_service_response(&db.services[0], &[0x62, 0x20, 0x02, 0x01]);
        assert_eq!(readings[0].text, "reverse");
        // Nonexistent archive errors.
        assert!(OdxDatabase::parse_pdx("/nonexistent/openlaunch.pdx").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Base variant + ECU variant (inherits, excludes, overrides DOP by
    /// short name) + a cyclic pair, mirroring the real somersault layout.
    const VARIANT_FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <DIAG-LAYER-CONTAINER ID="dlc">
  <BASE-VARIANTS>
   <BASE-VARIANT ID="base">
    <SHORT-NAME>BASE_ECU</SHORT-NAME>
    <DIAG-DATA-DICTIONARY-SPEC><DATA-OBJECT-PROPS>
     <DATA-OBJECT-PROP ID="base.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="base.unit.rpm" /></DATA-OBJECT-PROP>
     <DATA-OBJECT-PROP ID="base.DOP.temp"><SHORT-NAME>temp</SHORT-NAME><COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP>
     <DATA-OBJECT-PROP ID="base.DOP.drop"><SHORT-NAME>drop_me</SHORT-NAME><COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP>
    </DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY-SPEC>
    <DIAG-COMMS>
     <DIAG-SERVICE ID="base.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="base.RQ.rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="base.PR.rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE>
     <DIAG-SERVICE ID="base.service.drop" SEMANTIC="READ"><SHORT-NAME>drop_service</SHORT-NAME><REQUEST-REF ID-REF="base.RQ.rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="base.PR.rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE>
    </DIAG-COMMS>
    <REQUESTS>
     <REQUEST ID="base.RQ.rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
     </PARAMS></REQUEST>
    </REQUESTS>
    <POS-RESPONSES>
     <POS-RESPONSE ID="base.PR.rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
      <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
      <PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="base.DOP.rpm"/></PARAM>
      <PARAM xsi:type="VALUE"><SHORT-NAME>temp</SHORT-NAME><BYTE-POSITION>5</BYTE-POSITION><DOP-REF ID-REF="base.DOP.temp"/></PARAM>
     </PARAMS></POS-RESPONSE>
    </POS-RESPONSES>
    <PARENT-REFS><PARENT-REF ID-REF="base.protocol" xsi:type="PROTOCOL-REF" /></PARENT-REFS>
   </BASE-VARIANT>
  </BASE-VARIANTS>
  <ECU-VARIANTS>
   <ECU-VARIANT ID="child">
    <SHORT-NAME>CHILD_ECU</SHORT-NAME>
    <DIAG-DATA-DICTIONARY-SPEC><DATA-OBJECT-PROPS>
     <DATA-OBJECT-PROP ID="child.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><FACTOR>1</FACTOR><DENOMINATOR>2</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32" xsi:type="STANDARD-LENGTH-TYPE"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="base.unit.rpm" /></DATA-OBJECT-PROP>
    </DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY-SPEC>
    <PARENT-REFS><PARENT-REF ID-REF="base" xsi:type="BASE-VARIANT-REF">
     <NOT-INHERITED-DIAG-COMMS><NOT-INHERITED-DIAG-COMM><DIAG-COMM-SNREF SHORT-NAME="drop_service" /></NOT-INHERITED-DIAG-COMM></NOT-INHERITED-DIAG-COMMS>
     <NOT-INHERITED-DOPS><NOT-INHERITED-DOP><DOP-BASE-SNREF SHORT-NAME="drop_me" /></NOT-INHERITED-DOP></NOT-INHERITED-DOPS>
    </PARENT-REF></PARENT-REFS>
   </ECU-VARIANT>
   <ECU-VARIANT ID="cyc_a"><SHORT-NAME>CYC_A</SHORT-NAME><PARENT-REFS><PARENT-REF ID-REF="cyc_b" /></PARENT-REFS></ECU-VARIANT>
   <ECU-VARIANT ID="cyc_b"><SHORT-NAME>CYC_B</SHORT-NAME><PARENT-REFS><PARENT-REF ID-REF="cyc_a" /></PARENT-REFS></ECU-VARIANT>
  </ECU-VARIANTS>
  <UNITS><UNIT ID="base.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS>
 </DIAG-LAYER-CONTAINER>
</ODX>"#;

    #[test]
    fn variants_parse_and_flatten_with_inheritance_and_exclusions() {
        let db = OdxDatabase::parse(VARIANT_FIXTURE).unwrap();
        assert_eq!(db.variants().len(), 4);
        let base = db.variant_by_name("BASE_ECU").unwrap();
        assert!(base.is_base);
        assert_eq!(base.id, "base");
        assert_eq!(base.parents, vec!["base.protocol".to_string()]);
        let child = db.variant_by_name("child").unwrap();
        assert!(!child.is_base);
        assert_eq!(child.short_name, "CHILD_ECU");
        assert_eq!(child.parents, vec!["base".to_string()]);
        assert_eq!(child.excluded_services, vec!["drop_service".to_string()]);
        assert_eq!(child.excluded_dops, vec!["drop_me".to_string()]);

        // Base flatten: own data; unresolvable protocol parent is ignored.
        let flat_base = db.flatten_variant("BASE_ECU").unwrap();
        assert_eq!(flat_base.ecu_name, "BASE_ECU");
        assert_eq!(flat_base.data_objects.len(), 3);
        assert_eq!(flat_base.services.len(), 2);
        let base_svc = flat_base
            .services
            .iter()
            .find(|s| s.id == "base.service.read_rpm")
            .unwrap();
        let readings = flat_base.decode_service_response(
            base_svc,
            &[0x62, 0x20, 0x01, 0x0C, 0xE4, 0x2A],
        );
        assert_eq!(readings.len(), 2);
        assert_eq!(readings[0].text, "825 rpm");
        assert_eq!(readings[1].raw_value, 42);

        // Child flatten: inherits base, applies exclusions, child DOP comes
        // first on a short-name collision (most-derived wins name lookups).
        let flat_child = db.flatten_variant("child").unwrap();
        assert_eq!(flat_child.ecu_name, "CHILD_ECU");
        let svc_names: Vec<&str> = flat_child
            .services
            .iter()
            .map(|s| s.short_name.as_str())
            .collect();
        assert_eq!(svc_names, vec!["read_rpm"]);
        let rpm_dops: Vec<&OdxDataObject> = flat_child
            .data_objects
            .iter()
            .filter(|d| d.short_name == "rpm")
            .collect();
        assert_eq!(rpm_dops.len(), 2);
        assert_eq!(rpm_dops[0].id, "child.DOP.rpm");
        assert_eq!(rpm_dops[0].scale, 0.5);
        assert!(flat_child
            .data_objects
            .iter()
            .all(|d| d.short_name != "drop_me"));
        // Base response still resolves its own base DOP reference by ID.
        let inherited = flat_child
            .services
            .iter()
            .find(|s| s.id == "base.service.read_rpm")
            .unwrap();
        let readings =
            flat_child.decode_service_response(inherited, &[0x62, 0x20, 0x01, 0x0C, 0xE4, 0x2A]);
        assert_eq!(readings.len(), 2);
        assert_eq!(readings[0].text, "825 rpm");

        // Cycles and unknown names error.
        assert!(db.flatten_variant("cyc_a").is_err());
        assert!(db.flatten_variant("nope").is_err());
    }

    #[test]
    fn decode_truncated_response_keeps_prefix_and_stops() {
        let db = OdxDatabase::parse(VARIANT_FIXTURE).unwrap();
        let flat = db.flatten_variant("BASE_ECU").unwrap();
        let svc = flat
            .services
            .iter()
            .find(|s| s.short_name == "read_rpm")
            .unwrap();
        // Full 5-byte data record: rpm + temp.
        assert_eq!(
            flat.decode_service_response(svc, &[0x62, 0x20, 0x01, 0x0C, 0xE4, 0x2A]).len(),
            2
        );
        // Temp byte missing: rpm still decodes, temp stops the scan.
        let r = flat.decode_service_response(svc, &[0x62, 0x20, 0x01, 0x0C, 0xE4]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].text, "825 rpm");
        // rpm itself cut short → no readings at all.
        assert!(flat
            .decode_service_response(svc, &[0x62, 0x20, 0x01, 0x0C])
            .is_empty());
        assert!(flat
            .decode_service_response(svc, &[0x62, 0x20, 0x01])
            .is_empty());
    }

    const DTC_DOP_FIXTURE: &str = r#"<ODX>
 <DIAG-LAYER-CONTAINER>
  <BASE-VARIANTS>
   <BASE-VARIANT ID="base">
    <SHORT-NAME>EMS</SHORT-NAME>
    <DIAG-DATA-DICTIONARY-SPEC>
     <DTC-DOPS>
      <DTC-DOP ID="dop.base">
       <SHORT-NAME>EngineDTCs</SHORT-NAME>
       <DTCS>
        <DTC ID="dtc.p0300">
         <SHORT-NAME>P0300</SHORT-NAME>
         <TROUBLE-CODE>768</TROUBLE-CODE>
         <DISPLAY-TROUBLE-CODE>P0300</DISPLAY-TROUBLE-CODE>
         <TEXT>Random/multiple cylinder misfire detected</TEXT>
        </DTC>
        <DTC ID="dtc.p0301">
         <SHORT-NAME>P0301</SHORT-NAME>
         <TROUBLE-CODE>769</TROUBLE-CODE>
         <DISPLAY-TROUBLE-CODE>P0301</DISPLAY-TROUBLE-CODE>
         <TEXT>Cylinder 1 misfire detected</TEXT>
         <LEVEL>2</LEVEL>
        </DTC>
        <DTC ID="dtc.p0420" IS-TEMPORARY="true">
         <SHORT-NAME>P0420</SHORT-NAME>
         <TROUBLE-CODE>0x0420</TROUBLE-CODE>
         <TEXT>Catalyst system efficiency below threshold (bank 1)</TEXT>
        </DTC>
        <DTC ID="dtc.u0100">
         <SHORT-NAME>U0100</SHORT-NAME>
         <TROUBLE-CODE>49408</TROUBLE-CODE>
         <DISPLAY-TROUBLE-CODE>U0100</DISPLAY-TROUBLE-CODE>
         <TEXT>Lost communication with ECM/PCM</TEXT>
        </DTC>
       </DTCS>
      </DTC-DOP>
     </DTC-DOPS>
    </DIAG-DATA-DICTIONARY-SPEC>
   </BASE-VARIANT>
  </BASE-VARIANTS>
  <ECU-VARIANTS>
   <ECU-VARIANT ID="child_keep">
    <SHORT-NAME>CHILD_KEEP</SHORT-NAME>
    <PARENT-REFS><PARENT-REF ID-REF="base" /></PARENT-REFS>
    <DIAG-DATA-DICTIONARY-SPEC>
     <DTC-DOPS>
      <DTC-DOP ID="dop.child">
       <SHORT-NAME>ChildDTCs</SHORT-NAME>
       <DTCS>
        <DTC ID="dtc.child.302">
         <SHORT-NAME>P0302</SHORT-NAME>
         <TROUBLE-CODE>770</TROUBLE-CODE>
         <DISPLAY-TROUBLE-CODE>P0302</DISPLAY-TROUBLE-CODE>
         <TEXT>Cylinder 2 misfire detected</TEXT>
        </DTC>
        <DTC-REF ID-REF="dtc.p0301" />
       </DTCS>
       <LINKED-DTC-DOPS>
        <LINKED-DTC-DOP>
         <DTC-DOP-REF ID-REF="dop.base" />
         <NOT-INHERITED-DTC-SNREFS>
          <NOT-INHERITED-DTC-SNREF SHORT-NAME="P0300" />
         </NOT-INHERITED-DTC-SNREFS>
        </LINKED-DTC-DOP>
       </LINKED-DTC-DOPS>
      </DTC-DOP>
     </DTC-DOPS>
    </DIAG-DATA-DICTIONARY-SPEC>
   </ECU-VARIANT>
   <ECU-VARIANT ID="child_drop">
    <SHORT-NAME>CHILD_DROP</SHORT-NAME>
    <PARENT-REFS>
     <PARENT-REF ID-REF="base">
      <NOT-INHERITED-DOPS>
       <NOT-INHERITED-DOP><DOP-BASE-SNREF SHORT-NAME="EngineDTCs" /></NOT-INHERITED-DOP>
      </NOT-INHERITED-DOPS>
     </PARENT-REF>
    </PARENT-REFS>
    <DIAG-DATA-DICTIONARY-SPEC>
     <DTC-DOPS>
      <DTC-DOP ID="dop.child_only">
       <SHORT-NAME>OwnDTCs</SHORT-NAME>
       <DTCS>
        <DTC ID="dtc.child.303">
         <SHORT-NAME>P0303</SHORT-NAME>
         <TROUBLE-CODE>771</TROUBLE-CODE>
         <TEXT>Cylinder 3 misfire detected</TEXT>
        </DTC>
       </DTCS>
      </DTC-DOP>
     </DTC-DOPS>
    </DIAG-DATA-DICTIONARY-SPEC>
   </ECU-VARIANT>
  </ECU-VARIANTS>
 </DIAG-LAYER-CONTAINER>
</ODX>"#;

    #[test]
    fn dtc_dops_parse_codes_texts_and_lookup() {
        let db = OdxDatabase::parse(DTC_DOP_FIXTURE).unwrap();
        // The unflattened database holds every DTC-DOP in document order.
        assert_eq!(db.dtc_dops.len(), 3);
        let dop = db.dtc_dop("EngineDTCs").unwrap();
        assert_eq!(dop.id, "dop.base");
        assert_eq!(dop.short_name, "EngineDTCs");
        assert_eq!(dop.dtcs.len(), 4);

        let p0301 = dop.dtc_by_code("p0301").unwrap();
        assert_eq!(p0301.id, "dtc.p0301");
        assert_eq!(p0301.short_name, "P0301");
        assert_eq!(p0301.trouble_code, 769);
        assert_eq!(p0301.display_code.as_deref(), Some("P0301"));
        assert_eq!(p0301.code(), "P0301");
        assert_eq!(p0301.text, "Cylinder 1 misfire detected");
        assert_eq!(p0301.level, Some(2));
        assert!(!p0301.is_temporary);

        // No DISPLAY-TROUBLE-CODE: derive the SAE code from TROUBLE-CODE
        // (hex literal accepted too), IS-TEMPORARY attribute kept.
        let p0420 = dop.dtc_by_code("P0420").unwrap();
        assert_eq!(p0420.display_code, None);
        assert_eq!(p0420.trouble_code, 0x0420);
        assert_eq!(p0420.code(), "P0420");
        assert!(p0420.is_temporary);
        assert_eq!(p0420.level, None);

        let u0100 = dop.dtc_by_short_name("U0100").unwrap();
        assert_eq!(u0100.trouble_code, 0xC100);
        assert_eq!(u0100.code(), "U0100");
        assert_eq!(u0100.text, "Lost communication with ECM/PCM");

        // Database-level lookup by ODX ID or short name, and by code.
        assert_eq!(db.dtc_dop("dop.base").unwrap().short_name, "EngineDTCs");
        assert_eq!(db.dtc_by_code("P0300").unwrap().text, "Random/multiple cylinder misfire detected");
        assert!(db.dtc_by_code("P9999").is_none());
        assert!(db.dtc_dop("nope").is_none());
    }

    #[test]
    fn dtc_dops_resolve_refs_linked_inheritance_and_cycles() {
        let db = OdxDatabase::parse(DTC_DOP_FIXTURE).unwrap();
        let child = db.dtc_dop("ChildDTCs").unwrap();
        // Effective DTCs: own P0302, DTC-REF P0301, then linked base DTCs
        // minus NOT-INHERITED P0300 and duplicate short name P0301.
        let codes: Vec<String> = child.dtcs.iter().map(|d| d.code()).collect();
        assert_eq!(codes, vec!["P0302", "P0301", "P0420", "U0100"]);
        assert_eq!(
            child.dtc_by_code("P0301").unwrap().text,
            "Cylinder 1 misfire detected"
        );
        assert!(child.dtc_by_code("P0300").is_none());

        // Missing DTC-REF / linked targets are tolerated (no panic).
        let tolerant = OdxDatabase::parse(
            r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="b"><SHORT-NAME>B</SHORT-NAME>
            <DTC-DOPS><DTC-DOP ID="d"><SHORT-NAME>D</SHORT-NAME><DTCS>
            <DTC-REF ID-REF="missing" />
            </DTCS><LINKED-DTC-DOPS><LINKED-DTC-DOP><DTC-DOP-REF ID-REF="missing.dop" /></LINKED-DTC-DOP></LINKED-DTC-DOPS></DTC-DOP></DTC-DOPS>
            </BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#,
        )
        .unwrap();
        assert_eq!(tolerant.dtc_dops.len(), 1);
        assert!(tolerant.dtc_dops[0].dtcs.is_empty());

        // Linked DTC-DOP cycle A -> B -> A is an error.
        let cyclic = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="b"><SHORT-NAME>B</SHORT-NAME>
        <DTC-DOPS>
         <DTC-DOP ID="a"><SHORT-NAME>A</SHORT-NAME><DTCS><DTC ID="da"><SHORT-NAME>X</SHORT-NAME><TROUBLE-CODE>1</TROUBLE-CODE><TEXT>a</TEXT></DTC></DTCS>
          <LINKED-DTC-DOPS><LINKED-DTC-DOP><DTC-DOP-REF ID-REF="b" /></LINKED-DTC-DOP></LINKED-DTC-DOPS></DTC-DOP>
         <DTC-DOP ID="b"><SHORT-NAME>B</SHORT-NAME><DTCS><DTC ID="db"><SHORT-NAME>Y</SHORT-NAME><TROUBLE-CODE>2</TROUBLE-CODE><TEXT>b</TEXT></DTC></DTCS>
          <LINKED-DTC-DOPS><LINKED-DTC-DOP><DTC-DOP-REF ID-REF="a" /></LINKED-DTC-DOP></LINKED-DTC-DOPS></DTC-DOP>
        </DTC-DOPS>
        </BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        let err = OdxDatabase::parse(cyclic).unwrap_err().to_string();
        assert!(err.contains("cyclic ODX DTC-DOP inheritance"), "{err}");
    }

    #[test]
    fn dtc_dops_flatten_variant_inherits_and_respects_exclusions() {
        let db = OdxDatabase::parse(DTC_DOP_FIXTURE).unwrap();
        // Keep: inherits the base DTC-DOP, child DOP first (most-derived).
        let keep = db.flatten_variant("CHILD_KEEP").unwrap();
        assert_eq!(keep.dtc_dops.len(), 2);
        assert_eq!(keep.dtc_dops[0].id, "dop.child");
        let codes: Vec<String> = keep.dtc_dops[0].dtcs.iter().map(|d| d.code()).collect();
        assert_eq!(codes, vec!["P0302", "P0301", "P0420", "U0100"]);
        assert_eq!(
            keep.dtc_by_code("P0420").unwrap().text,
            "Catalyst system efficiency below threshold (bank 1)"
        );
        assert_eq!(keep.dtc_dops[1].id, "dop.base");

        // Drop: NOT-INHERITED-DOPS excludes EngineDTCs; only own DTC-DOP.
        let drop = db.flatten_variant("CHILD_DROP").unwrap();
        assert_eq!(drop.dtc_dops.len(), 1);
        assert_eq!(drop.dtc_dops[0].id, "dop.child_only");
        assert_eq!(drop.dtc_dops[0].dtcs[0].code(), "P0303");
        assert!(drop.dtc_by_code("P0301").is_none());
    }

    #[test]
    fn vehicle_info_parses_components_connectors_links_and_comparams() {
        const VI: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.0.1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <VEHICLE-INFO-SPEC ID="VI_TEST">
    <SHORT-NAME>VI_TEST</SHORT-NAME>
    <LONG-NAME>TEST</LONG-NAME>
    <DESC><p>Platform overview.</p></DESC>
    <ADMIN-DATA><DOC-REVISIONS><DOC-REVISION>
      <REVISION-LABEL>001001</REVISION-LABEL><STATE>DRAFT</STATE>
      <DATE>2011-01-18T08:06:42</DATE><TOOL>Version42</TOOL>
    </DOC-REVISION></DOC-REVISIONS></ADMIN-DATA>
    <INFO-COMPONENTS>
      <INFO-COMPONENT xsi:type="OEM" ID="VI_TEST.IC_VW"><SHORT-NAME>IC_VW</SHORT-NAME><LONG-NAME>VW</LONG-NAME></INFO-COMPONENT>
      <INFO-COMPONENT xsi:type="VEHICLE-MODEL" ID="VI_TEST.IC_MODEL"><SHORT-NAME>IC_MODEL</SHORT-NAME><LONG-NAME>TEST</LONG-NAME></INFO-COMPONENT>
    </INFO-COMPONENTS>
    <VEHICLE-INFORMATIONS><VEHICLE-INFORMATION>
      <SHORT-NAME>VINFO_TEST</SHORT-NAME><LONG-NAME>TEST</LONG-NAME>
      <VEHICLE-CONNECTORS><VEHICLE-CONNECTOR>
        <SHORT-NAME>VC_OBD</SHORT-NAME><LONG-NAME>Diagnostic connector</LONG-NAME>
        <VEHICLE-CONNECTOR-PINS>
          <VEHICLE-CONNECTOR-PIN TYPE="HI" ID="VI_TEST.CANH"><SHORT-NAME>CANH</SHORT-NAME><LONG-NAME>CAN High</LONG-NAME><PIN_NUMBER>6</PIN_NUMBER></VEHICLE-CONNECTOR-PIN>
          <VEHICLE-CONNECTOR-PIN TYPE="LOW" ID="VI_TEST.CANL"><SHORT-NAME>CANL</SHORT-NAME><LONG-NAME>CAN Low</LONG-NAME><PIN_NUMBER>14</PIN_NUMBER></VEHICLE-CONNECTOR-PIN>
        </VEHICLE-CONNECTOR-PINS>
      </VEHICLE-CONNECTOR></VEHICLE-CONNECTORS>
      <LOGICAL-LINKS>
        <LOGICAL-LINK xsi:type="MEMBER-LOGICAL-LINK" ID="LL_OBD">
          <SHORT-NAME>LL_OBD</SHORT-NAME><LONG-NAME>All OBD systems</LONG-NAME>
          <PHYSICAL-VEHICLE-LINK-REF ID-REF="CAN1"/>
          <PROTOCOL-REF ID-REF="PR_OBDOnCAN"/>
          <FUNCTIONAL-GROUP-REF DOCTYPE="LAYER" DOCREF="FG_AllOBDSyste" ID-REF="FG_AllOBDSyste"/>
          <LINK-COMPARAM-REFS>
            <LINK-COMPARAM-REF ID-REF="ISO_15765_4.CP_CanFuncReqId" DOCREF="ISO_OBD_on_ISO_15765_4"><VALUE>1792</VALUE></LINK-COMPARAM-REF>
            <LINK-COMPARAM-REF ID-REF="ISO_15765_4.CP_RequestAddrMode"><VALUE>Functional</VALUE></LINK-COMPARAM-REF>
          </LINK-COMPARAM-REFS>
        </LOGICAL-LINK>
        <LOGICAL-LINK xsi:type="MEMBER-LOGICAL-LINK" ID="LL_TEL">
          <SHORT-NAME>LL_TEL</SHORT-NAME><LONG-NAME>Telephone UDS</LONG-NAME>
          <PHYSICAL-VEHICLE-LINK-REF ID-REF="CAN1"/>
          <PROTOCOL-REF ID-REF="PR_UDSOnCAN"/>
          <BASE-VARIANT-REF ID-REF="BV_Tel"/>
          <LINK-COMPARAM-REFS><LINK-COMPARAM-REF ID-REF="ISO_15765_2.CP_StMinOverride"><VALUE>2000</VALUE></LINK-COMPARAM-REF></LINK-COMPARAM-REFS>
        </LOGICAL-LINK>
      </LOGICAL-LINKS>
      <PHYSICAL-VEHICLE-LINKS>
        <PHYSICAL-VEHICLE-LINK TYPE="ISO_11898_2_DWCAN" ID="CAN1">
          <SHORT-NAME>CAN1</SHORT-NAME><LONG-NAME>CAN1 (500kBit)</LONG-NAME>
          <VEHICLE-CONNECTOR-PIN-REFS>
            <VEHICLE-CONNECTOR-PIN-REF ID-REF="VI_TEST.CANH"/>
            <VEHICLE-CONNECTOR-PIN-REF ID-REF="VI_TEST.CANL"/>
          </VEHICLE-CONNECTOR-PIN-REFS>
        </PHYSICAL-VEHICLE-LINK>
      </PHYSICAL-VEHICLE-LINKS>
    </VEHICLE-INFORMATION></VEHICLE-INFORMATIONS>
  </VEHICLE-INFO-SPEC>
</ODX>"#;
        let vi = OdxVehicleInfo::parse(VI).unwrap();
        assert!(OdxVehicleInfo::is_vehicle_info(VI));
        assert_eq!(vi.id, "VI_TEST");
        assert_eq!(vi.short_name, "VI_TEST");
        assert_eq!(vi.long_name, "TEST");
        assert_eq!(vi.description, "Platform overview.");
        assert_eq!(vi.revision_label, "001001");
        assert_eq!(vi.state, "DRAFT");
        assert_eq!(vi.date, "2011-01-18T08:06:42");
        assert_eq!(vi.tool, "Version42");
        assert_eq!(vi.info_components.len(), 2);
        assert_eq!(vi.info_components[0].component_type, "OEM");
        assert_eq!(vi.pins.len(), 2);
        assert_eq!(vi.pins[0].pin_number, Some(6));
        assert_eq!(vi.pins[1].pin_type, "LOW");
        assert_eq!(vi.physical_links.len(), 1);
        let can = vi.physical_link("CAN1").unwrap();
        assert_eq!(can.link_type, "ISO_11898_2_DWCAN");
        assert_eq!(can.long_name, "CAN1 (500kBit)");
        assert_eq!(can.pin_refs, vec!["VI_TEST.CANH", "VI_TEST.CANL"]);
        assert_eq!(vi.logical_links.len(), 2);
        let obd = vi.logical_link("LL_OBD").unwrap();
        assert_eq!(obd.link_type, "MEMBER-LOGICAL-LINK");
        assert_eq!(obd.protocol_ref, "PR_OBDOnCAN");
        assert_eq!(obd.functional_group_ref, "FG_AllOBDSyste");
        assert_eq!(obd.comparams.len(), 2);
        assert_eq!(obd.comparams[0].id_ref, "ISO_15765_4.CP_CanFuncReqId");
        assert_eq!(obd.comparams[0].value, "1792");
        let tel = vi.logical_link("ll_tel").unwrap();
        assert_eq!(tel.base_variant_ref, "BV_Tel");
        assert_eq!(tel.comparams[0].value, "2000");

        // An ODX-D/diag document is not a vehicle-info spec.
        assert!(!OdxVehicleInfo::is_vehicle_info("<ODX><DIAG-LAYER-CONTAINER/></ODX>"));
        assert!(OdxVehicleInfo::parse("<ODX/>").is_err());
        assert!(OdxVehicleInfo::parse("<ODX><broken>").is_err());
    }

    #[test]
    fn vehicle_info_real_data_vw36x_smoke() {
        fn root() -> Option<std::path::PathBuf> {
            for base in ["../../data", "data", "../data", "../../../data"] {
                let path = std::path::PathBuf::from(base);
                if path.join("vag/odx/VI_VW36X_001001.odx").is_file() {
                    return Some(path);
                }
            }
            None
        }
        let Some(root) = root() else {
            eprintln!("odx vehicle-info real-data smoke skipped: data/ missing");
            return;
        };
        let input = std::fs::read_to_string(root.join("vag/odx/VI_VW36X_001001.odx")).unwrap();
        let vi = OdxVehicleInfo::parse(&input).unwrap();
        assert_eq!(vi.id, "VI_VW36X");
        assert_eq!(vi.short_name, "VI_VW36X");
        assert_eq!(vi.long_name, "VW36X");
        assert_eq!(vi.revision_label, "001001");
        assert_eq!(vi.state, "DRAFT");
        assert_eq!(vi.date, "2011-01-18T08:06:42");
        assert!(vi.tool.starts_with("Version42"));
        assert!(vi.description.contains("Fahrzeugplattform VW36X"));
        assert_eq!(vi.info_components.len(), 3);
        assert_eq!(vi.info_components[0].component_type, "OEM");
        assert_eq!(vi.info_components[1].short_name, "IC_VW36X");
        assert_eq!(vi.info_components[2].long_name, "2011");
        assert_eq!(vi.pins.len(), 2);
        assert_eq!(vi.pins[0].short_name, "CANH");
        assert_eq!(vi.pins[0].pin_number, Some(6));
        assert_eq!(vi.pins[1].short_name, "CANL");
        assert_eq!(vi.pins[1].pin_number, Some(14));
        assert_eq!(vi.physical_links.len(), 1);
        let can = vi.physical_link("CAN1").unwrap();
        assert_eq!(can.link_type, "ISO_11898_2_DWCAN");
        assert_eq!(can.long_name, "CAN1 (500kBit)");
        assert_eq!(can.pin_refs.len(), 2);
        assert_eq!(vi.logical_links.len(), 4);
        let obd = vi.logical_link("LL_AllOBDSyste").unwrap();
        assert_eq!(obd.long_name, "All OBD systems");
        assert_eq!(obd.physical_link_ref, "CAN1");
        assert_eq!(obd.protocol_ref, "PR_OBDOnCAN");
        assert_eq!(obd.functional_group_ref, "FG_AllOBDSyste");
        let func_id = obd
            .comparams
            .iter()
            .find(|c| c.id_ref.ends_with("CP_CanFuncReqId"))
            .unwrap();
        assert_eq!(func_id.value, "1792");
        let uds = vi.logical_link("LL_AllUDSSyste").unwrap();
        assert_eq!(uds.protocol_ref, "PR_UDSOnCAN");
        assert_eq!(uds.comparams[0].value, "Functional");
        let tel = vi.logical_link("LL_TelepUDS").unwrap();
        assert_eq!(tel.base_variant_ref, "BV_TelepUDS");
        assert_eq!(tel.comparams[0].id_ref, "ISO_15765_2.CP_StMinOverride");
        assert_eq!(tel.comparams[0].value, "2000");
        let em = vi.logical_link("LL_AllEmissRelatUDSSyste").unwrap();
        assert_eq!(em.comparams[0].value, "1795");
    }

    #[test]
    fn tolerant_defaults_and_errors() {
        let empty = OdxDatabase::parse("<ODX/>").unwrap();
        assert_eq!(empty.ecu_name, "");
        assert!(empty.data_objects.is_empty());
        assert!(OdxDatabase::parse("<ODX><broken>").is_err());
        assert!(OdxDatabase::parse("not xml at all <<<").is_err());
    }
}
