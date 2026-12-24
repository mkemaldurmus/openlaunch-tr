//! OBDb (Open Vehicle Signal Databases) Mode-$22 importer.
//!
//! Parses one OBDb vehicle signalset file (CC BY-SA 4.0 data by the OBDb
//! project — see <https://github.com/OBDb>; attribution required when
//! redistributing the data) into this crate's [`SignalDef`] schema:
//! SAE J1979-2 enhanced-diagnostic (`0x22`) commands with named signals
//! (`fmt.len` in bits, `fmt.bix` bit index, `mul`/`div`/`add` scaling,
//! `sign`, `unit`, `max` invalid sentinel, `map` value labels).
//!
//! Scaling follows OBDb convention `value = raw * mul / div + add`,
//! folded here into `SignalDef.scale`/`offset`. Non-byte-aligned signals
//! stay parsed but are excluded from `to_signal_defs`.

use crate::json::{self, Json};
use crate::signals::{BitSignalDef, Endian, SignalDef};
use crate::transport::{Error, Result};

/// One signal definition inside an OBDb command.
#[derive(Clone, Debug, PartialEq)]
pub struct ObdbSignal {
    pub id: String,
    pub name: String,
    pub path: String,
    /// Bit offset within the command's data record (resolved `bix`).
    pub bit_index: usize,
    /// Field length in bits (`fmt.len`).
    pub bit_len: usize,
    pub signed: bool,
    /// Folded multiplier (`mul / div`).
    pub scale: f64,
    /// Additive offset (`add`).
    pub offset: f64,
    pub unit: String,
    /// Invalid-value sentinel (`fmt.max`), if present.
    pub max: Option<f64>,
    /// Value→label mapping (`fmt.map`).
    pub map: Vec<(i64, String)>,
}

/// One battery/EV-health signal located by [`ObdbFile::battery_signals`].
#[derive(Clone, Debug, PartialEq)]
pub struct BatterySignal {
    /// Service id byte of the owning command (0x22, 0x21, …).
    pub mode: u8,
    /// DID when the command is Mode-$22, else `None`.
    pub did: Option<u16>,
    pub id: String,
    pub name: String,
}

/// One OBDb command (typically one `0x22` DID read).
#[derive(Clone, Debug, PartialEq)]
pub struct ObdbCommand {
    /// Request CAN id (`hdr`, hex), if present.
    pub hdr: Option<u32>,
    /// Response CAN id (`rax`, hex), if present.
    pub rax: Option<u32>,
    /// Service id byte (first entry of `cmd`).
    pub mode: u8,
    /// Payload bytes after the service id (the DID for mode 0x22).
    pub cmd_bytes: Vec<u8>,
    pub signals: Vec<ObdbSignal>,
}

impl ObdbCommand {
    /// DID of a Mode-$22 command (first two payload bytes).
    pub fn did(&self) -> Option<u16> {
        if self.mode == 0x22 && self.cmd_bytes.len() >= 2 {
            Some(u16::from_be_bytes([self.cmd_bytes[0], self.cmd_bytes[1]]))
        } else {
            None
        }
    }

    /// Sub-byte signals (the complement of `to_signal_defs`).
    pub fn to_bit_signal_defs(&self) -> Vec<BitSignalDef<'_>> {
        let Some(did) = self.did() else {
            return Vec::new();
        };
        self.signals
            .iter()
            .filter(|s| {
                s.bit_len > 0
                    && s.bit_len <= 64
                    && !(s.bit_index % 8 == 0 && s.bit_len % 8 == 0)
            })
            .map(|s| BitSignalDef {
                did,
                name: &s.name,
                unit: &s.unit,
                bit_offset: s.bit_index,
                bit_length: s.bit_len,
                signed: s.signed,
                endian: Endian::Big,
                scale: s.scale,
                offset: s.offset,
            })
            .collect()
    }

    /// Byte-aligned signals converted to the shared live-data schema.
    pub fn to_signal_defs(&self) -> Vec<SignalDef<'_>> {
        let Some(did) = self.did() else {
            return Vec::new();
        };
        self.signals
            .iter()
            .filter(|s| s.bit_len > 0 && s.bit_index % 8 == 0 && s.bit_len % 8 == 0)
            .map(|s| SignalDef {
                did,
                name: &s.name,
                unit: &s.unit,
                byte_offset: s.bit_index / 8,
                byte_length: s.bit_len / 8,
                signed: s.signed,
                endian: Endian::Big,
                scale: s.scale,
                offset: s.offset,
            })
            .collect()
    }
}

