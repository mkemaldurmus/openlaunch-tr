//! ddt4all legacy XML ECU database importer.
//!
//! Parses one ddt4all ECU XML file (from `ecu.zip`, kept local-only like
//! `projects.json`) into this crate's internal shapes: ECU metadata
//! (protocol, CAN ids, projects, auto-idents), named data definitions
//! (EcuData: size/signed/scaled/list/unit) and requests (Sent/Received
//! data items). Data definitions resolve into [`crate::signals::SignalDef`]
//! values for live-data decoding.
//!
//! Format reference (upstream `cedricp/ddt4all`, GPL-3.0):
//! `src/ddt4all/core/ecu/{ecu_file,ecu_request,ecu_data,data_item}.py`.
//! Display conversion in ddt4all is `(raw * step + offset) / divideby`;
//! this module folds it into `scale`/`offset` for [`SignalDef`].

use crate::isotp::{decode_single_frame, encode_flow_control, encode_frames, Reassembler};
use crate::json::{self, Json};
use crate::signals::{BitSignalDef, Endian, SignalDef};
use crate::sim::{sim_key_for_seed, SESSION_DEFAULT, SESSION_EXTENDED, SIM_SEED};
use crate::transport::{Error, Frame, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use crate::xml::{self, Element};
use std::collections::VecDeque;

/// ECU identification entry (`<AutoIdent>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoIdent {
    pub diag_version: String,
    pub supplier: String,
    pub soft: String,
    pub version: String,
}

/// ECU file metadata (`<Target>`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EcuMeta {
    pub name: String,
    /// "CAN", "KWP2000", "ISO8" or "" when absent.
    pub protocol: String,
    pub send_id: Option<u32>,
    pub recv_id: Option<u32>,
    pub baudrate: Option<u32>,
    pub func_name: String,
    pub func_addr: Option<u32>,
    pub projects: Vec<String>,
    pub autoidents: Vec<AutoIdent>,
    pub kw1: Option<u32>,
    pub kw2: Option<u32>,
    pub fastinit: bool,
}

/// One positioned value inside a request stream (`<DataItem>`).
/// `first_byte` stays 1-based over the response/request stream, as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataItemDef {
    pub name: String,
    pub first_byte: usize,
    pub bit_offset: usize,
    pub endian: Option<Endian>,
    pub is_ref: bool,
}

/// One named request definition (`<Request>`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EcuRequestDef {
    pub name: String,
    pub manual_send: bool,
    pub shift_bytes_count: usize,
    pub reply_bytes: String,
    pub min_bytes: Option<usize>,
    /// Raw `SentBytes` text (hex template), trimmed.
    pub sent_bytes_raw: String,
    /// Parsed hex bytes of `SentBytes` (empty when not plain hex).
    pub sent_bytes: Vec<u8>,
    pub sent_items: Vec<DataItemDef>,
    pub received_items: Vec<DataItemDef>,
    /// Child element names under `<DenyAccess>` (e.g. "NoSDS", "Plant").
    pub denied_access: Vec<String>,
}

impl EcuRequestDef {
    /// DID of a plain `0x22` read request (`22 hi lo ...`), if this is one.
    pub fn read_did(&self) -> Option<u16> {
        if self.sent_bytes.len() >= 3 && self.sent_bytes[0] == 0x22 {
            Some(u16::from_be_bytes([self.sent_bytes[1], self.sent_bytes[2]]))
        } else {
            None
        }
    }
}

/// One named data definition (`<Data>`), mirroring ddt4all `EcuData`.
#[derive(Clone, Debug, PartialEq)]
pub struct EcuDataDef {
    pub name: String,
    pub description: String,
    pub comment: String,
    pub unit: String,
    /// True when defined via `<Bytes>` (byte-oriented).
    pub byte_oriented: bool,
    pub bytescount: usize,
    pub bitscount: usize,
    pub bytes_ascii: bool,
    pub binary: bool,
    pub signed: bool,
    pub scaled: bool,
    pub step: f64,
    pub offset: f64,
    pub divideby: f64,
    pub format: String,
    /// `(raw_value, label)` list mappings (`<List><Item>`).
    pub lists: Vec<(i64, String)>,
}

impl EcuDataDef {
    /// Effective multiplier after folding `(raw*step + offset)/divideby`.
    pub fn scale(&self) -> f64 {
        if self.scaled && self.divideby != 0.0 {
            self.step / self.divideby
        } else {
            1.0
        }
    }

    /// Effective offset after folding the ddt4all formula.
    pub fn signal_offset(&self) -> f64 {
        if self.scaled && self.divideby != 0.0 {
            self.offset / self.divideby
        } else {
            0.0
        }
    }
}

/// A request data item joined with its data definition.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedSignal<'a> {
    pub data: &'a EcuDataDef,
    pub item: &'a DataItemDef,
    /// Live-data signal when the field is byte-aligned; `None` for
    /// bit-fields, ASCII definitions and non-read requests.
    pub signal: Option<SignalDef<'a>>,
}

/// One parsed ddt4all ECU XML file.
#[derive(Clone, Debug, PartialEq)]
pub struct EcuDatabase {
    pub meta: EcuMeta,
    /// File/request default endianness (`<Requests Endian=...>`).
    pub endianness: Endian,
    pub requests: Vec<EcuRequestDef>,
    pub data: Vec<EcuDataDef>,
    /// `<Device>` names (stored, not yet interpreted).
    pub devices: Vec<String>,
}

impl Endian {
    fn from_ddt(value: &str) -> Option<Self> {
        match value.trim() {
            "Little" | "little" => Some(Endian::Little),
            "Big" | "big" => Some(Endian::Big),
            _ => None,
        }
    }
}

fn parse_int_auto(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        raw.parse::<u64>().ok()
    }
}

impl Default for EcuDatabase {
    fn default() -> Self {
        EcuDatabase {
            meta: EcuMeta::default(),
            endianness: Endian::Big,
            requests: Vec::new(),
            data: Vec::new(),
            devices: Vec::new(),
        }
    }
}

fn clean_cdata(text: &str) -> String {
    text.replace("<![CDATA[", "").replace("]]>", "")
}

fn child_text(el: &Element, name: &str) -> String {
    el.child(name)
        .map(|c| clean_cdata(c.text_trimmed()))
        .unwrap_or_default()
}

fn parse_f64(raw: &str) -> Option<f64> {
    raw.trim().replace(',', ".").parse::<f64>().ok()
}

fn parse_data_item(el: &Element) -> DataItemDef {
    DataItemDef {
        name: el.attr("Name").unwrap_or("").to_string(),
        first_byte: el
            .attr("FirstByte")
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(0),
        bit_offset: el
            .attr("BitOffset")
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(0),
        endian: el.attr("Endian").and_then(Endian::from_ddt),
        is_ref: el.attr("Ref") == Some("1"),
    }
}

fn parse_hex_bytes(text: &str) -> Vec<u8> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.is_empty()
        || !digits.len().is_multiple_of(2)
        || !digits.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Vec::new();
    }
    (0..digits.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok())
        .collect()
}

fn parse_request(el: &Element) -> EcuRequestDef {
    let mut req = EcuRequestDef {
        name: el.attr("Name").unwrap_or("").to_string(),
        ..EcuRequestDef::default()
    };
    req.manual_send = el.find_descendant("ManuelSend").is_some();
    if let Some(deny) = el.child("DenyAccess") {
        req.denied_access = deny.children.iter().map(|c| c.name.clone()).collect();
    }
    if let Some(node) = el.find_descendant("ShiftBytesCount") {
        req.shift_bytes_count = node.text_trimmed().parse::<usize>().unwrap_or(0);
    }
    if let Some(node) = el.find_descendant("ReplyBytes") {
        req.reply_bytes = clean_cdata(node.text_trimmed());
    }
    if let Some(received) = el.find_descendant("Received") {
        req.min_bytes = received
            .attr("MinBytes")
            .and_then(|v| v.trim().parse::<usize>().ok());
        req.received_items = received.find_all("DataItem").iter().map(|d| parse_data_item(d)).collect();
    }
    if let Some(sent) = el.find_descendant("Sent") {
        if let Some(node) = sent.find_descendant("SentBytes") {
            req.sent_bytes_raw = node.text_trimmed().to_string();
            req.sent_bytes = parse_hex_bytes(&req.sent_bytes_raw);
        }
        req.sent_items = sent.find_all("DataItem").iter().map(|d| parse_data_item(d)).collect();
    }
    req
}

fn parse_data(el: &Element) -> EcuDataDef {
    // Mirrors upstream EcuData.init defaults + XML branch.
    let mut data = EcuDataDef {
        name: el.attr("Name").unwrap_or("").to_string(),
        description: child_text(el, "Description"),
        comment: child_text(el, "Comment"),
        unit: String::new(),
        byte_oriented: false,
        bytescount: 1,
        bitscount: 8,
        bytes_ascii: false,
        binary: false,
        signed: false,
        scaled: false,
        step: 1.0,
        offset: 0.0,
        divideby: 1.0,
        format: String::new(),
        lists: Vec::new(),
    };
    for list in el.find_all("List") {
        for item in list.children_named("Item") {
            let value = item
                .attr("Value")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .unwrap_or(0);
            data.lists
                .push((value, item.attr("Text").unwrap_or("").to_string()));
        }
    }
    if let Some(bytes) = el.find_descendant("Bytes") {
        data.byte_oriented = true;
        if let Some(count) = bytes.attr("count").and_then(parse_f64) {
            if count > 0.0 {
                data.bytescount = count.ceil() as usize;
                data.bitscount = (count * 8.0) as usize;
            }
        }
        if bytes.attr("ascii") == Some("1") {
            data.bytes_ascii = true;
        }
    }
    if let Some(bits) = el.find_descendant("Bits") {
        if let Some(count) = bits.attr("count").and_then(|v| v.trim().parse::<usize>().ok()) {
            if count > 0 {
                data.bitscount = count;
                data.bytescount = (count as f64 / 8.0).ceil() as usize;
            }
        }
        // Upstream treats any present `signed` attribute as true (even
        // "0"); we deliberately only honor explicit true values.
        if let Some(signed) = bits.attr("signed") {
            data.signed = !matches!(signed.trim(), "0" | "false" | "False" | "FALSE" | "");
        }
        if bits.find_descendant("Binary").is_some() {
            data.binary = true;
        }
        if let Some(scaled) = bits.find_descendant("Scaled") {
            data.scaled = true;
            if let Some(v) = scaled.attr("Step").and_then(parse_f64) {
                data.step = v;
            }
            if let Some(v) = scaled.attr("Offset").and_then(parse_f64) {
                data.offset = v;
            }
            if let Some(v) = scaled.attr("DivideBy").and_then(parse_f64) {
                data.divideby = v;
            }
            if let Some(v) = scaled.attr("Format") {
                data.format = v.to_string();
            }
            if let Some(v) = scaled.attr("Unit") {
                data.unit = v.to_string();
            }
        }
    }
    data
}

