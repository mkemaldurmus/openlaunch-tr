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
use crate::transport::{Error, Result, Transport};
use crate::uds::UdsClient;
use std::fs;
use std::path::{Path, PathBuf};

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

    /// On-wire request payload: service id + command bytes, e.g.
    /// `22 20 01` (Mode-$22 read) or `21 61` (Mode-$21 local record).
    pub fn request_payload(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(1 + self.cmd_bytes.len());
        payload.push(self.mode);
        payload.extend_from_slice(&self.cmd_bytes);
        payload
    }

    /// Leading response bytes before the signal data record: positive
    /// SID echo + echoed request bytes (3 for `0x22`, 2 for `0x21`).
    pub fn response_header_len(&self) -> usize {
        1 + self.cmd_bytes.len()
    }

    /// Request key usable in `SignalDef.did`: the DID for Mode-$22,
    /// otherwise the command bytes big-endian (`21 61` -> 0x0061).
    pub fn request_key(&self) -> u16 {
        if let Some(did) = self.did() {
            return did;
        }
        match self.cmd_bytes.len() {
            0 => 0,
            1 => self.cmd_bytes[0] as u16,
            _ => u16::from_be_bytes([self.cmd_bytes[0], self.cmd_bytes[1]]),
        }
    }

    /// Whether the command can be read live: a service mode with payload
    /// bytes and at least one convertible signal.
    pub fn is_live(&self) -> bool {
        self.mode != 0
            && !self.cmd_bytes.is_empty()
            && self
                .signals
                .iter()
                .any(|s| s.bit_len > 0 && s.bit_len <= 64)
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

/// One decoded reading from an OBDb command of any service mode.
#[derive(Clone, Debug, PartialEq)]
pub struct ObdbReading {
    /// Service id byte of the command (0x22, 0x21, …).
    pub mode: u8,
    /// Request key: the DID for 0x22, otherwise the command bytes
    /// big-endian (e.g. 0x0061 for `21 61`).
    pub key: u16,
    /// Signal id from the signalset (e.g. `LEAF_HVBAT_SOH`).
    pub id: String,
    pub name: String,
    pub unit: String,
    pub raw_value: i64,
    pub value: f64,
    pub text: String,
}

/// Execute one OBDb command (any service mode with a positive SID echo,
/// e.g. `0x22` -> `0x62`, `0x21` -> `0x61`) and decode all of its signals
/// from the response record after the echoed header. The request goes
/// through [`UdsClient`], so [`crate::transport::SafetyMode`] applies.
pub fn read_live_command<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    command: &ObdbCommand,
) -> Result<Vec<ObdbReading>> {
    if !command.is_live() {
        return Err(Error::Protocol(format!(
            "OBDb command mode 0x{:02X} has no convertible signals or payload",
            command.mode
        )));
    }
    if let Some(rax) = command.rax {
        client.set_response_id(request_id, rax);
    }
    let payload = command.request_payload();
    let data = client.request(request_id, &payload)?;
    let header_len = command.response_header_len();
    let expected_sid = command.mode.wrapping_add(0x40);
    if data.len() < header_len
        || data[0] != expected_sid
        || data[1..header_len] != command.cmd_bytes[..]
    {
        return Err(Error::Protocol(format!(
            "unexpected response header for mode 0x{:02X} command (expected 0x{:02X} + echo)",
            command.mode, expected_sid
        )));
    }
    let record = &data[header_len..];
    let key = command.request_key();
    let mut out = Vec::new();
    for sig in &command.signals {
        if sig.bit_len == 0 || sig.bit_len > 64 {
            continue;
        }
        let (raw_value, value, text) = if sig.bit_index % 8 == 0 && sig.bit_len % 8 == 0 {
            let def = SignalDef {
                did: key,
                name: &sig.name,
                unit: &sig.unit,
                byte_offset: sig.bit_index / 8,
                byte_length: sig.bit_len / 8,
                signed: sig.signed,
                endian: Endian::Big,
                scale: sig.scale,
                offset: sig.offset,
            };
            let r = crate::signals::decode_signal(&def, record)?;
            (r.raw_value, r.value, r.text)
        } else {
            let def = BitSignalDef {
                did: key,
                name: &sig.name,
                unit: &sig.unit,
                bit_offset: sig.bit_index,
                bit_length: sig.bit_len,
                signed: sig.signed,
                endian: Endian::Big,
                scale: sig.scale,
                offset: sig.offset,
            };
            let r = crate::signals::decode_bit_signal(&def, record)?;
            (r.raw_value, r.value, r.text)
        };
        out.push(ObdbReading {
            mode: command.mode,
            key,
            id: sig.id.clone(),
            name: sig.name.clone(),
            unit: sig.unit.clone(),
            raw_value,
            value,
            text,
        });
    }
    Ok(out)
}