/// One parsed OBDb signalset file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObdbFile {
    pub notice: Option<String>,
    pub commands: Vec<ObdbCommand>,
}

fn jstr<'x>(value: Option<&'x Json>) -> Option<&'x str> {
    value.and_then(Json::as_str)
}

fn jnum(value: Option<&Json>) -> Option<f64> {
    value.and_then(Json::as_f64)
}

fn jbool(value: Option<&Json>) -> bool {
    matches!(value, Some(Json::Bool(true)))
}

/// OBDb CAN ids are hex strings ("7E0") or numbers.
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

fn parse_hex_bytes(text: &str) -> Vec<u8> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if digits.is_empty() || digits.len() % 2 != 0 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Vec::new();
    }
    (0..digits.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok())
        .collect()
}

fn parse_command(value: &Json) -> ObdbCommand {
    let (mode, cmd_bytes) = match value.get("cmd") {
        Some(Json::Object(entries)) => match entries.first() {
            Some((key, payload)) => {
                let mode = u8::from_str_radix(key.trim(), 16).unwrap_or(0);
                let bytes = payload
                    .as_str()
                    .map(parse_hex_bytes)
                    .unwrap_or_default();
                (mode, bytes)
            }
            None => (0, Vec::new()),
        },
        Some(Json::String(text)) => {
            let all = parse_hex_bytes(text);
            if all.is_empty() {
                (0, Vec::new())
            } else {
                (all[0], all[1..].to_vec())
            }
        }
        Some(Json::Number(n)) => (*n as u8, Vec::new()),
        _ => (0, Vec::new()),
    };
    let mut signals = Vec::new();
    let mut running_bits = 0usize;
    if let Some(items) = value.get("signals").and_then(Json::as_array) {
        for item in items {
            let fmt = item.get("fmt");
            let bit_len = jnum(fmt.and_then(|f| f.get("len"))).unwrap_or(8.0) as usize;
            let bit_index = jnum(fmt.and_then(|f| f.get("bix")))
                .map(|n| n as usize)
                .unwrap_or(running_bits);
            running_bits = bit_index + bit_len;
            let mul = jnum(fmt.and_then(|f| f.get("mul"))).unwrap_or(1.0);
            let div = jnum(fmt.and_then(|f| f.get("div"))).unwrap_or(1.0);
            let scale = if div != 0.0 { mul / div } else { mul };
            let id = jstr(item.get("id")).unwrap_or("").to_string();
            let map = fmt
                .and_then(|f| f.get("map"))
                .and_then(Json::as_object)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|(k, v)| {
                            k.trim()
                                .parse::<i64>()
                                .ok()
                                .map(|raw| (raw, v.as_str().unwrap_or("").to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            signals.push(ObdbSignal {
                name: jstr(item.get("name")).unwrap_or(&id).to_string(),
                id,
                path: jstr(item.get("path")).unwrap_or("").to_string(),
                bit_index,
                bit_len,
                signed: jbool(fmt.and_then(|f| f.get("sign"))),
                scale,
                offset: jnum(fmt.and_then(|f| f.get("add"))).unwrap_or(0.0),
                unit: jstr(fmt.and_then(|f| f.get("unit"))).unwrap_or("").to_string(),
                max: jnum(fmt.and_then(|f| f.get("max"))),
                map,
            });
        }
    }
    ObdbCommand {
        hdr: jhex_id(value.get("hdr")),
        rax: jhex_id(value.get("rax")),
        mode,
        cmd_bytes,
        signals,
    }
}

impl ObdbFile {
    /// Parse an OBDb signalset JSON document.
    pub fn parse(input: &str) -> Result<Self> {
        let root = json::parse(input)?;
        if root.as_object().is_none() {
            return Err(Error::Protocol("OBDb root must be a JSON object".into()));
        }
        Ok(ObdbFile {
            notice: jstr(root.get("notice")).map(|s| s.to_string()),
            commands: root
                .get("commands")
                .and_then(Json::as_array)
                .map(|items| items.iter().map(parse_command).collect())
                .unwrap_or_default(),
        })
    }

    /// All Mode-$22 commands whose DID could be parsed.
    pub fn mode22_commands(&self) -> Vec<&ObdbCommand> {
        self.commands.iter().filter(|c| c.did().is_some()).collect()
    }

    /// EV battery-health signals (SOH, capacity, …) found by scanning
    /// signal ids, names and paths case-insensitively. Works for any
    /// OBDb signalset, e.g. OBDb/Nissan-Leaf's `LEAF_HVBAT_SOH`.
    pub fn battery_signals(&self) -> Vec<BatterySignal> {
        const KEYWORDS: [&str; 4] = ["SOH", "HVBAT", "HEALTH", "CAPACITY"];
        let mut out = Vec::new();
        for command in &self.commands {
            for signal in &command.signals {
                let haystack = format!(
                    "{} {} {}",
                    signal.id, signal.name, signal.path
                )
                .to_ascii_uppercase();
                if KEYWORDS.iter().any(|k| haystack.contains(k)) {
                    out.push(BatterySignal {
                        mode: command.mode,
                        did: command.did(),
                        id: signal.id.clone(),
                        name: signal.name.clone(),
                    });
                }
            }
        }
        out
    }

    /// First Mode-$22 command with at least one convertible signal,
    /// optionally restricted to a CAN request id (`hdr`).
    pub fn first_live_command(&self, hdr: Option<u32>) -> Option<&ObdbCommand> {
        self.commands.iter().find(|command| {
            command.did().is_some()
                && hdr.map_or(true, |h| command.hdr.is_none() || command.hdr == Some(h))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed fixture in real OBDb v3 shape.
    const FIXTURE: &str = r#"{
  "notice": "test file",
  "commands": [
    {"hdr": "7E0", "rax": "7E8", "cmd": {"22": "2001"}, "signals": [
      {"id": "RPM", "path": "Engine", "name": "Engine speed",
       "fmt": {"len": 16, "div": 4, "unit": "rpm"}},
      {"id": "COOLANT", "path": "Engine", "name": "Coolant temp",
       "fmt": {"len": 8, "add": -40, "unit": "°C", "sign": true}}
    ]},
    {"hdr": "7E4", "rax": "7EC", "cmd": {"22": "4423"}, "signals": [
      {"id": "POS", "fmt": {"len": 8, "mul": 2, "unit": "volts", "max": 510}},
      {"id": "NEGATIVE", "fmt": {"bix": 8, "len": 8, "mul": 2, "div": 1, "unit": "volts"}},
      {"id": "BITS", "fmt": {"bix": 20, "len": 4, "map": {"0": "off", "1": "on"}}}
    ]}
  ]
}"#;

    #[test]
    fn battery_signals_detect_soh_by_id_name_or_path() {
        // Leaf-style fixture (signal shape from OBDb/Nissan-Leaf).
        let file = ObdbFile::parse(
            r#"{"commands":[
              {"hdr":"79B","rax":"7BB","cmd":{"21":"61"},"signals":[
                {"id":"LEAF_HVBAT_SOH","name":"High voltage battery health","fmt":{"len":8,"unit":"%"}}]},
              {"hdr":"7E0","rax":"7E8","cmd":{"22":"2001"},"signals":[
                {"id":"RPM","path":"Engine","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}},
                {"id":"BATT_CAP","path":"Battery","name":"Usable capacity","fmt":{"len":16,"unit":"kWh"}}]}
            ]}"#,
        )
        .unwrap();
        let hits = file.battery_signals();
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].id, "LEAF_HVBAT_SOH");
        assert_eq!(hits[0].mode, 0x21);
        assert_eq!(hits[0].did, None);
        assert_eq!(hits[1].id, "BATT_CAP");
        assert_eq!(hits[1].did, Some(0x2001));

        // No battery signals in the generic fixture.
        let generic = ObdbFile::parse(FIXTURE).unwrap();
        assert!(generic.battery_signals().is_empty());
    }

    #[test]
    fn parses_commands_signals_and_scaling() {
        let file = ObdbFile::parse(FIXTURE).unwrap();
        assert_eq!(file.notice.as_deref(), Some("test file"));
        assert_eq!(file.commands.len(), 2);
        let c0 = &file.commands[0];
        assert_eq!(c0.hdr, Some(0x7E0));
        assert_eq!(c0.rax, Some(0x7E8));
        assert_eq!(c0.mode, 0x22);
        assert_eq!(c0.did(), Some(0x2001));
        assert_eq!(c0.signals.len(), 2);
        // Sequential bit layout: first at 0, second right after (16 bits).
        assert_eq!(c0.signals[0].bit_index, 0);
        assert_eq!(c0.signals[1].bit_index, 16);
        assert_eq!(c0.signals[0].scale, 0.25); // div 4
        assert_eq!(c0.signals[0].offset, 0.0);
        assert_eq!(c0.signals[0].unit, "rpm");
        assert_eq!(c0.signals[1].offset, -40.0);
        assert!(c0.signals[1].signed);
        assert_eq!(c0.signals[1].name, "Coolant temp");

        let c1 = &file.commands[1];
        assert_eq!(c1.did(), Some(0x4423));
        assert_eq!(c1.signals[0].bit_index, 0);
        assert_eq!(c1.signals[1].bit_index, 8); // explicit bix
        assert_eq!(c1.signals[1].scale, 2.0); // mul 2, div 1
        assert_eq!(c1.signals[0].max, Some(510.0));
        assert_eq!(c1.signals[2].bit_index, 20);
        assert_eq!(
            c1.signals[2].map,
            vec![(0, "off".to_string()), (1, "on".to_string())]
        );
        assert_eq!(file.mode22_commands().len(), 2);
    }

    #[test]
    fn converts_byte_aligned_signals_only() {
        let file = ObdbFile::parse(FIXTURE).unwrap();
        let defs = file.commands[0].to_signal_defs();
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].did, 0x2001);
        assert_eq!(defs[0].name, "Engine speed");
        assert_eq!(defs[0].byte_offset, 0);
        assert_eq!(defs[0].byte_length, 2);
        assert_eq!(defs[0].scale, 0.25);
        assert_eq!(defs[0].endian, Endian::Big);
        assert_eq!(defs[1].byte_offset, 2);
        assert_eq!(defs[1].byte_length, 1);
        assert_eq!(defs[1].offset, -40.0);
        assert!(defs[1].signed);

        // Second command: two aligned signals; the 4-bit BITS field at
        // bix 20 is not byte-aligned and is excluded.
        let defs = file.commands[1].to_signal_defs();
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[1].byte_offset, 1);

        let first = file.first_live_command(Some(0x7E0)).unwrap();
        assert_eq!(first.did(), Some(0x2001));
        assert!(file.first_live_command(Some(0x999)).is_none());
    }

    #[test]
    fn bit_signal_defs_from_subbyte_fields() {
        let file = ObdbFile::parse(FIXTURE).unwrap();
        let defs = file.commands[1].to_bit_signal_defs();
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].did, 0x4423);
        assert_eq!(defs[0].name, "BITS");
        assert_eq!(defs[0].bit_offset, 20);
        assert_eq!(defs[0].bit_length, 4);
        assert!(file.commands[0].to_bit_signal_defs().is_empty());
    }

    #[test]
    fn tolerant_defaults_and_errors() {
        let empty = ObdbFile::parse("{}").unwrap();
        assert!(empty.commands.is_empty());
        assert!(ObdbFile::parse("[]").is_err());
        assert!(ObdbFile::parse("{bad json").is_err());
        // Non-0x22 commands parse but expose no DID.
        let other = ObdbFile::parse(
            r#"{"commands":[{"hdr":"7E0","cmd":{"01":"00"},"signals":[{"id":"X","fmt":{"len":8}}]}]}"#,
        )
        .unwrap();
        assert_eq!(other.commands[0].did(), None);
        assert!(other.commands[0].to_signal_defs().is_empty());
        assert!(other.mode22_commands().is_empty());
    }

    #[test]
    fn obdb_signals_read_against_simulator() {
        use crate::brands::by_id;
        use crate::sim::MockTransport;
        use crate::transport::{SafetyMode, Transport};
        use crate::uds::UdsClient;

        let file = ObdbFile::parse(FIXTURE).unwrap();
        let cmd = file.first_live_command(Some(0x7E0)).unwrap();
        let defs = cmd.to_signal_defs();
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        // Simulator DID 0x2001 record is 2 rpm bytes; read only RPM def.
        let refs: Vec<&SignalDef> = defs.iter().take(1).collect();
        let readings =
            crate::signals::read_live_signals(&mut client, brand.ecus[0].request_id, &refs)
                .unwrap();
        assert_eq!(readings[0].value, 780.0);
        assert_eq!(readings[0].text, "780 rpm");
        let _ = mock.recv();
    }
}