fn kw_value(parent: &Element) -> (Option<u32>, Option<u32>) {
    let kw1 = parent
        .child("KW1")
        .and_then(|el| el.attr("Value"))
        .and_then(parse_int_auto)
        .map(|v| v as u32);
    let kw2 = parent
        .child("KW2")
        .and_then(|el| el.attr("Value"))
        .and_then(parse_int_auto)
        .map(|v| v as u32);
    (kw1, kw2)
}

fn parse_meta(root: &Element) -> EcuMeta {
    let mut meta = EcuMeta::default();
    let Some(target) = root.child("Target") else {
        return meta;
    };
    meta.name = target.attr("Name").unwrap_or("").to_string();
    if let Some(idents) = target.child("AutoIdents") {
        for ai in idents.children_named("AutoIdent") {
            meta.autoidents.push(AutoIdent {
                diag_version: ai.attr("DiagVersion").unwrap_or("").to_string(),
                supplier: ai.attr("Supplier").unwrap_or("").to_string(),
                soft: ai.attr("Soft").unwrap_or("").to_string(),
                version: ai.attr("Version").unwrap_or("").to_string(),
            });
        }
    }
    if let Some(projects) = target.child("Projects") {
        meta.projects = projects.children.iter().map(|c| c.name.clone()).collect();
    }
    if let Some(function) = target.child("Function") {
        meta.func_name = function.attr("Name").unwrap_or("").to_string();
        meta.func_addr = function
            .attr("Address")
            .and_then(parse_int_auto)
            .map(|v| v as u32);
    }
    if let Some(can) = target.child("CAN") {
        meta.protocol = "CAN".to_string();
        meta.baudrate = can
            .attr("BaudRate")
            .and_then(|v| v.trim().parse::<u32>().ok());
        let can_id = |wrap: &str| -> Option<u32> {
            can.child(wrap)
                .and_then(|w| w.child("CANId"))
                .and_then(|id| id.attr("Value"))
                .and_then(parse_int_auto)
                .map(|v| v as u32)
        };
        meta.send_id = can_id("SendId");
        meta.recv_id = can_id("ReceiveId");
    }
    if let Some(k) = target.child("K") {
        if let Some(kwp) = k.child("KWP") {
            meta.protocol = "KWP2000".to_string();
            if let Some(fastinit) = kwp.child("FastInit") {
                meta.fastinit = true;
                let (kw1, kw2) = kw_value(fastinit);
                meta.kw1 = kw1;
                meta.kw2 = kw2;
            } else if let Some(iso8) = kwp.child("ISO8") {
                let (kw1, kw2) = kw_value(iso8);
                meta.kw1 = kw1;
                meta.kw2 = kw2;
            }
        } else if let Some(iso8) = k.child("ISO8") {
            meta.protocol = "ISO8".to_string();
            let (kw1, kw2) = kw_value(iso8);
            meta.kw1 = kw1;
            meta.kw2 = kw2;
        }
    }
    meta
}

impl EcuDatabase {
    /// Parse one ddt4all ECU XML document.
    pub fn parse(input: &str) -> Result<Self> {
        let root = xml::parse(input)?;
        let mut db = EcuDatabase {
            meta: parse_meta(&root),
            ..EcuDatabase::default()
        };
        db.devices = root
            .find_all("Device")
            .iter()
            .map(|d| d.attr("Name").unwrap_or("").to_string())
            .collect();
        for requests in root.find_all("Requests") {
            if let Some(endian) = requests.attr("Endian").and_then(Endian::from_ddt) {
                db.endianness = endian;
            }
            for request in requests.children_named("Request") {
                db.requests.push(parse_request(request));
            }
        }
        for data_el in root.find_all("Data") {
            let data = parse_data(data_el);
            if !db.data.iter().any(|d| d.name == data.name) {
                db.data.push(data);
            }
        }
        Ok(db)
    }

    pub fn data_by_name(&self, name: &str) -> Option<&EcuDataDef> {
        self.data.iter().find(|d| d.name == name)
    }

    pub fn request_by_name(&self, name: &str) -> Option<&EcuRequestDef> {
        self.requests
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
    }

    /// Join a request's received items with their data definitions and
    /// convert byte-aligned fields to live-data signals. Conversion
    /// assumes the standard `0x22` positive-response layout
    /// (SID + DID = 3 header bytes before the data record).
    pub fn resolve_request<'a>(
        &'a self,
        request: &'a EcuRequestDef,
    ) -> Vec<ResolvedSignal<'a>> {
        let did = request.read_did();
        let mut out = Vec::new();
        for item in &request.received_items {
            let Some(data) = self.data_by_name(&item.name) else {
                continue;
            };
            let signal = did.and_then(|did| {
                if data.bytes_ascii || item.bit_offset != 0 || data.bitscount % 8 != 0 {
                    return None;
                }
                // FirstByte is 1-based over the response stream; data
                // starts after SID + DID (3 bytes) in a 0x22 response.
                let byte_offset = item.first_byte.checked_sub(1 + 3)?;
                Some(SignalDef {
                    did,
                    name: &data.name,
                    unit: &data.unit,
                    byte_offset,
                    byte_length: data.bytescount,
                    signed: data.signed,
                    endian: item.endian.unwrap_or(self.endianness),
                    scale: data.scale(),
                    offset: data.signal_offset(),
                })
            });
            out.push(ResolvedSignal {
                data,
                item,
                signal,
            });
        }
        out
    }

    /// Sub-byte live signals of one `0x22` request (the complement of
    /// [`request_signals`](Self::request_signals)): fields whose bit
    /// offset or length is not byte-aligned.
    pub fn request_bit_signals(&self, request: &EcuRequestDef) -> Vec<BitSignalDef<'_>> {
        let Some(did) = request.read_did() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in &request.received_items {
            if item.first_byte <= 3 {
                continue;
            }
            let Some(data) = self.data_by_name(&item.name) else {
                continue;
            };
            if data.bytes_ascii {
                continue;
            }
            let aligned = item.bit_offset % 8 == 0 && data.bitscount % 8 == 0;
            if aligned {
                continue;
            }
            out.push(BitSignalDef {
                did,
                name: &data.name,
                unit: &data.unit,
                bit_offset: (item.first_byte - 1 - 3) * 8 + item.bit_offset,
                bit_length: data.bitscount,
                signed: data.signed,
                endian: item.endian.unwrap_or(self.endianness),
                scale: data.scale(),
                offset: data.signal_offset(),
            });
        }
        out
    }

    /// Byte-aligned live signals of one request, ready for
    /// [`crate::signals::read_live_signals`].
    pub fn request_signals<'a>(
        &'a self,
        request: &'a EcuRequestDef,
    ) -> Vec<SignalDef<'a>> {
        self.resolve_request(request)
            .into_iter()
            .filter_map(|resolved| resolved.signal)
            .collect()
    }

    /// Requests classified as service/routine candidates: sent template
    /// starts with RoutineControl (`0x31`), in file order.
    pub fn service_requests(&self) -> Vec<ImportedServiceRequest<'_>> {
        self.requests
            .iter()
            .filter(|request| request.sent_bytes.first() == Some(&0x31))
            .map(|request| ImportedServiceRequest {
                routine_id: routine_id_of(request),
                category: service_category(&request.name),
                request,
            })
            .collect()
    }

    /// First request (file order) that reads a DID and resolves to at
    /// least one live signal.
    pub fn first_live_request(&self) -> Option<&EcuRequestDef> {
        self.requests.iter().find(|request| {
            request.read_did().is_some()
                && self
                    .resolve_request(request)
                    .iter()
                    .any(|resolved| resolved.signal.is_some())
        })
    }

    /// Build the on-wire payload for a request: the `SentBytes` template
    /// with every sent data item's field zero-filled (v1 takes no user
    /// input values), extended when items reach past the template.
    pub fn build_sent_payload(&self, request: &EcuRequestDef) -> Vec<u8> {
        let mut buf = request.sent_bytes.clone();
        for item in &request.sent_items {
            let Some(data) = self.data_by_name(&item.name) else {
                continue;
            };
            let start = item.first_byte.saturating_sub(1);
            let end = start + data.bytescount.max(1);
            if buf.len() < end {
                buf.resize(end, 0);
            }
            for byte in &mut buf[start..end] {
                *byte = 0;
            }
        }
        buf
    }

    /// Decode a response payload against a request's received items:
    /// scaled values, list labels and ASCII strings; out-of-range or
    /// unknown fields yield `raw_value: None` with empty text.
    pub fn decode_received(
        &self,
        request: &EcuRequestDef,
        response: &[u8],
    ) -> Vec<DecodedItem> {
        request
            .received_items
            .iter()
            .map(|item| {
                let name = item.name.clone();
                let Some(data) = self.data_by_name(&item.name) else {
                    return DecodedItem {
                        name,
                        raw_value: None,
                        text: String::new(),
                    };
                };
                if item.first_byte == 0 {
                    return DecodedItem {
                        name,
                        raw_value: None,
                        text: String::new(),
                    };
                }
                let start = item.first_byte - 1;
                let field = response.get(start..start + data.bytescount.max(1));
                if data.bytes_ascii {
                    let text = field
                        .map(|bytes| {
                            String::from_utf8_lossy(bytes)
                                .trim_matches('\0')
                                .trim()
                                .to_string()
                        })
                        .unwrap_or_default();
                    return DecodedItem {
                        name,
                        raw_value: None,
                        text,
                    };
                }
                let Some(field) = field else {
                    return DecodedItem {
                        name,
                        raw_value: None,
                        text: String::new(),
                    };
                };
                let endian = item.endian.unwrap_or(self.endianness);
                let mut raw: u64 = 0;
                match endian {
                    Endian::Big => {
                        for b in field {
                            raw = (raw << 8) | *b as u64;
                        }
                    }
                    Endian::Little => {
                        for b in field.iter().rev() {
                            raw = (raw << 8) | *b as u64;
                        }
                    }
                }
                let raw_value: i64 = if data.signed && data.bytescount <= 8 {
                    let shift = 64 - (data.bytescount as u32) * 8;
                    ((raw << shift) as i64) >> shift
                } else {
                    raw as i64
                };
                let text = if let Some((_, label)) =
                    data.lists.iter().find(|(value, _)| *value == raw_value)
                {
                    label.clone()
                } else if data.scaled && data.divideby != 0.0 {
                    let value =
                        (raw_value as f64 * data.step + data.offset) / data.divideby;
                    let formatted = fmt_value(value);
                    if data.unit.is_empty() {
                        formatted
                    } else {
                        format!("{formatted} {}", data.unit)
                    }
                } else {
                    let raw_text = raw_value.to_string();
                    if data.unit.is_empty() {
                        raw_text
                    } else {
                        format!("{raw_text} {}", data.unit)
                    }
                };
                DecodedItem {
                    name,
                    raw_value: Some(raw_value),
                    text,
                }
            })
            .collect()
    }
}