/// One parsed OBDb signalset file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObdbFile {
    pub notice: Option<String>,
    pub commands: Vec<ObdbCommand>,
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
    if digits.is_empty() || !digits.len().is_multiple_of(2) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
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
                && hdr.is_none_or(|h| command.hdr.is_none() || command.hdr == Some(h))
        })
    }

    /// First live-capable command of any service mode, optionally
    /// restricted to a CAN request id (`hdr`) and to commands containing a
    /// signal whose id or name is in `wanted` (empty `wanted` = any).
    pub fn live_command_matching(
        &self,
        hdr: Option<u32>,
        wanted: &[String],
    ) -> Option<&ObdbCommand> {
        self.commands.iter().find(|command| {
            command.is_live()
                && hdr.is_none_or(|h| command.hdr.is_none() || command.hdr == Some(h))
                && (wanted.is_empty()
                    || command.signals.iter().any(|s| {
                        wanted.iter().any(|w| w == &s.id || w == &s.name)
                    }))
        })
    }
}

/// One indexed OBDb model repository found under an `obdb/` tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObdbRepoEntry {
    pub repo: String,
    /// Repository-relative path of the parsed signalset file.
    pub file: String,
    pub commands: usize,
    pub signals: usize,
    /// Signals convertible to byte-aligned [`SignalDef`]s.
    pub converted: usize,
    pub mode22: usize,
    /// Unique Mode-`0x22` DIDs in first-seen order (`0xXXXX`).
    pub dids: Vec<String>,
}

impl ObdbRepoEntry {
    pub fn to_json(&self) -> Json {
        Json::Object(vec![
            ("repo".into(), Json::String(self.repo.clone())),
            ("file".into(), Json::String(self.file.clone())),
            ("commands".into(), Json::Number(self.commands as f64)),
            ("signals".into(), Json::Number(self.signals as f64)),
            ("converted".into(), Json::Number(self.converted as f64)),
            ("mode22".into(), Json::Number(self.mode22 as f64)),
            ("dids".into(), Json::Number(self.dids.len() as f64)),
        ])
    }
}

/// Find the lexicographically first `default.json` under one repo dir.
fn find_repo_default_json(dir: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            if path.is_file() {
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("default.json"))
                {
                    found.push(path);
                }
            } else if path.is_dir() {
                walk(&path, found);
            }
        }
    }
    walk(dir, &mut found);
    found.sort();
    found.into_iter().next()
}

