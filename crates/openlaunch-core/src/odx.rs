//! ODX-D (ASAM MCD-2 D / ISO 22901) importer skeleton.
//!
//! Parses the XML subset used by real diagnostic databases (grounded in
//! the `somersault` examples from mercedes-benz/odxtools, MIT): base
//! variant metadata, data-object properties with coded/physical types
//! and linear compu-methods, request/response parameters, and diag
//! services linking them. Byte-aligned response parameters convert to
//! [`SignalDef`], sub-byte parameters to [`BitSignalDef`]; RoutineControl
//! requests are classified for the service catalog.
//!
//! Deliberately a skeleton: heuristics for SID/DID/routine-id extraction
//! (constant parameter sequences) are documented at each helper and
//! cover the common 0x22/0x31 shapes; full ODX semantics (variants,
//! inheriting ECUs, TEXTTABLE/linear compu variants beyond FACTOR/
//! OFFSET/DENOMINATOR) are future work.

use crate::ddt4all_ecu::ServiceAction;
use crate::signals::{BitSignalDef, Endian, SignalDef};
use crate::sim::SESSION_EXTENDED;
use crate::transport::{Error, Result, SafetyMode, Transport};
use crate::uds::UdsClient;
use crate::xml::{self, Element};
use std::collections::BTreeMap;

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
    /// Resolved unit short name, if the DOP references a unit.
    pub unit: Option<String>,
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

/// Parsed ODX-D database (single diag-layer container).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OdxDatabase {
    pub ecu_name: String,
    pub data_objects: Vec<OdxDataObject>,
    pub requests: Vec<OdxMessage>,
    pub responses: Vec<OdxMessage>,
    pub services: Vec<OdxService>,
    units: BTreeMap<String, String>,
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
    let (scale, offset) = match el.child("COMPU-METHOD") {
        Some(method) => {
            let category = child_text(method, "CATEGORY");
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

impl OdxDatabase {
    /// Parse one ODX XML document (`.odx-d` content, not a `.pdx` zip).
    pub fn parse(input: &str) -> Result<Self> {
        let root = xml::parse(input)?;
        let mut units: BTreeMap<String, String> = BTreeMap::new();
        for unit in root.find_all("UNIT") {
            if let Some(id) = unit.attr("ID") {
                units.insert(
                    id.to_string(),
                    child_text(unit, "SHORT-NAME"),
                );
            }
        }
        let ecu_name = root
            .find_descendant("BASE-VARIANT")
            .map(|b| child_text(b, "SHORT-NAME"))
            .unwrap_or_default();
        let data_objects = root
            .find_all("DATA-OBJECT-PROP")
            .iter()
            .map(|el| parse_data_object(el, &units))
            .collect();
        let requests = root
            .find_all("REQUEST")
            .iter()
            .map(|el| parse_message(el))
            .collect();
        let responses = root
            .find_all("POS-RESPONSE")
            .iter()
            .map(|el| parse_message(el))
            .collect();
        let mut services = Vec::new();
        for el in root.find_all("DIAG-SERVICE") {
            services.push(OdxService {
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
            });
        }
        Ok(OdxDatabase {
            ecu_name,
            data_objects,
            requests,
            responses,
            services,
            units,
        })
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
        if client.mode() == SafetyMode::Simulation {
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
        let mut readings = Vec::new();
        let header_len = self.response_header_len(service);
        if response.len() > header_len {
            let data = &response[header_len..];
            let (byte_defs, bit_defs) = self.service_signals(service);
            for def in &byte_defs {
                if let Ok(r) = crate::signals::decode_signal(def, data) {
                    readings.push(OdxReading {
                        did: r.def.did,
                        name: r.def.name.to_string(),
                        value: if r.value.is_finite() {
                            Some(r.value)
                        } else {
                            None
                        },
                        unit: r.def.unit.to_string(),
                        text: r.text.clone(),
                        raw_value: r.raw_value,
                    });
                }
            }
            for def in &bit_defs {
                if let Ok(r) = crate::signals::decode_bit_signal(def, data) {
                    readings.push(OdxReading {
                        did: r.def.did,
                        name: r.def.name.to_string(),
                        value: if r.value.is_finite() {
                            Some(r.value)
                        } else {
                            None
                        },
                        unit: r.def.unit.to_string(),
                        text: r.text.clone(),
                        raw_value: r.raw_value,
                    });
                }
            }
        }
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

    #[test]
    fn tolerant_defaults_and_errors() {
        let empty = OdxDatabase::parse("<ODX/>").unwrap();
        assert_eq!(empty.ecu_name, "");
        assert!(empty.data_objects.is_empty());
        assert!(OdxDatabase::parse("<ODX><broken>").is_err());
        assert!(OdxDatabase::parse("not xml at all <<<").is_err());
    }
}