/// One imported request classified as a service/routine candidate
/// (its sent template starts with RoutineControl `0x31`).
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedServiceRequest<'a> {
    pub request: &'a EcuRequestDef,
    /// Routine id from the sent template (`31 <sub> <rid_hi> <rid_lo>`).
    pub routine_id: Option<u16>,
    /// Coarse workshop category derived from the request name.
    pub category: &'static str,
}

/// Coarse workshop category derived from a routine request name.
pub fn service_category(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if n.contains("dpf") || n.contains("regener") {
        "dpf"
    } else if n.contains("epb") || n.contains("parking") {
        "epb"
    } else if n.contains("throttle") {
        "throttle"
    } else if n.contains("injector") {
        "injector"
    } else if n.contains("oil") || n.contains("service") {
        "service"
    } else if n.contains("learn") || n.contains("adapt") {
        "adaptation"
    } else if n.contains("reset") {
        "reset"
    } else {
        "routine"
    }
}

/// RoutineControl subfunction selection for [`run_service_request`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceAction {
    /// Send the request exactly as templated in the ECU file.
    Template,
    Start,
    Stop,
    Results,
}

impl ServiceAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "template" | "asis" | "as-is" => Some(ServiceAction::Template),
            "start" | "run" => Some(ServiceAction::Start),
            "stop" | "finish" => Some(ServiceAction::Stop),
            "results" | "status" | "poll" => Some(ServiceAction::Results),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ServiceAction::Template => "template",
            ServiceAction::Start => "start",
            ServiceAction::Stop => "stop",
            ServiceAction::Results => "results",
        }
    }

    fn subfunction(self) -> Option<u8> {
        match self {
            ServiceAction::Template => None,
            ServiceAction::Start => Some(0x01),
            ServiceAction::Stop => Some(0x02),
            ServiceAction::Results => Some(0x03),
        }
    }
}

/// Unified-catalog action mapping: the built-in guided `Run` flow maps to
/// the imported template as-is; the single-step actions map 1:1.
impl From<crate::functions::FunctionAction> for ServiceAction {
    fn from(action: crate::functions::FunctionAction) -> Self {
        match action {
            crate::functions::FunctionAction::Run => ServiceAction::Template,
            crate::functions::FunctionAction::Start => ServiceAction::Start,
            crate::functions::FunctionAction::Stop => ServiceAction::Stop,
            crate::functions::FunctionAction::Status => ServiceAction::Results,
        }
    }
}

/// Simulate one read-only `0x22` DID request against a synthetic one-request
/// imported ECU database for `send_id`/`recv_id` using [`ImportedTransport`]
/// and [`UdsClient`] in `SafetyMode::Simulation`.
///
/// Returns the raw DID record bytes (non-empty on success; an unknown DID
/// yields simulator NRC 0x31). Useful for smoke-testing parsed DID catalogs
/// (Nexon TDS20, PSA e-CMP live DIDs, Pacifica) without hardware.
pub fn simulate_read_did(send_id: u32, recv_id: u32, did: u16) -> Result<Vec<u8>> {
    let json_text = format!(
        r#"{{"endian":"Big","ecuname":"SIM_DID","obd":{{"protocol":"CAN","send_id":"{:X}","recv_id":"{:X}"}},"devices":[],"requests":[{{"name":"ReadDid","sentbytes":"22 {:02X} {:02X}","receivebyte_dataitems":{{"Value":{{"firstbyte":3}}}}}}],"data":{{"Value":{{"bitscount":8,"bytescount":1}}}}}}"#,
        send_id,
        recv_id,
        (did >> 8) & 0xFF,
        did & 0xFF
    );
    let db = EcuDatabase::parse_json(&json_text)?;
    let mut transport = ImportedTransport::new(db);
    let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
    client.set_response_id(send_id, recv_id);
    client.read_did(send_id, did)
}

/// Result of executing one imported request through the guided flow.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedRun {
    pub request_name: String,
    pub routine_id: Option<u16>,
    pub action: ServiceAction,
    pub response: Vec<u8>,
    /// Routine status byte (response[4]) for `0x71` echoes, else 0.
    pub status: u8,
    pub items: Vec<DecodedItem>,
}

fn routine_id_of(request: &EcuRequestDef) -> Option<u16> {
    if request.sent_bytes.len() >= 4 && request.sent_bytes[0] == 0x31 {
        Some(u16::from_be_bytes([
            request.sent_bytes[2],
            request.sent_bytes[3],
        ]))
    } else {
        None
    }
}

/// Execute one imported request end-to-end, mirroring the guided
/// service-function catalog: in simulation mode the runner first enters
/// the extended session and unlocks SecurityAccess level 1, then sends
/// the built payload (RoutineControl subfunction rewritten for
/// start/stop/results actions). In real mode the request goes straight
/// to the core safety gate, which blocks write services before the bus.
pub fn run_service_request<T: Transport>(
    client: &mut UdsClient<T>,
    db: &EcuDatabase,
    request: &EcuRequestDef,
    request_id: u32,
    action: ServiceAction,
) -> Result<ImportedRun> {
    if matches!(client.mode(), SafetyMode::Simulation | SafetyMode::RealWrite) {
        client.diagnostic_session_control(request_id, SESSION_EXTENDED)?;
        client.security_access_auto(request_id, 0x01)?;
    }
    let mut payload = db.build_sent_payload(request);
    if payload.is_empty() {
        return Err(Error::Protocol(format!(
            "request '{}' has no send bytes",
            request.name
        )));
    }
    if let Some(sub) = action.subfunction() {
        if payload[0] == 0x31 && payload.len() > 1 {
            payload[1] = sub;
        }
    }
    let (_, response) = client.request_with_id(request_id, &payload)?;
    let items = db.decode_received(request, &response);
    let status = if response.len() >= 5 && response[0] == 0x71 {
        response[4]
    } else {
        0
    };
    Ok(ImportedRun {
        request_name: request.name.clone(),
        routine_id: routine_id_of(request),
        action,
        response,
        status,
        items,
    })
}

/// One decoded received field of a request response.
#[derive(Clone, Debug, PartialEq)]
pub struct DecodedItem {
    pub name: String,
    pub raw_value: Option<i64>,
    pub text: String,
}