/// Index all OBDb model repositories under `root` (finds an `obdb`
/// subdirectory, or treats `root` as the `obdb` directory when it is named
/// `obdb`). Each immediate subdirectory is one model repo; its sorted first
/// `default.json` (nested `signalsets/v3/` or legacy top level) is parsed
/// with [`ObdbFile::parse`]. Malformed files yield zero counts but keep the
/// repo entry. Missing directory is `Error::Io`.
pub fn load_obdb_repo_index(root: &str) -> Result<Vec<ObdbRepoEntry>> {
    let base = Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let obdb_dir = if base.join("obdb").is_dir() {
        base.join("obdb")
    } else if base
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("obdb"))
    {
        base.to_path_buf()
    } else {
        return Err(Error::Io(format!("obdb directory not found under {root}")));
    };
    let entries = fs::read_dir(&obdb_dir)
        .map_err(|e| Error::Io(format!("read_dir {}: {e}", obdb_dir.display())))?;
    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .map(|p| {
            (
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                p,
            )
        })
        .collect();
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (repo, dir) in dirs {
        let Some(default_json) = find_repo_default_json(&dir) else {
            continue;
        };
        let rel = default_json
            .strip_prefix(&dir)
            .unwrap_or(&default_json)
            .to_string_lossy()
            .replace('\\', "/");
        let parsed = fs::read(&default_json).ok().and_then(|bytes| {
            let text = match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
            };
            ObdbFile::parse(&text).ok()
        });
        let mut commands = 0usize;
        let mut signals = 0usize;
        let mut converted = 0usize;
        let mut mode22 = 0usize;
        let mut dids: Vec<String> = Vec::new();
        if let Some(file) = parsed {
            commands = file.commands.len();
            for command in &file.commands {
                signals += command.signals.len();
                converted += command.to_signal_defs().len();
                if command.mode == 0x22 {
                    mode22 += 1;
                    if let Some(did) = command.did() {
                        let hex = format!("0x{did:04X}");
                        if !dids.contains(&hex) {
                            dids.push(hex);
                        }
                    }
                }
            }
        }
        out.push(ObdbRepoEntry {
            repo,
            file: rel,
            commands,
            signals,
            converted,
            mode22,
            dids,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Frame, SafetyMode};
    use crate::uds::UdsClient;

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

    /// Scripted transport: answers any single-frame request with one
    /// response payload and records what was sent.
    struct Scripted {
        response: Vec<u8>,
        sent: Vec<Vec<u8>>,
        queue: std::collections::VecDeque<Frame>,
    }

    impl crate::transport::Transport for Scripted {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            let len = (frame.data[0] & 0x0F) as usize;
            self.sent.push(frame.data[1..1 + len].to_vec());
            let mut data = vec![self.response.len() as u8];
            data.extend_from_slice(&self.response);
            self.queue.push_back(Frame::for_id(0x7BB, data));
            Ok(())
        }
        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    #[test]
    fn reads_mode21_command_live_leaf_soh() {
        // Leaf-shaped fixture: `21 61` returns `61 61 ...`; the SOH
        // signal sits at data byte 2 (bix 16), 16-bit /100 percent.
        // The response bytes are the start of the OBDb/Nissan-Leaf
        // test-case payload, which expects 79.95 %.
        let file = ObdbFile::parse(
            r#"{"commands":[
              {"hdr":"79B","rax":"7BB","cmd":{"21":"61"},"signals":[
                {"id":"LEAF_HVBAT_SOH","name":"High voltage battery health",
                 "fmt":{"bix":16,"len":16,"max":100,"div":100,"unit":"percent"}}]}]}"#,
        )
        .unwrap();
        let cmd = &file.commands[0];
        assert_eq!(cmd.mode, 0x21);
        assert_eq!(cmd.request_payload(), vec![0x21, 0x61]);
        assert_eq!(cmd.response_header_len(), 2);
        assert_eq!(cmd.request_key(), 0x0061);
        assert!(cmd.is_live());
        assert_eq!(
            file.live_command_matching(Some(0x79B), &["LEAF_HVBAT_SOH".to_string()])
                .map(|c| c.mode),
            Some(0x21)
        );
        assert!(file
            .live_command_matching(Some(0x79B), &["NOPE".to_string()])
            .is_none());
        assert!(file
            .live_command_matching(Some(0x7E0), &[])
            .is_none());
        // Signal-filter fallback (no hdr restriction) finds the Leaf SOH
        // command even when the pack ECU id does not match.
        assert_eq!(
            file.live_command_matching(None, &["LEAF_HVBAT_SOH".to_string()])
                .map(|c| (c.mode, c.hdr)),
            Some((0x21, Some(0x79B)))
        );

        // Real mode allows read-only service 0x21 (no writes possible).
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let transport = Scripted {
                response: vec![0x61, 0x61, 0x1A, 0x5E, 0x1F, 0x3B],
                sent: Vec::new(),
                queue: Default::default(),
            };
            let mut transport = transport;
            let mut client = UdsClient::new(&mut transport, mode);
            let readings = read_live_command(&mut client, 0x79B, cmd).unwrap();
            assert_eq!(transport.sent, vec![vec![0x21, 0x61]]);
            assert_eq!(readings.len(), 1);
            let r = &readings[0];
            assert_eq!(r.mode, 0x21);
            assert_eq!(r.key, 0x0061);
            assert_eq!(r.id, "LEAF_HVBAT_SOH");
            assert_eq!(r.raw_value, 7995);
            assert_eq!(r.value, 79.95);
            assert_eq!(r.text, "79.95 percent");
        }
    }

    #[test]
    fn mode21_live_rejects_wrong_response_header() {
        let file = ObdbFile::parse(
            r#"{"commands":[{"hdr":"79B","rax":"7BB","cmd":{"21":"61"},"signals":[
              {"id":"SOH","fmt":{"len":16,"div":100,"unit":"percent"}}]}]}"#,
        )
        .unwrap();
        let mut transport = Scripted {
            response: vec![0x62, 0x20, 0x01, 0x00, 0x64], // wrong echo
            sent: Vec::new(),
            queue: Default::default(),
        };
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
        let err = read_live_command(&mut client, 0x79B, &file.commands[0]).unwrap_err();
        assert!(err.to_string().contains("unexpected response header"), "{err}");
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
