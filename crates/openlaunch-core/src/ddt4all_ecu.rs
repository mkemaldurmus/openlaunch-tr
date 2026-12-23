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

use crate::signals::{Endian, SignalDef};
use crate::transport::Result;
use crate::xml::{self, Element};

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
        || digits.len() % 2 != 0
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
}