fn fmt_value(v: f64) -> String {
    if !v.is_finite() {
        return "null".into();
    }
    let mut s = format!("{v:.3}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

fn jstr(value: Option<&Json>) -> Option<&str> {
    value.and_then(Json::as_str)
}

fn jnum(value: Option<&Json>) -> Option<f64> {
    value.and_then(Json::as_f64)
}

fn jbool(value: Option<&Json>) -> bool {
    matches!(value, Some(Json::Bool(true)))
}

/// CAN/function/KW ids in ddt4all JSON are hex strings ("7E0") or numbers.
fn jhex_id(value: Option<&Json>) -> Option<u32> {
    match value {
        Some(Json::Number(n)) if *n >= 0.0 => Some(*n as u32),
        Some(Json::String(s)) => {
            let s = s.trim();
            let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s);
            u32::from_str_radix(hex, 16).ok()
        }
        _ => None,
    }
}

fn jdec_u32(value: Option<&Json>) -> Option<u32> {
    match value {
        Some(Json::Number(n)) if *n >= 0.0 => Some(*n as u32),
        Some(Json::String(s)) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn jstring_or_number(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(s)) => s.clone(),
        Some(Json::Number(n)) => {
            if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        _ => String::new(),
    }
}

fn json_data_items(value: Option<&Json>) -> Vec<DataItemDef> {
    let Some(entries) = value.and_then(Json::as_object) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|(name, item)| DataItemDef {
            name: name.clone(),
            first_byte: jnum(item.get("firstbyte")).unwrap_or(0.0) as usize,
            bit_offset: jnum(item.get("bitoffset")).unwrap_or(0.0) as usize,
            endian: jstr(item.get("endian")).and_then(Endian::from_ddt),
            is_ref: jbool(item.get("ref")),
        })
        .collect()
}

fn json_request(value: &Json, fallback_name: Option<&str>) -> EcuRequestDef {
    let raw_sent = jstr(value.get("sentbytes")).unwrap_or("").trim().to_string();
    EcuRequestDef {
        name: jstr(value.get("name"))
            .or(fallback_name)
            .unwrap_or("")
            .to_string(),
        manual_send: jbool(value.get("manualsend")),
        shift_bytes_count: jnum(value.get("shiftbytescount")).unwrap_or(0.0) as usize,
        reply_bytes: jstr(value.get("replybytes")).unwrap_or("").to_string(),
        min_bytes: jnum(value.get("minbytes")).map(|n| n as usize),
        sent_bytes_raw: raw_sent.clone(),
        sent_bytes: parse_hex_bytes(&raw_sent),
        sent_items: json_data_items(value.get("sendbyte_dataitems")),
        received_items: json_data_items(value.get("receivebyte_dataitems")),
        denied_access: value
            .get("deny_sds")
            .and_then(Json::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|i| i.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn json_data(name: &str, value: &Json) -> EcuDataDef {
    let mut data = EcuDataDef {
        name: name.to_string(),
        description: jstr(value.get("description")).unwrap_or("").to_string(),
        comment: jstr(value.get("comment")).unwrap_or("").to_string(),
        unit: jstr(value.get("unit")).unwrap_or("").to_string(),
        byte_oriented: jbool(value.get("byte")),
        bytescount: 1,
        bitscount: 8,
        bytes_ascii: jbool(value.get("bytesascii")),
        binary: jbool(value.get("binary")),
        signed: jbool(value.get("signed")),
        scaled: jbool(value.get("scaled")),
        step: 1.0,
        offset: 0.0,
        divideby: 1.0,
        format: jstr(value.get("format")).unwrap_or("").to_string(),
        lists: Vec::new(),
    };
    if let Some(n) = jnum(value.get("bytescount")) {
        if n > 0.0 {
            data.bytescount = n as usize;
        }
    }
    if let Some(n) = jnum(value.get("bitscount")) {
        if n > 0.0 {
            data.bitscount = n as usize;
        }
    }
    if let Some(n) = jnum(value.get("step")) {
        data.step = n;
    }
    if let Some(n) = jnum(value.get("offset")) {
        data.offset = n;
    }
    if let Some(n) = jnum(value.get("divideby")) {
        data.divideby = n;
    }
    if let Some(entries) = value.get("lists").and_then(Json::as_object) {
        for (key, label) in entries {
            if let Ok(raw) = key.trim().parse::<i64>() {
                data.lists
                    .push((raw, label.as_str().unwrap_or("").to_string()));
            }
        }
    }
    data
}

impl EcuDatabase {
    /// Parse one ddt4all JSON ECU document (the `ecu.zip` internal format).
    pub fn parse_json(input: &str) -> Result<Self> {
        let value = json::parse(input)?;
        Self::from_json(&value)
    }

    /// Build a database from an already-parsed JSON value.
    pub fn from_json(root: &Json) -> Result<Self> {
        if root.as_object().is_none() {
            return Err(Error::Protocol(
                "ddt4all JSON root must be an object".into(),
            ));
        }
        let mut db = EcuDatabase::default();
        if let Some(endian) = jstr(root.get("endian")).and_then(Endian::from_ddt) {
            db.endianness = endian;
        }
        db.meta.name = jstr(root.get("ecuname")).unwrap_or("").to_string();
        if let Some(obd) = root.get("obd") {
            db.meta.protocol = jstr(obd.get("protocol")).unwrap_or("").to_string();
            db.meta.send_id = jhex_id(obd.get("send_id"));
            db.meta.recv_id = jhex_id(obd.get("recv_id"));
            db.meta.baudrate = jdec_u32(obd.get("baudrate"));
            db.meta.func_addr = jhex_id(obd.get("funcaddr"));
            db.meta.func_name = jstr(obd.get("funcname")).unwrap_or("").to_string();
            db.meta.fastinit = jbool(obd.get("fastinit"));
            db.meta.kw1 = jhex_id(obd.get("kw1"));
            db.meta.kw2 = jhex_id(obd.get("kw2"));
        }
        if let Some(items) = root.get("autoidents").and_then(Json::as_array) {
            for item in items {
                db.meta.autoidents.push(AutoIdent {
                    diag_version: jstring_or_number(
                        item.get("diagversion").or_else(|| item.get("diag_version")),
                    ),
                    supplier: jstring_or_number(item.get("supplier")),
                    soft: jstring_or_number(item.get("soft")),
                    version: jstring_or_number(item.get("version")),
                });
            }
        }
        if let Some(items) = root.get("devices").and_then(Json::as_array) {
            db.devices = items
                .iter()
                .map(|d| jstr(d.get("name")).unwrap_or("").to_string())
                .collect();
        }
        match root.get("requests") {
            Some(Json::Array(items)) => {
                db.requests = items.iter().map(|r| json_request(r, None)).collect();
            }
            Some(Json::Object(entries)) => {
                db.requests = entries
                    .iter()
                    .map(|(name, r)| json_request(r, Some(name)))
                    .collect();
            }
            _ => {}
        }
        match root.get("data") {
            Some(Json::Object(entries)) => {
                db.data = entries.iter().map(|(name, d)| json_data(name, d)).collect();
            }
            Some(Json::Array(items)) => {
                db.data = items
                    .iter()
                    .map(|d| {
                        let name = jstr(d.get("name")).unwrap_or("").to_string();
                        json_data(&name, d)
                    })
                    .collect();
            }
            _ => {}
        }
        Ok(db)
    }
}

/// Synthetic field bytes for one received data item: ASCII definitions
/// spell a VIN-like string (or the item name), list definitions rotate
/// through their labels by tick, everything else is a deterministic
/// sign-magnitude-free raw pattern (`1 << (8*(n-1))`).
fn synth_field(data: &EcuDataDef, tick: u32, endian: Endian) -> Vec<u8> {
    let n = data.bytescount.max(1);
    if data.bytes_ascii {
        let text = if data.name.to_ascii_lowercase().contains("vin") {
            "VF112345678901234".to_string()
        } else {
            data.name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(n)
                .collect::<String>()
                .to_ascii_uppercase()
        };
        let mut out = text.into_bytes();
        out.resize(n, b' ');
        out.truncate(n);
        return out;
    }
    let raw: u64 = if !data.lists.is_empty() {
        data.lists[(tick as usize) % data.lists.len()].0 as u64
    } else if n >= 8 {
        1
    } else {
        1u64 << (8 * (n as u32 - 1))
    };
    let mut out = vec![0u8; n];
    for (i, byte) in out.iter_mut().enumerate() {
        let shift = match endian {
            Endian::Big => 8 * (n - 1 - i),
            Endian::Little => 8 * i,
        };
        *byte = ((raw >> shift) & 0xFF) as u8;
    }
    out
}

/// Simulator ECU generated from an imported ddt4all definition file:
/// answers DID reads and RoutineControl from the file's own requests
/// and data definitions (synthetic values, session/security gating like
/// the built-in simulator). Used when `--ecu-file` is given without a
/// real transport, so health/live/function flows execute the imported
/// definitions end-to-end in sim mode.
pub struct ImportedTransport {
    db: EcuDatabase,
    request_id: Option<u32>,
    response_id: Option<u32>,
    session: u8,
    unlocked: bool,
    seed_outstanding: bool,
    dtcs_cleared: bool,
    routines: Vec<(u16, u8)>,
    tick: u32,
    inbox: VecDeque<Frame>,
    rx: Reassembler,
    rx_active: bool,
    rx_fd: bool,
}

impl ImportedTransport {
    pub fn new(db: EcuDatabase) -> Self {
        Self::with_ids(db, None, None)
    }

    /// Build from an imported database with explicit CAN request/response
    /// overrides (e.g. resolved from `--request-id` / `--response-id`).
    pub fn with_ids(
        db: EcuDatabase,
        request_id: Option<u32>,
        response_id: Option<u32>,
    ) -> Self {
        ImportedTransport {
            db,
            request_id,
            response_id,
            session: SESSION_DEFAULT,
            unlocked: false,
            seed_outstanding: false,
            dtcs_cleared: false,
            routines: Vec::new(),
            tick: 0,
            inbox: VecDeque::new(),
            rx: Reassembler::new(),
            rx_active: false,
            rx_fd: false,
        }
    }

    fn recv_id(&self) -> u32 {
        self.response_id
            .or(self.db.meta.recv_id)
            .or_else(|| self.request_id.or(self.db.meta.send_id).map(|id| id + 8))
            .unwrap_or(0x7E8)
    }

    fn routine_status(&self, rid: u16) -> u8 {
        self.routines
            .iter()
            .find(|(id, _)| *id == rid)
            .map(|(_, s)| *s)
            .unwrap_or(0)
    }

    fn set_routine(&mut self, rid: u16, status: u8) {
        if let Some((_, s)) = self.routines.iter_mut().find(|(id, _)| *id == rid) {
            *s = status;
        } else {
            self.routines.push((rid, status));
        }
    }

    fn record_size(&self, request: &EcuRequestDef, header_len: usize) -> usize {
        let mut size = 0usize;
        for item in &request.received_items {
            if let Some(data) = self.db.data_by_name(&item.name) {
                let start = (item.first_byte.saturating_sub(1)).saturating_sub(header_len);
                size = size.max(start + data.bytescount.max(1));
            }
        }
        size
    }

    /// Overlay synthesized fields onto a data-area buffer (no header):
    /// `header_len` is the response header size (3 for 0x22, 4 for 0x31),
    /// item offsets are response-stream absolute (`firstbyte - 1`).
    fn overlay_fields(&self, request: &EcuRequestDef, buf: &mut [u8], header_len: usize) {
        for item in &request.received_items {
            if item.first_byte == 0 {
                continue;
            }
            let Some(data) = self.db.data_by_name(&item.name) else {
                continue;
            };
            let start = (item.first_byte - 1).saturating_sub(header_len);
            let field = synth_field(data, self.tick, item.endian.unwrap_or(self.db.endianness));
            if start + field.len() <= buf.len() {
                buf[start..start + field.len()].copy_from_slice(&field);
            }
        }
    }

    fn handle_payload(&mut self, payload: &[u8]) -> Result<Vec<u8>> {
        let sid = payload[0];
        let nrc = |code: u8| -> Vec<u8> { vec![0x7F, sid, code] };
        Ok(match sid {
            0x10 => {
                if payload.len() < 2 {
                    nrc(0x13)
                } else {
                    let sub = payload[1];
                    if sub == SESSION_DEFAULT || sub == SESSION_EXTENDED {
                        self.session = sub;
                        self.unlocked = false;
                        self.seed_outstanding = false;
                        vec![0x50, sub]
                    } else {
                        nrc(0x12)
                    }
                }
            }
            0x27 => {
                if self.session != SESSION_EXTENDED {
                    nrc(0x7F)
                } else {
                    match payload.get(1).copied() {
                        Some(0x01) => {
                            self.seed_outstanding = true;
                            self.unlocked = false;
                            let mut r = vec![0x67, 0x01];
                            r.extend_from_slice(&SIM_SEED);
                            r
                        }
                        Some(0x02) => {
                            if !self.seed_outstanding {
                                nrc(0x24)
                            } else if payload.get(2..) == Some(sim_key_for_seed(&SIM_SEED).as_slice()) {
                                self.seed_outstanding = false;
                                self.unlocked = true;
                                vec![0x67, 0x02]
                            } else {
                                nrc(0x35)
                            }
                        }
                        _ => nrc(0x12),
                    }
                }
            }
            0x3E => vec![0x7E, payload.get(1).copied().unwrap_or(0)],
            0x22 => {
                if payload.len() < 3 || !(payload.len() - 1).is_multiple_of(2) {
                    nrc(0x13)
                } else {
                    let mut resp = vec![0x62];
                    let mut failed = false;
                    for pair in payload[1..].as_chunks::<2>().0 {
                        let did = u16::from_be_bytes([pair[0], pair[1]]);
                        let found = self
                            .db
                            .requests
                            .iter()
                            .find(|r| r.read_did() == Some(did))
                            .cloned();
                        match found {
                            Some(req) => {
                                resp.extend_from_slice(pair);
                                let size = self.record_size(&req, 3);
                                let mut rec = vec![0u8; size];
                                self.overlay_fields(&req, &mut rec, 3);
                                resp.extend_from_slice(&rec);
                            }
                            None => {
                                failed = true;
                                break;
                            }
                        }
                    }
                    if failed {
                        nrc(0x31)
                    } else {
                        resp
                    }
                }
            }
            0x31 => {
                if self.session != SESSION_EXTENDED {
                    nrc(0x7F)
                } else if !self.unlocked {
                    nrc(0x33)
                } else if payload.len() < 4 {
                    nrc(0x13)
                } else {
                    let sub = payload[1];
                    let rid = u16::from_be_bytes([payload[2], payload[3]]);
                    let known = self
                        .db
                        .service_requests()
                        .iter()
                        .any(|s| s.routine_id == Some(rid));
                    if !known {
                        nrc(0x31)
                    } else {
                        let status = match sub {
                            0x01 => {
                                self.set_routine(rid, 1);
                                1
                            }
                            0x02 => {
                                self.set_routine(rid, 2);
                                2
                            }
                            0x03 => self.routine_status(rid),
                            _ => {
                                return Ok(nrc(0x12));
                            }
                        };
                        let req = self
                            .db
                            .requests
                            .iter()
                            .find(|r| routine_id_of(r) == Some(rid))
                            .cloned();
                        let mut resp = vec![0x71, sub, payload[2], payload[3], status];
                        if let Some(req) = req {
                            let size = self.record_size(&req, 4).max(1);
                            let mut rec = vec![0u8; size];
                            self.overlay_fields(&req, &mut rec, 4);
                            // Status slot at resp[4] stays authoritative;
                            // data area starts right after it.
                            resp.extend_from_slice(&rec[1..]);
                        }
                        resp
                    }
                }
            }
            0x19 => {
                let sub = payload.get(1).copied().unwrap_or(0);
                let codes: [&str; 2] = ["P0301", "P0171"];
                let dtc_index = |code: &str| codes.iter().position(|c| c.eq_ignore_ascii_case(code));
                match sub {
                    0x01 => {
                        let count = if self.dtcs_cleared { 0 } else { codes.len() };
                        let mut r = vec![0x59, 0x01, 0xFF, 0x01];
                        r.extend_from_slice(&(count as u16).to_be_bytes());
                        r
                    }
                    0x02 | 0x0A => {
                        let mut r = vec![0x59, sub, 0xFF];
                        if !self.dtcs_cleared || sub == 0x0A {
                            for code in codes {
                                if let Ok(enc) = crate::dtc::encode_uds(code, 0x2F) {
                                    r.extend_from_slice(&enc);
                                    r.push(if self.dtcs_cleared { 0x00 } else { 0x2F });
                                }
                            }
                        }
                        r
                    }
                    0x04 | 0x06 => {
                        if payload.len() < 6 {
                            nrc(0x13)
                        } else {
                            let code = crate::dtc::decode_uds(&payload[2..5])
                                .unwrap_or_default();
                            match dtc_index(&code) {
                                Some(idx) if !self.dtcs_cleared => {
                                    let record = payload[5];
                                    let mut r =
                                        vec![0x59, sub, payload[2], payload[3], payload[4], 0x2F, record];
                                    if sub == 0x04 {
                                        let load = 45u8 + (idx as u8) * 5;
                                        let coolant = 72u8 + (idx as u8) * 3 + 40;
                                        let rpm = ((1450u16 + (idx as u16) * 120) * 4).to_be_bytes();
                                        let speed = 42u8 + (idx as u8) * 4;
                                        r.push(4);
                                        r.extend_from_slice(&[0x01, 0x04, load]);
                                        r.extend_from_slice(&[0x01, 0x05, coolant]);
                                        r.extend_from_slice(&[0x01, 0x0C]);
                                        r.extend_from_slice(&rpm);
                                        r.extend_from_slice(&[0x01, 0x0D, speed]);
                                    } else {
                                        r.push(3 + idx as u8);
                                        r.push(15u8.saturating_sub(idx as u8));
                                        r.extend_from_slice(
                                            &(123456u32 + (idx as u32) * 1250).to_be_bytes(),
                                        );
                                        r.extend_from_slice(
                                            &(14100u16 - (idx as u16) * 150).to_be_bytes(),
                                        );
                                    }
                                    r
                                }
                                _ => nrc(0x31),
                            }
                        }
                    }
                    _ => nrc(0x12),
                }
            }
            0x14 => {
                self.dtcs_cleared = true;
                vec![0x54]
            }
            _ => nrc(0x11),
        })
    }

    fn respond(&mut self, payload: &[u8]) -> Result<()> {
        let response = self.handle_payload(payload)?;
        self.tick = self.tick.wrapping_add(1);
        let encoded = if self.rx_fd {
            crate::isotp::encode_frames_fd(&response)?
        } else {
            encode_frames(&response)?
        };
        self.rx_fd = false;
        let recv_id = self.recv_id();
        for data in encoded {
            self.inbox.push_back(Frame::standard(recv_id, data));
        }
        Ok(())
    }
}

impl Transport for ImportedTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        // Ignore tester-side ISO-TP Flow Control frames generated while
        // receiving a multi-frame response.
        if frame
            .data
            .first()
            .is_some_and(|b| (0x30..=0x32).contains(b))
        {
            return Ok(());
        }
        if let Some(send_id) = self.request_id.or(self.db.meta.send_id) {
            if frame.id != send_id && frame.id != 0x7DF {
                return Ok(());
            }
        }
        let Some(first) = frame.data.first().copied() else {
            return Ok(());
        };
        if frame.data.len() > 8
            || first == 0x00
            || (first >> 4 == 1 && frame.data.get(1) == Some(&0))
        {
            self.rx_fd = true;
        }
        match first >> 4 {
            0 => {
                let payload = decode_single_frame(&frame.data)?;
                if !payload.is_empty() {
                    self.respond(&payload)?;
                }
            }
            1 => match self.rx.push(&frame.data)? {
                Some(payload) => {
                    self.rx_active = false;
                    self.respond(&payload)?;
                }
                None => {
                    self.rx_active = true;
                    self.inbox.push_back(Frame::standard(
                        self.recv_id(),
                        encode_flow_control(0, 0, 0),
                    ));
                }
            },
            2 => {
                if let Some(payload) = self.rx.push(&frame.data)? {
                    self.rx_active = false;
                    self.respond(&payload)?;
                }
            }
            other => {
                return Err(Error::Protocol(format!(
                    "unexpected ISO-TP PCI on request {other:#x}"
                )))
            }
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inbox.pop_front())
    }
}

/// One indexed ECU definition file.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub file: String,
    pub ecu_name: String,
    pub send_id: Option<u32>,
    pub recv_id: Option<u32>,
    /// Normalized lookup keys (auto-ident fields + ECU name).
    pub keys: Vec<String>,
}

/// Part-number → ECU file index built by scanning a ddt4all data
/// directory. Keys come from each file's `<AutoIdent>` entries
/// (diag version, supplier, software, version) plus the ECU name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EcuIndex {
    pub entries: Vec<IndexEntry>,
    /// Files that failed to parse and were skipped.
    pub skipped: usize,
}

