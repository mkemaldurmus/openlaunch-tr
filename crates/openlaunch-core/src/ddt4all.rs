//! ddt4all `projects.json` importer.
//!
//! `projects.json` is ddt4all's Renault/Dacia/Nissan vehicle-to-ECU addressing
//! catalog: per project it maps ECU address keys to names/descriptions and to
//! CAN request/response IDs (11-bit and 29-bit extended) plus DoIP addresses.
//! It does not contain DID/parameter definitions; those live in separate
//! ddt4all ECU files.
//!
//! The upstream file is GPL-3.0 data and is intentionally not bundled in
//! this repository; pass its local path to the CLI (`data/ddt4all/projects.json`
//! is gitignored).

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Addressing {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ddt4allProject {
    /// Project name as keyed in projects.json, e.g. "[X52] - Dacia Logan".
    pub name: String,
    /// Project code, e.g. "X52".
    pub code: String,
    /// Address keys are hex u16 values (2-4 hex digits, e.g. "01" or "400").
    pub addressing: BTreeMap<u16, Addressing>,
    /// Source CAN IDs by address key (11-bit hex in the JSON).
    pub snat: BTreeMap<u16, u32>,
    /// Destination CAN IDs by address key.
    pub dnat: BTreeMap<u16, u32>,
    /// 29-bit extended source CAN IDs by address key.
    pub snat_ext: BTreeMap<u16, u32>,
    /// 29-bit extended destination CAN IDs by address key.
    pub dnat_ext: BTreeMap<u16, u32>,
    /// DoIP addresses keyed by ECU name.
    pub doip: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedEcu {
    pub key: u16,
    pub name: String,
    pub description: String,
    pub request_id: Option<u32>,
    pub response_id: Option<u32>,
    pub request_id_ext: Option<u32>,
    pub response_id_ext: Option<u32>,
    pub doip: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Ddt4allDb {
    pub projects: BTreeMap<String, Ddt4allProject>,
}

fn parse_hex_u16(s: &str) -> Result<u16> {
    u16::from_str_radix(s, 16).map_err(|_| Error::Protocol(format!("ddt4all: bad hex key '{s}'")))
}

fn parse_hex_u32(s: &str) -> Result<u32> {
    u32::from_str_radix(s, 16).map_err(|_| Error::Protocol(format!("ddt4all: bad hex id '{s}'")))
}

fn parse_hex_map(value: Option<&Json>) -> Result<BTreeMap<u16, u32>> {
    let mut out = BTreeMap::new();
    let Some(value) = value else {
        return Ok(out);
    };
    let Some(obj) = value.as_object() else {
        return Err(Error::Protocol("ddt4all: expected object for ID map".into()));
    };
    for (k, v) in obj {
        let key = parse_hex_u16(k)?;
        let Some(raw) = v.as_str() else {
            return Err(Error::Protocol(format!(
                "ddt4all: expected hex string for address key '{k}'"
            )));
        };
        out.insert(key, parse_hex_u32(raw)?);
    }
    Ok(out)
}

fn parse_addressing(value: Option<&Json>) -> Result<BTreeMap<u16, Addressing>> {
    let mut out = BTreeMap::new();
    let Some(value) = value else {
        return Ok(out);
    };
    let Some(obj) = value.as_object() else {
        return Err(Error::Protocol("ddt4all: expected object for addressing".into()));
    };
    for (k, v) in obj {
        let key = parse_hex_u16(k)?;
        let arr = v.as_array().ok_or_else(|| {
            Error::Protocol(format!("ddt4all: addressing '{k}' must be an array"))
        })?;
        let name = arr.first().and_then(Json::as_str).unwrap_or("").to_string();
        let description = arr.get(1).and_then(Json::as_str).unwrap_or("").to_string();
        out.insert(key, Addressing { name, description });
    }
    Ok(out)
}

fn parse_doip(value: Option<&Json>) -> Result<BTreeMap<String, u32>> {
    let mut out = BTreeMap::new();
    let Some(value) = value else {
        return Ok(out);
    };
    let Some(obj) = value.as_object() else {
        return Err(Error::Protocol("ddt4all: expected object for DoIP".into()));
    };
    for (name, v) in obj {
        let addr = v
            .as_u32()
            .ok_or_else(|| Error::Protocol(format!("ddt4all: bad DoIP address for '{name}'")))?;
        out.insert(name.clone(), addr);
    }
    Ok(out)
}

impl Ddt4allDb {
    pub fn parse(input: &str) -> Result<Self> {
        let root = json::parse(input)?;
        let Some(obj) = root.get("projects").and_then(Json::as_object) else {
            return Err(Error::Protocol("ddt4all: missing 'projects' object".into()));
        };
        let mut projects = BTreeMap::new();
        for (name, value) in obj {
            let project = Ddt4allProject {
                name: name.clone(),
                code: value.get("code").and_then(Json::as_str).unwrap_or("").to_string(),
                addressing: parse_addressing(value.get("addressing"))?,
                snat: parse_hex_map(value.get("snat"))?,
                dnat: parse_hex_map(value.get("dnat"))?,
                snat_ext: parse_hex_map(value.get("snat_ext"))?,
                dnat_ext: parse_hex_map(value.get("dnat_ext"))?,
                doip: parse_doip(value.get("DoIP"))?,
            };
            projects.insert(name.clone(), project);
        }
        Ok(Ddt4allDb { projects })
    }

    /// Exact project code lookup (case-insensitive), e.g. "X52".
    pub fn by_code(&self, code: &str) -> Option<&Ddt4allProject> {
        self.projects.values().find(|p| p.code.eq_ignore_ascii_case(code))
    }

    /// Projects whose code matches or whose name contains `query`
    /// (case-insensitive). An empty query returns all projects.
    pub fn find(&self, query: &str) -> Vec<&Ddt4allProject> {
        let q = query.to_lowercase();
        self.projects
            .values()
            .filter(|p| p.code.to_lowercase() == q || p.name.to_lowercase().contains(&q))
            .collect()
    }
}

impl Ddt4allProject {
    /// Join `addressing` with the project's CAN / extended / DoIP maps.
    /// Network pseudo-entries (0x00 primary CAN, 0xFF secondary CAN) and
    /// entries without any ID mapping are skipped.
    pub fn ecus(&self) -> Vec<ImportedEcu> {
        let mut out = Vec::new();
        for (&key, addr) in &self.addressing {
            if key == 0x00 || key == 0xFF {
                continue;
            }
            let request_id = self.snat.get(&key).copied();
            let response_id = self.dnat.get(&key).copied();
            let request_id_ext = self.snat_ext.get(&key).copied();
            let response_id_ext = self.dnat_ext.get(&key).copied();
            let doip = find_doip(&self.doip, &addr.name);
            if request_id.is_none()
                && response_id.is_none()
                && request_id_ext.is_none()
                && response_id_ext.is_none()
                && doip.is_none()
            {
                continue;
            }
            out.push(ImportedEcu {
                key,
                name: addr.name.clone(),
                description: addr.description.clone(),
                request_id,
                response_id,
                request_id_ext,
                response_id_ext,
                doip,
            });
        }
        out
    }
}

fn find_doip(doip: &BTreeMap<String, u32>, name: &str) -> Option<u32> {
    if let Some(v) = doip.get(name) {
        return Some(*v);
    }
    doip.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "projects": {
        "[X52] - Dacia Logan": {
          "code": "X52",
          "addressing": {
            "00": ["CAN", "Primary CAN network"],
            "01": ["ABS-VDC", "ABS-VDC"],
            "02": ["Injection", "Engine management"],
            "400": ["Accessory Switch Module", "Accessory Switch Module"],
            "FF": ["CAN2", "Secondary CAN network"]
          },
          "snat": {"01": "760", "02": "7E0", "400": "69C"},
          "dnat": {"01": "740", "02": "7E8", "400": "6BC"},
          "snat_ext": {"02": "18DAF12D"},
          "dnat_ext": {"02": "18DA2DF1"},
          "DoIP": {"Injection": 119}
        },
        "[X1310] - Dacia Duster II": {
          "code": "X1310",
          "addressing": {
            "00": ["CAN", "Primary CAN network"],
            "01": ["ABS-VDC", "ABS-VDC"]
          },
          "snat": {"01": "760"},
          "dnat": {"01": "740"},
          "snat_ext": {},
          "dnat_ext": {},
          "DoIP": {}
        }
      }
    }"#;

    #[test]
    fn parses_projects_and_looks_up_by_code_or_name() {
        let db = Ddt4allDb::parse(SAMPLE).unwrap();
        assert_eq!(db.projects.len(), 2);
        let logan = db.by_code("x52").unwrap();
        assert_eq!(logan.name, "[X52] - Dacia Logan");
        assert_eq!(db.find("duster").len(), 1);
        assert_eq!(db.find("dacia").len(), 2);
        assert_eq!(db.find("").len(), 2);
        assert!(db.find("no-such-car").is_empty());
    }

    #[test]
    fn joins_addressing_with_can_and_doip_maps() {
        let db = Ddt4allDb::parse(SAMPLE).unwrap();
        let ecus = db.by_code("X52").unwrap().ecus();
        assert_eq!(ecus.len(), 3);
        assert_eq!(ecus[0].key, 0x01);
        assert_eq!(ecus[0].name, "ABS-VDC");
        assert_eq!(ecus[0].request_id, Some(0x760));
        assert_eq!(ecus[0].response_id, Some(0x740));
        assert_eq!(ecus[0].doip, None);

        assert_eq!(ecus[1].key, 0x02);
        assert_eq!(ecus[1].name, "Injection");
        assert_eq!(ecus[1].description, "Engine management");
        assert_eq!(ecus[1].request_id, Some(0x7E0));
        assert_eq!(ecus[1].response_id, Some(0x7E8));
        assert_eq!(ecus[1].request_id_ext, Some(0x18DAF12D));
        assert_eq!(ecus[1].response_id_ext, Some(0x18DA2DF1));
        assert_eq!(ecus[1].doip, Some(119));

        assert_eq!(ecus[2].key, 0x400);
        assert_eq!(ecus[2].name, "Accessory Switch Module");
        assert_eq!(ecus[2].request_id, Some(0x69C));
        assert_eq!(ecus[2].response_id, Some(0x6BC));
    }

    #[test]
    fn rejects_missing_projects_object() {
        assert!(Ddt4allDb::parse("{}").is_err());
        assert!(Ddt4allDb::parse("not json").is_err());
    }
}