/// Normalize a part-number-like key for matching: uppercase, no spaces,
/// trailing zero padding removed.
pub fn normalize_key(raw: &str) -> String {
    raw.trim()
        .trim_matches('\0')
        .to_ascii_uppercase()
        .replace(' ', "")
        .trim_end_matches('0')
        .to_string()
}

fn is_ecu_index_metadata(path: &std::path::Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "projects.json"
            | "db.json"
            | "manifest.json"
            | "package.json"
            | "package-lock.json"
            | "tsconfig.json"
    )
}

fn collect_ecu_index_files(
    dir: &std::path::Path,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| Error::Io(format!("read ecu dir {}: {e}", dir.display())))?;
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io(format!("read ecu dir {}: {e}", dir.display())))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            let hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'));
            if !hidden {
                collect_ecu_index_files(&path, out)?;
            }
            continue;
        }
        if !meta.is_file() || is_ecu_index_metadata(&path) {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "json" || ext == "xml" {
            out.push(path);
        }
    }
    Ok(())
}

fn push_index_key(keys: &mut Vec<String>, raw: &str) {
    let key = normalize_key(raw);
    if !key.is_empty() && !keys.contains(&key) {
        keys.push(key);
    }
}

fn parse_psa_ecu_index(path: &std::path::Path, input: &str) -> Option<IndexEntry> {
    let root = json::parse(input).ok()?;
    let _ = root.as_object()?;
    let has_psa_shape = root.get("zones").is_some()
        || root.get("tx_id").is_some()
        || root.get("rx_id").is_some()
        || root.get("dtc_lookup").is_some();
    if !has_psa_shape {
        return None;
    }
    let name = jstr(root.get("name"))
        .or_else(|| jstr(root.get("ecuname")))
        .unwrap_or("")
        .trim()
        .to_string();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if name.is_empty() && stem.is_empty() && root.get("zones").is_none() {
        return None;
    }
    let mut keys = Vec::new();
    if !name.is_empty() {
        push_index_key(&mut keys, &name);
    }
    if !stem.is_empty() {
        push_index_key(&mut keys, stem);
    }
    let send_id = jhex_id(root.get("tx_id")).or_else(|| jhex_id(root.get("send_id")));
    let recv_id = jhex_id(root.get("rx_id")).or_else(|| jhex_id(root.get("recv_id")));
    Some(IndexEntry {
        file: path.to_string_lossy().into_owned(),
        ecu_name: if name.is_empty() { stem.to_string() } else { name },
        send_id,
        recv_id,
        keys,
    })
}

fn parse_ecu_index_entry(path: &std::path::Path, input: &str) -> Option<IndexEntry> {
    let trimmed = input.trim_start();
    if trimmed.starts_with('{') {
        if let Ok(db) = EcuDatabase::parse_json(input) {
            let meaningful = !db.meta.name.is_empty()
                || !db.meta.autoidents.is_empty()
                || !db.requests.is_empty()
                || !db.data.is_empty()
                || db.meta.send_id.is_some()
                || db.meta.recv_id.is_some();
            if meaningful {
                let mut keys: Vec<String> = Vec::new();
                for ai in &db.meta.autoidents {
                    push_index_key(&mut keys, &ai.diag_version);
                    push_index_key(&mut keys, &ai.supplier);
                    push_index_key(&mut keys, &ai.soft);
                    push_index_key(&mut keys, &ai.version);
                }
                push_index_key(&mut keys, &db.meta.name);
                return Some(IndexEntry {
                    file: path.to_string_lossy().into_owned(),
                    ecu_name: db.meta.name.clone(),
                    send_id: db.meta.send_id,
                    recv_id: db.meta.recv_id,
                    keys,
                });
            }
        }
        return parse_psa_ecu_index(path, input);
    }
    let db = EcuDatabase::parse(input).ok()?;
    let mut keys: Vec<String> = Vec::new();
    for ai in &db.meta.autoidents {
        push_index_key(&mut keys, &ai.diag_version);
        push_index_key(&mut keys, &ai.supplier);
        push_index_key(&mut keys, &ai.soft);
        push_index_key(&mut keys, &ai.version);
    }
    push_index_key(&mut keys, &db.meta.name);
    Some(IndexEntry {
        file: path.to_string_lossy().into_owned(),
        ecu_name: db.meta.name.clone(),
        send_id: db.meta.send_id,
        recv_id: db.meta.recv_id,
        keys,
    })
}

impl EcuIndex {
    /// Recursively scan `dir` for `*.json`/`*.xml` ECU definitions (ddt4all
    /// JSON/XML plus PyPSADiag ECU JSON metadata) and index them. Metadata
    /// manifests (`projects.json`, `db.json`, ...) and hidden directories
    /// (e.g. `.git`) are not indexed; malformed ECU files count in
    /// [`EcuIndex::skipped`].
    pub fn build(dir: &str) -> Result<Self> {
        let mut paths: Vec<std::path::PathBuf> = Vec::new();
        collect_ecu_index_files(std::path::Path::new(dir), &mut paths)?;
        paths.sort();
        let mut entries = Vec::new();
        let mut skipped = 0usize;
        for path in paths {
            let Ok(input) = std::fs::read_to_string(&path) else {
                skipped += 1;
                continue;
            };
            match parse_ecu_index_entry(&path, &input) {
                Some(entry) => entries.push(entry),
                None => skipped += 1,
            }
        }
        Ok(EcuIndex { entries, skipped })
    }

    /// First entry whose keys match any candidate (normalized).
    pub fn find(&self, candidates: &[String]) -> Option<&IndexEntry> {
        let wanted: Vec<String> = candidates
            .iter()
            .map(|c| normalize_key(c))
            .filter(|c| !c.is_empty())
            .collect();
        if wanted.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|e| e.keys.iter().any(|k| wanted.contains(k)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic but format-accurate ddt4all ECU file (see module docs).
    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ECU>
  <Target Name="EMS3125">
    <AutoIdents>
      <AutoIdent DiagVersion="0A" Supplier="Siemens" Soft="SW001" Version="1.2"/>
    </AutoIdents>
    <Projects><X52/><B98/></Projects>
    <Function Name="Injection" Address="16"/>
    <CAN BaudRate="500000">
      <SendId><CANId Value="1824"/></SendId>
      <ReceiveId><CANId Value="1848"/></ReceiveId>
    </CAN>
  </Target>
  <Requests Endian="Big">
    <Request Name="ReadEngineSpeed">
      <Sent><SentBytes>22 20 01</SentBytes></Sent>
      <Received MinBytes="5">
        <DataItem Name="EngineSpeed" FirstByte="4" BitOffset="0"/>
        <DataItem Name="CoolantTemp" FirstByte="6"/>
      </Received>
    </Request>
    <Request Name="ReadVin">
      <Sent><SentBytes>22F190</SentBytes></Sent>
      <Received><DataItem Name="Vin" FirstByte="4"/></Received>
    </Request>
    <Request Name="ReadGear">
      <Sent><SentBytes>22 20 10</SentBytes></Sent>
      <Received><DataItem Name="GearState" FirstByte="4" BitOffset="4"/></Received>
    </Request>
    <Data Name="EngineSpeed">
      <Description><![CDATA[Engine speed]]></Description>
      <Bits count="16"><Scaled Step="1" Offset="0" DivideBy="4" Format="%.0f" Unit="rpm"/></Bits>
    </Data>
    <Data Name="CoolantTemp">
      <Bytes count="1"/>
      <Bits count="8"><Scaled Step="1" Offset="-40" DivideBy="1" Unit="°C"/></Bits>
    </Data>
    <Data Name="Vin">
      <Bytes count="17" ascii="1"/>
    </Data>
    <Data Name="GearState">
      <List><Item Value="0" Text="Park"/><Item Value="1" Text="Drive"/></List>
      <Bits count="4"><Binary/></Bits>
    </Data>
  </Requests>
</ECU>"#;

    #[test]
    fn parses_meta_projects_autoidents_and_can_ids() {
        let db = EcuDatabase::parse(FIXTURE).unwrap();
        assert_eq!(db.meta.name, "EMS3125");
        assert_eq!(db.meta.protocol, "CAN");
        assert_eq!(db.meta.send_id, Some(0x720)); // decimal 1824
        assert_eq!(db.meta.recv_id, Some(0x738)); // decimal 1848
        assert_eq!(db.meta.baudrate, Some(500_000));
        assert_eq!(db.meta.func_name, "Injection");
        assert_eq!(db.meta.func_addr, Some(16));
        assert_eq!(db.meta.projects, vec!["X52".to_string(), "B98".to_string()]);
        assert_eq!(db.meta.autoidents.len(), 1);
        assert_eq!(db.meta.autoidents[0].supplier, "Siemens");
        assert_eq!(db.meta.autoidents[0].soft, "SW001");
        assert_eq!(db.endianness, Endian::Big);
        assert_eq!(db.requests.len(), 3);
        assert_eq!(db.data.len(), 4);
    }

    #[test]
    fn parses_data_definitions_scaling_lists_and_ascii() {
        let db = EcuDatabase::parse(FIXTURE).unwrap();
        let rpm = db.data_by_name("EngineSpeed").unwrap();
        assert_eq!(rpm.bitscount, 16);
        assert_eq!(rpm.bytescount, 2);
        assert!(rpm.scaled);
        assert_eq!(rpm.scale(), 0.25);
        assert_eq!(rpm.signal_offset(), 0.0);
        assert_eq!(rpm.unit, "rpm");
        assert_eq!(rpm.description, "Engine speed");

        let coolant = db.data_by_name("CoolantTemp").unwrap();
        assert!(coolant.byte_oriented);
        assert_eq!(coolant.bytescount, 1);
        assert_eq!(coolant.scale(), 1.0);
        assert_eq!(coolant.signal_offset(), -40.0);
        assert_eq!(coolant.unit, "°C");

        let vin = db.data_by_name("Vin").unwrap();
        assert!(vin.bytes_ascii);
        assert_eq!(vin.bytescount, 17);
        assert_eq!(vin.bitscount, 136);

        let gear = db.data_by_name("GearState").unwrap();
        assert!(gear.binary);
        assert_eq!(gear.bitscount, 4);
        assert_eq!(gear.bytescount, 1);
        assert_eq!(
            gear.lists,
            vec![(0, "Park".to_string()), (1, "Drive".to_string())]
        );
        // Unscaled definition keeps identity conversion.
        assert_eq!(gear.scale(), 1.0);
    }

    #[test]
    fn parses_requests_sent_bytes_items_and_did() {
        let db = EcuDatabase::parse(FIXTURE).unwrap();
        let req = db.request_by_name("readenginespeed").unwrap();
        assert_eq!(req.sent_bytes, vec![0x22, 0x20, 0x01]);
        assert_eq!(req.read_did(), Some(0x2001));
        assert_eq!(req.min_bytes, Some(5));
        assert_eq!(req.received_items.len(), 2);
        assert_eq!(req.received_items[0].name, "EngineSpeed");
        assert_eq!(req.received_items[0].first_byte, 4);
        assert_eq!(req.received_items[0].bit_offset, 0);
        let vin = db.request_by_name("ReadVin").unwrap();
        assert_eq!(vin.sent_bytes, vec![0x22, 0xF1, 0x90]);
        assert_eq!(vin.read_did(), Some(0xF190));
        assert!(db.request_by_name("nope").is_none());
    }

    #[test]
    fn resolve_request_maps_fields_to_live_signals() {
        let db = EcuDatabase::parse(FIXTURE).unwrap();
        let req = db.request_by_name("ReadEngineSpeed").unwrap();
        let resolved = db.resolve_request(req);
        assert_eq!(resolved.len(), 2);

        let rpm = resolved[0].signal.as_ref().expect("rpm is byte-aligned");
        assert_eq!(rpm.did, 0x2001);
        assert_eq!(rpm.name, "EngineSpeed");
        assert_eq!(rpm.unit, "rpm");
        assert_eq!(rpm.byte_offset, 0); // FirstByte 4 -> data offset 0
        assert_eq!(rpm.byte_length, 2);
        assert!(!rpm.signed);
        assert_eq!(rpm.scale, 0.25);
        assert_eq!(rpm.offset, 0.0);

        let coolant = resolved[1].signal.as_ref().expect("coolant signal");
        assert_eq!(coolant.byte_offset, 2); // FirstByte 6 -> data offset 2
        assert_eq!(coolant.byte_length, 1);
        assert_eq!(coolant.scale, 1.0);
        assert_eq!(coolant.offset, -40.0);

        // Decoding through the shared signal decoder works end-to-end.
        let record = [0x0C, 0x30, 0x81]; // rpm raw 3120 (/4=780), coolant 129-40=89
        let reading = crate::signals::decode_signal(rpm, &record).unwrap();
        assert_eq!(reading.value, 780.0);
        let reading = crate::signals::decode_signal(coolant, &record).unwrap();
        assert_eq!(reading.value, 89.0);

        // ASCII VIN definition is not a numeric live signal.
        let vin_req = db.request_by_name("ReadVin").unwrap();
        let resolved = db.resolve_request(vin_req);
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].data.name, "Vin");
        assert!(resolved[0].signal.is_none());

        // Sub-byte bit-field is not a byte-aligned live signal.
        let gear_req = db.request_by_name("ReadGear").unwrap();
        let resolved = db.resolve_request(gear_req);
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].signal.is_none());
    }

    #[test]
    fn kwp2000_meta_and_tolerant_defaults() {
        let kwp = r#"<ECU><Target Name="Sirius32">
          <K><KWP><FastInit><KW1 Value="128"/><KW2 Value="142"/></FastInit></KWP></K>
        </Target><Requests Endian="Little"><Request Name="ReadRpm">
          <Sent><SentBytes>21 04</SentBytes></Sent>
          <Received><DataItem Name="Rpm" FirstByte="3"/></Received>
        </Request>
        <Data Name="Rpm"><Bits count="16" signed="1"></Bits></Data>
        </Requests></ECU>"#;
        let db = EcuDatabase::parse(kwp).unwrap();
        assert_eq!(db.meta.name, "Sirius32");
        assert_eq!(db.meta.protocol, "KWP2000");
        assert_eq!(db.meta.kw1, Some(128));
        assert_eq!(db.meta.kw2, Some(142));
        assert!(db.meta.fastinit);
        assert_eq!(db.endianness, Endian::Little);
        let rpm = db.data_by_name("Rpm").unwrap();
        assert!(rpm.signed);
        // Not a 0x22 request: no DID, signals stay unresolved.
        let req = db.request_by_name("ReadRpm").unwrap();
        assert_eq!(req.read_did(), None);
        let resolved = db.resolve_request(req);
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].signal.is_none());

        // Missing Target/Requests tolerated with defaults.
        let empty = EcuDatabase::parse("<ECU/>").unwrap();
        assert_eq!(empty.meta.name, "");
        assert_eq!(empty.meta.protocol, "");
        assert!(empty.requests.is_empty() && empty.data.is_empty());

        assert!(EcuDatabase::parse("<ECU><Target>").is_err());
        assert!(EcuDatabase::parse("not xml").is_err());
    }

    /// Compact JSON fixture mirroring a real ecu.zip entry (internal
    /// ddt4all 3.x format: hex-string CAN ids, dict-shaped data/items).
    const JSON_FIXTURE: &str = r#"{
  "endian": "Big",
  "ecuname": "EMS312x_TEST",
  "obd": {"protocol": "CAN", "send_id": "7E0", "recv_id": "7E8",
          "baudrate": 500000, "funcaddr": "7A", "funcname": "Injection"},
  "autoidents": [{"diagversion": "68", "supplier": "001", "soft": "00DC", "version": "1000"}],
  "devices": [{"dtc": 1328, "dtctype": 0, "devicedata": {}, "name": "A/C Sensor"}],
  "requests": [{
    "name": "ReadEngineSpeed", "sentbytes": "22 20 01", "minbytes": 5,
    "sendbyte_dataitems": {"Session": {"firstbyte": 2}},
    "receivebyte_dataitems": {
      "EngineSpeed": {"firstbyte": 4, "ref": true},
      "CoolantTemp": {"firstbyte": 6}
    }
  }],
  "data": {
    "EngineSpeed": {"bitscount": 16, "bytescount": 2, "scaled": true,
                    "step": 1, "offset": 0, "divideby": 4, "unit": "rpm"},
    "CoolantTemp": {"bitscount": 8, "bytescount": 1, "scaled": true,
                    "step": 1, "offset": -40, "divideby": 1, "unit": "°C",
                    "lists": {"0": "off", "1": "on"}}
  }
}"#;

    #[test]
    fn parses_json_ecu_database() {
        let db = EcuDatabase::parse_json(JSON_FIXTURE).unwrap();
        assert_eq!(db.meta.name, "EMS312x_TEST");
        assert_eq!(db.meta.protocol, "CAN");
        assert_eq!(db.meta.send_id, Some(0x7E0)); // hex string "7E0"
        assert_eq!(db.meta.recv_id, Some(0x7E8));
        assert_eq!(db.meta.baudrate, Some(500_000));
        assert_eq!(db.meta.func_addr, Some(0x7A));
        assert_eq!(db.meta.func_name, "Injection");
        assert_eq!(db.endianness, Endian::Big);
        assert_eq!(db.meta.autoidents.len(), 1);
        assert_eq!(db.meta.autoidents[0].diag_version, "68");
        assert_eq!(db.meta.autoidents[0].soft, "00DC");
        assert_eq!(db.devices, vec!["A/C Sensor".to_string()]);

        let req = db.request_by_name("ReadEngineSpeed").unwrap();
        assert_eq!(req.sent_bytes, vec![0x22, 0x20, 0x01]);
        assert_eq!(req.read_did(), Some(0x2001));
        assert_eq!(req.min_bytes, Some(5));
        assert_eq!(req.sent_items.len(), 1);
        assert_eq!(req.sent_items[0].name, "Session");
        assert_eq!(req.received_items.len(), 2);
        assert!(req.received_items[0].is_ref);

        let rpm = db.data_by_name("EngineSpeed").unwrap();
        assert!(rpm.scaled);
        assert_eq!(rpm.scale(), 0.25);
        let coolant = db.data_by_name("CoolantTemp").unwrap();
        assert_eq!(coolant.signal_offset(), -40.0);
        assert_eq!(
            coolant.lists,
            vec![(0, "off".to_string()), (1, "on".to_string())]
        );

        let resolved = db.resolve_request(req);
        assert_eq!(resolved.len(), 2);
        let sig = resolved[0].signal.as_ref().expect("rpm signal");
        assert_eq!(sig.did, 0x2001);
        assert_eq!(sig.byte_offset, 0);
        assert_eq!(sig.byte_length, 2);
        assert_eq!(sig.scale, 0.25);
        let sig = resolved[1].signal.as_ref().expect("coolant signal");
        assert_eq!(sig.byte_offset, 2);
        assert_eq!(sig.offset, -40.0);
    }

    #[test]
    fn imported_request_signals_read_against_simulator() {
        use crate::brands::by_id;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;

        let db = EcuDatabase::parse_json(JSON_FIXTURE).unwrap();
        let req = db.request_by_name("ReadEngineSpeed").unwrap();
        let defs = db.request_signals(req);
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].did, 0x2001);
        assert_eq!(defs[0].name, "EngineSpeed");
        assert_eq!(defs[0].scale, 0.25);
        assert_eq!(defs[1].name, "CoolantTemp");
        assert_eq!(defs[1].offset, -40.0);

        let first = db.first_live_request().unwrap();
        assert_eq!(first.name, "ReadEngineSpeed");
        assert!(EcuDatabase::default().first_live_request().is_none());

        // End-to-end: the imported RPM definition decodes the simulator's
        // DID 0x2001 record (tick 0 -> 780 rpm).
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let refs: Vec<&SignalDef> = defs.iter().take(1).collect();
        let readings =
            crate::signals::read_live_signals(&mut client, brand.ecus[0].request_id, &refs)
                .unwrap();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].value, 780.0);
        assert_eq!(readings[0].text, "780 rpm");
    }

    fn make_data(name: &str, bytescount: usize, bitscount: usize) -> EcuDataDef {
        EcuDataDef {
            name: name.to_string(),
            description: String::new(),
            comment: String::new(),
            unit: String::new(),
            byte_oriented: false,
            bytescount,
            bitscount,
            bytes_ascii: false,
            binary: false,
            signed: false,
            scaled: false,
            step: 1.0,
            offset: 0.0,
            divideby: 1.0,
            format: String::new(),
            lists: Vec::new(),
        }
    }

    fn make_item(name: &str, first_byte: usize) -> DataItemDef {
        DataItemDef {
            name: name.to_string(),
            first_byte,
            bit_offset: 0,
            endian: None,
            is_ref: false,
        }
    }

    #[test]
    fn build_payload_zero_fills_sent_items_and_extends() {
        let mut db = EcuDatabase::default();
        db.data.push(make_data("SessionName", 1, 8));
        db.data.push(make_data("Wide", 2, 16));
        let req = EcuRequestDef {
            name: "StartDiagnosticSession".to_string(),
            sent_bytes: vec![0x10, 0xC0],
            sent_items: vec![make_item("SessionName", 2)],
            ..EcuRequestDef::default()
        };
        // Template byte at the item position is zero-filled (v1 inputs).
        assert_eq!(db.build_sent_payload(&req), vec![0x10, 0x00]);

        // Payload grows to cover items beyond the template.
        let req2 = EcuRequestDef {
            name: "Write".to_string(),
            sent_bytes: vec![0x22],
            sent_items: vec![make_item("Wide", 4)],
            ..EcuRequestDef::default()
        };
        assert_eq!(db.build_sent_payload(&req2), vec![0x22, 0, 0, 0, 0]);

        // Unknown data items are skipped, template untouched.
        let req3 = EcuRequestDef {
            name: "Read".to_string(),
            sent_bytes: vec![0x22, 0x20, 0x01],
            sent_items: vec![make_item("Missing", 2)],
            ..EcuRequestDef::default()
        };
        assert_eq!(db.build_sent_payload(&req3), vec![0x22, 0x20, 0x01]);
    }

    #[test]
    fn decode_received_scaled_list_ascii_and_out_of_range() {
        let mut db = EcuDatabase::default();
        let mut rpm = make_data("EngineSpeed", 2, 16);
        rpm.scaled = true;
        rpm.step = 1.0;
        rpm.divideby = 4.0;
        rpm.unit = "rpm".to_string();
        let mut gear = make_data("GearState", 1, 8);
        gear.lists = vec![(0, "Park".to_string()), (1, "Drive".to_string())];
        let mut vin = make_data("Vin", 17, 136);
        vin.bytes_ascii = true;
        db.data = vec![rpm, gear, vin];
        let req = EcuRequestDef {
            name: "Mixed".to_string(),
            received_items: vec![
                make_item("EngineSpeed", 4),
                make_item("GearState", 6),
                make_item("Vin", 7),
                make_item("EngineSpeed", 99),
                make_item("UnknownDef", 4),
            ],
            ..EcuRequestDef::default()
        };
        let mut response = vec![0x62, 0x20, 0x01, 0x0C, 0x30, 0x01];
        response.extend_from_slice(b"VF112345678901234");
        let decoded = db.decode_received(&req, &response);
        assert_eq!(decoded.len(), 5);
        assert_eq!(decoded[0].raw_value, Some(3120));
        assert_eq!(decoded[0].text, "780 rpm");
        assert_eq!(decoded[1].raw_value, Some(1));
        assert_eq!(decoded[1].text, "Drive");
        assert_eq!(decoded[2].raw_value, None);
        assert_eq!(decoded[2].text, "VF112345678901234");
        assert_eq!(decoded[3].raw_value, None);
        assert_eq!(decoded[3].text, "");
        assert_eq!(decoded[4].raw_value, None);
    }

    #[test]
    fn service_requests_classify_routines() {
        let json = r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},
        "devices":[],
        "requests":[
          {"name":"OilServiceReset","sentbytes":"31 01 FF 00","receivebyte_dataitems":{}},
          {"name":"DPFForcedRegeneration","sentbytes":"31 01 12 34","receivebyte_dataitems":{}},
          {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{}},
          {"name":"CustomRoutine","sentbytes":"31 02 AB CD","receivebyte_dataitems":{}}
        ],
        "data":{}}"#;
        let db = EcuDatabase::parse_json(json).unwrap();
        let services = db.service_requests();
        assert_eq!(services.len(), 3);
        assert_eq!(services[0].request.name, "OilServiceReset");
        assert_eq!(services[0].routine_id, Some(0xFF00));
        assert_eq!(services[0].category, "service");
        assert_eq!(services[1].request.name, "DPFForcedRegeneration");
        assert_eq!(services[1].routine_id, Some(0x1234));
        assert_eq!(services[1].category, "dpf");
        assert_eq!(services[2].request.name, "CustomRoutine");
        assert_eq!(services[2].routine_id, Some(0xABCD));
        assert_eq!(services[2].category, "routine");
        assert!(EcuDatabase::default().service_requests().is_empty());
    }

    #[test]
    fn imported_routine_runs_end_to_end_with_guided_prep() {
        use crate::brands::by_id;
        use crate::sim::MockTransport;
        use crate::transport::SafetyMode;
        use crate::uds::UdsClient;

        let json = r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},
        "devices":[],
        "requests":[
          {"name":"OilReset","sentbytes":"31 01 FF 00","receivebyte_dataitems":{"Status":{"firstbyte":5}}},
          {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}
        ],
        "data":{
          "Status":{"bitscount":8,"bytescount":1},
          "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}
        }}"#;
        let db = EcuDatabase::parse_json(json).unwrap();
        let brand = by_id("renault").unwrap();
        let req_id = brand.ecus[0].request_id;

        // Guided prep (extended session + SecurityAccess) happens inside
        // the runner in sim mode, so the routine simply works.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = db.request_by_name("OilReset").unwrap();
        let run = run_service_request(&mut client, &db, req, req_id, ServiceAction::Template).unwrap();
        assert_eq!(run.request_name, "OilReset");
        assert_eq!(run.routine_id, Some(0xFF00));
        assert_eq!(run.response, vec![0x71, 0x01, 0xFF, 0x00, 0x01]);
        assert_eq!(run.status, 1);
        assert_eq!(run.items.len(), 1);
        assert_eq!(run.items[0].raw_value, Some(1));

        // Action override rewrites the RoutineControl subfunction byte.
        let stopped = run_service_request(&mut client, &db, req, req_id, ServiceAction::Stop).unwrap();
        assert_eq!(stopped.action, ServiceAction::Stop);
        assert_eq!(stopped.response, vec![0x71, 0x02, 0xFF, 0x00, 0x02]);
        assert_eq!(stopped.status, 2);
        let results = run_service_request(&mut client, &db, req, req_id, ServiceAction::Results).unwrap();
        assert_eq!(results.response, vec![0x71, 0x03, 0xFF, 0x00, 0x02]);
        assert_eq!(ServiceAction::parse("START"), Some(ServiceAction::Start));
        assert_eq!(ServiceAction::parse("template"), Some(ServiceAction::Template));
        assert_eq!(ServiceAction::parse("bogus"), None);

        // A plain read request also flows through the same runner; prep
        // consumes 3 simulator ticks, so RPM reads 780 + 3*15 = 825.
        let read_req = db.request_by_name("ReadEngineSpeed").unwrap();
        let run = run_service_request(&mut client, &db, read_req, req_id, ServiceAction::Template).unwrap();
        assert_eq!(run.routine_id, None);
        assert_eq!(run.status, 0);
        assert_eq!(run.items[0].text, "825 rpm");

        // Real-vehicle read-only mode blocks the routine before the bus.
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        match run_service_request(&mut client, &db, req, req_id, ServiceAction::Template) {
            Err(crate::transport::Error::Blocked(_)) => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        assert_eq!(client.read_vin(req_id).unwrap(), brand.vin);
    }

    #[test]
    fn function_action_maps_to_service_action() {
        use crate::functions::FunctionAction;
        assert_eq!(
            ServiceAction::from(FunctionAction::Run),
            ServiceAction::Template
        );
        assert_eq!(
            ServiceAction::from(FunctionAction::Start),
            ServiceAction::Start
        );
        assert_eq!(
            ServiceAction::from(FunctionAction::Stop),
            ServiceAction::Stop
        );
        assert_eq!(
            ServiceAction::from(FunctionAction::Status),
            ServiceAction::Results
        );
    }

    const TRANSPORT_FIXTURE: &str = r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],
    "requests":[
      {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4},"CoolantTemp":{"firstbyte":6}}},
      {"name":"OilReset","sentbytes":"31 01 FF 00","receivebyte_dataitems":{"Status":{"firstbyte":5}}},
      {"name":"ReadVin","sentbytes":"22 F1 90","receivebyte_dataitems":{"Vin":{"firstbyte":4}}}
    ],
    "data":{
      "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
      "CoolantTemp":{"bitscount":8,"bytescount":1,"scaled":true,"step":1,"offset":-40,"divideby":1,"unit":"°C"},
      "Status":{"bitscount":8,"bytescount":1},
      "Vin":{"bitscount":136,"bytescount":17,"bytesascii":true}
    }}"#;

    #[test]
    fn imported_transport_answers_reads_and_routines() {
        let db = EcuDatabase::parse_json(TRANSPORT_FIXTURE).unwrap();
        let mut transport = ImportedTransport::new(db);
        let mut client = UdsClient::new(&mut transport, crate::transport::SafetyMode::Simulation);
        let req = 0x7E0;

        // DID reads synthesized from definitions (tick 0 patterns).
        let record = client.read_did(req, 0x2001).unwrap();
        assert_eq!(record, vec![0x01, 0x00, 0x01]);
        let vin = client.read_did(req, 0xF190).unwrap();
        assert_eq!(vin, b"VF112345678901234".to_vec());

        // Unknown DID -> NRC 0x31; wrong CAN id -> silence -> timeout.
        assert_eq!(
            client.read_did(req, 0x9999),
            Err(crate::transport::Error::Nrc { service: 0x22, code: 0x31 })
        );
        assert_eq!(
            client.read_did(0x7E1, 0x2001),
            Err(crate::transport::Error::Timeout)
        );

        // Guided routine flow: session + security (simulator key), then
        // start/results/stop status transitions from the state machine.
        client
            .diagnostic_session_control(req, crate::sim::SESSION_EXTENDED)
            .unwrap();
        client
            .security_access(req, 0x01, crate::sim::sim_key_for_seed)
            .unwrap();
        assert_eq!(client.start_routine(req, 0xFF00).unwrap(), vec![0x01]);
        assert_eq!(client.routine_results(req, 0xFF00).unwrap(), vec![0x01]);
        assert_eq!(client.stop_routine(req, 0xFF00).unwrap(), vec![0x02]);
    }

    #[test]
    fn imported_transport_uses_foreign_can_id_pair() {
        let db = EcuDatabase::parse_json(TRANSPORT_FIXTURE).unwrap();
        // Definition ids are 0x7E0/0x7E8; drive the simulator on a real-car
        // foreign pair 0x700/0x729 instead.
        let mut transport = ImportedTransport::with_ids(db, Some(0x700), Some(0x729));
        let mut client = UdsClient::new(&mut transport, crate::transport::SafetyMode::Simulation);
        client.set_response_id(0x700, 0x729);

        let record = client.read_did(0x700, 0x2001).unwrap();
        assert_eq!(record, vec![0x01, 0x00, 0x01]);

        // The old definition request id is no longer accepted as-is.
        assert_eq!(
            client.read_did(0x7E0, 0x2001),
            Err(crate::transport::Error::Timeout)
        );
    }

    #[test]
    fn imported_transport_resolves_live_signals_end_to_end() {
        let db = EcuDatabase::parse_json(TRANSPORT_FIXTURE).unwrap();
        let req_def = db.request_by_name("ReadEngineSpeed").unwrap().clone();
        let defs = db.request_signals(&req_def);
        assert_eq!(defs.len(), 2);
        // Second parse backs the transport; defs borrow from the first.
        let db2 = EcuDatabase::parse_json(TRANSPORT_FIXTURE).unwrap();
        let mut transport = ImportedTransport::new(db2);
        let mut client = UdsClient::new(&mut transport, crate::transport::SafetyMode::Simulation);
        let refs: Vec<&crate::signals::SignalDef> = defs.iter().collect();
        let readings =
            crate::signals::read_live_signals(&mut client, 0x7E0, &refs).unwrap();
        assert_eq!(readings[0].raw_value, 256);
        assert_eq!(readings[0].value, 64.0);
        assert_eq!(readings[1].value, -39.0);
    }

    #[test]
    fn ecu_index_builds_and_matches_part_numbers() {
        let dir = std::env::temp_dir()
            .join(format!("openlaunch-ecu-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("EMS_TEST.json"),
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"autoidents":[{"diagversion":"68","supplier":"001","soft":"OL-RENAULT-PN","version":"1.2"}],"devices":[],"requests":[],"data":{}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("OTHER.json"),
            r#"{"endian":"Big","ecuname":"OTHER_ECU","obd":{"protocol":"CAN","send_id":"7E1","recv_id":"7E9"},"autoidents":[{"diagversion":"01","supplier":"002","soft":"XYZ-999","version":"9.9"}],"devices":[],"requests":[],"data":{}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("broken.json"), "{not json").unwrap();
        let index = EcuIndex::build(dir.to_str().unwrap()).unwrap();
        assert_eq!(index.entries.len(), 2);
        assert_eq!(index.skipped, 1);
        let hit = index.find(&["ol-renault-pn000".to_string()]).unwrap();
        assert!(hit.file.ends_with("EMS_TEST.json"), "{}", hit.file);
        assert_eq!(hit.send_id, Some(0x7E0));
        assert!(!index.entries.iter().any(|e| e.ecu_name == "broken"));
        assert!(index.find(&["NOPE".to_string()]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ecu_index_recurses_and_loads_pypsadiag_json_metadata() {
        let dir = std::env::temp_dir()
            .join(format!("openlaunch-ecu-index-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ecu-json")).unwrap();
        std::fs::create_dir_all(dir.join("psa/AAS")).unwrap();
        std::fs::write(
            dir.join("projects.json"),
            r#"{"X52": {"name": "unused project manifest"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("ecu-json/EMS_TEST.json"),
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"autoidents":[{"soft":"PN-1234"}],"devices":[],"requests":[],"data":{}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("psa/AAS/AAS_UDS_G5.json"),
            r#"{"name":"AAS UDS G5","tx_id":"75D","rx_id":"65D","protocol":"uds","zones":{"2102":{"name":"Gauging"}}}"#,
        )
        .unwrap();
        let index = EcuIndex::build(dir.to_str().unwrap()).unwrap();
        assert_eq!(index.skipped, 0);
        assert_eq!(index.entries.len(), 2, "{:?}", index.entries);
        assert!(index.find(&["PN-1234".to_string()]).is_some());
        let psa = index.find(&["aas_uds_g5".to_string()]).unwrap();
        assert_eq!(psa.ecu_name, "AAS UDS G5");
        assert_eq!(psa.send_id, Some(0x75D));
        assert_eq!(psa.recv_id, Some(0x65D));
        assert!(index.find(&["EMS_TEST".to_string()]).is_some());
        // Missing directory still errors cleanly.
        assert!(EcuIndex::build("/no/such/ecu-dir").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn request_bit_signals_extracts_subbyte_fields() {
        let db = EcuDatabase::parse_json(
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],"requests":[{"name":"ReadStates","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4},"GearState":{"firstbyte":4,"bitoffset":0},"BrakeSwitch":{"firstbyte":6,"bitoffset":3}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},"GearState":{"bitscount":4,"bytescount":1},"BrakeSwitch":{"bitscount":1,"bytescount":1}}}"#,
        )
        .unwrap();
        let req = db.request_by_name("ReadStates").unwrap();
        let bits = db.request_bit_signals(req);
        assert_eq!(bits.len(), 2);
        assert_eq!(bits[0].name, "GearState");
        assert_eq!(bits[0].bit_offset, 0);
        assert_eq!(bits[0].bit_length, 4);
        assert_eq!(bits[0].did, 0x2001);
        assert_eq!(bits[1].name, "BrakeSwitch");
        assert_eq!(bits[1].bit_offset, 19); // (6-1-3)*8 + 3
        assert_eq!(bits[1].bit_length, 1);
        // Byte-aligned EngineSpeed stays in request_signals only.
        assert_eq!(db.request_signals(req).len(), 1);
    }

    #[test]
    fn json_parser_tolerant_defaults_and_errors() {
        let empty = EcuDatabase::parse_json("{}").unwrap();
        assert_eq!(empty.meta.name, "");
        assert!(empty.requests.is_empty() && empty.data.is_empty());
        assert!(EcuDatabase::parse_json("{not json").is_err());
        assert!(EcuDatabase::parse_json("[]").is_err());
        assert!(EcuDatabase::parse_json("42").is_err());
    }
}
