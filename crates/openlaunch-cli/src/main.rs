use openlaunch_core::brands::{by_id, BrandProfile, EcuProfile, BRANDS};
use openlaunch_core::ddt4all::{Ddt4allDb, Ddt4allProject};
use openlaunch_core::elm327::{CanBus, Elm327Stream, Elm327Transport};
use openlaunch_core::sim::{routine_name, sim_key_for_seed, MockTransport, SESSION_EXTENDED};
use openlaunch_core::transport::{Error, Frame, Result, SafetyMode, Transport};
use openlaunch_core::uds::{autoscan, scan_dids, sweep, UdsClient, STANDARD_SWEEP_RANGES};

const USAGE: &str = "usage: openlaunch-cli <command> [args] [--mode sim|real] [--elm addr]\n\
commands:\n\
  brands\n\
  scan <brand>\n\
  sweep <brand>\n\
  session <brand> <ecu_index> <session_hex>          (e.g. 03 extended)\n\
  read-vin <brand> <ecu_index>\n\
  read-did <brand> <ecu_index> <did_hex>\n\
  write-did <brand> <ecu_index> <did_hex> <hex_data> (sim: session+security+write; multi-frame OK)\n\
  routine <brand> <ecu_index> <start|stop|results> <routine_id_hex>\n\
  read-dtc <brand> <ecu_index>\n\
  clear-dtc <brand> <ecu_index>\n\
  did-scan <brand> <ecu_index> <start_hex> <end_hex> (0x22 read-class DID discovery)\n\
  ddt4all-list <projects.json> [filter]\n\
  ddt4all-ecus <projects.json> <project_code|name>\n\
flags:\n\
  --mode sim|real        sim = full write tests, real = core-enforced read-only\n\
  --elm host:port        ELM327/STN ASCII over TCP (e.g. openlaunch-sim)\n\
  --elm /dev/ttyUSB0     ELM327/STN serial port (Unix; append @baud to override 115200)\n\
  --baud <n>             default serial baud rate (115200)\n\
  --bus hs|ms            select HS-CAN (default) or Ford MS-CAN on an STN adapter";

struct Parsed {
    mode: SafetyMode,
    elm: Option<String>,
    baud: u32,
    bus: CanBus,
    args: Vec<String>,
}

fn parse_args() -> Result<Parsed> {
    let mut mode = SafetyMode::Simulation;
    let mut elm = None;
    let mut baud = 115_200u32;
    let mut bus = CanBus::HighSpeed;
    let mut args = Vec::new();
    let mut it = std::env::args().skip(1).peekable();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--mode" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --mode".into()))?;
                mode = match v.as_str() {
                    "sim" => SafetyMode::Simulation,
                    "real" => SafetyMode::RealReadOnly,
                    other => return Err(Error::Protocol(format!("unknown mode {other}"))),
                };
            }
            "--real" => mode = SafetyMode::RealReadOnly,
            "--elm" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --elm".into()))?;
                elm = Some(v);
            }
            "--baud" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --baud".into()))?;
                baud = v
                    .parse::<u32>()
                    .map_err(|_| Error::Protocol(format!("bad baud rate '{v}'")))?;
            }
            "--bus" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --bus".into()))?;
                bus = CanBus::parse(&v)
                    .ok_or_else(|| Error::Protocol(format!("unknown bus '{v}' (hs|ms)")))?;
            }
            "-h" | "--help" | "help" => return Err(Error::Protocol(USAGE.into())),
            other => args.push(other.to_string()),
        }
    }
    Ok(Parsed { mode, elm, baud, bus, args })
}

enum CliTransport {
    Sim(MockTransport),
    Elm(Elm327Transport<Elm327Stream>),
}

impl Transport for CliTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        match self {
            CliTransport::Sim(t) => t.send(frame),
            CliTransport::Elm(t) => t.send(frame),
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        match self {
            CliTransport::Sim(t) => t.recv(),
            CliTransport::Elm(t) => t.recv(),
        }
    }
}

fn split_elm_addr(raw: &str, default_baud: u32) -> Result<(String, u32)> {
    if !raw.contains(':') {
        if let Some((path, baud)) = raw.rsplit_once('@') {
            let baud = baud
                .parse::<u32>()
                .map_err(|_| Error::Protocol(format!("bad serial baud '{baud}' in --elm")))?;
            return Ok((path.to_string(), baud));
        }
    }
    Ok((raw.to_string(), default_baud))
}

fn open_transport(parsed: &Parsed, brand: &'static BrandProfile) -> Result<CliTransport> {
    match &parsed.elm {
        Some(raw) => {
            let (addr, baud) = split_elm_addr(raw, parsed.baud)?;
            let mut elm = Elm327Transport::connect(&addr, baud)?;
            if parsed.bus == CanBus::MsCan {
                elm.set_can_bus(CanBus::MsCan)?;
            }
            Ok(CliTransport::Elm(elm))
        }
        None => Ok(CliTransport::Sim(MockTransport::new(brand))),
    }
}

fn brand(id: Option<&String>) -> Result<&'static BrandProfile> {
    let id = id.ok_or_else(|| Error::Protocol("missing brand\n".to_string() + USAGE))?;
    by_id(id).ok_or_else(|| Error::Protocol(format!("unknown brand '{id}' (try: brands)")))
}

fn ecu_at(brand: &'static BrandProfile, args: &[String]) -> Result<&'static EcuProfile> {
    let raw = args
        .get(2)
        .ok_or_else(|| Error::Protocol("missing ecu_index\n".to_string() + USAGE))?;
    let idx = raw
        .parse::<usize>()
        .map_err(|_| Error::Protocol(format!("bad ecu_index '{raw}'")))?;
    brand
        .ecus
        .get(idx)
        .ok_or_else(|| Error::Protocol(format!("ecu_index {idx} out of range")))
}

fn strip_hex(raw: &str) -> &str {
    raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")).unwrap_or(raw)
}

fn parse_hex_u8(args: &[String], pos: usize, what: &str) -> Result<u8> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    u8::from_str_radix(strip_hex(raw), 16)
        .map_err(|_| Error::Protocol(format!("bad {what} '{raw}' (expected hex byte, e.g. 03)")))
}

fn parse_hex_u16(args: &[String], pos: usize, what: &str) -> Result<u16> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    u16::from_str_radix(strip_hex(raw), 16)
        .map_err(|_| Error::Protocol(format!("bad {what} '{raw}' (expected hex, e.g. F199)")))
}

fn parse_hex_bytes(args: &[String], pos: usize, what: &str) -> Result<Vec<u8>> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    let s = strip_hex(raw);
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() % 2 != 0 || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "bad {what} '{raw}' (expected even-length hex, e.g. DEADBEEF)"
        )));
    }
    (0..bytes.len())
        .step_by(2)
        .map(|i| {
            let pair = std::str::from_utf8(&bytes[i..i + 2]).expect("ascii hex");
            u8::from_str_radix(pair, 16)
                .map_err(|_| Error::Protocol(format!("bad {what} '{raw}'")))
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn read_ddt4all(args: &[String]) -> Result<Ddt4allDb> {
    let path = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing projects.json path\n{USAGE}")))?;
    let input = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
    Ddt4allDb::parse(&input)
}

fn resolve_project<'a>(db: &'a Ddt4allDb, query: &str) -> Result<&'a Ddt4allProject> {
    if let Some(project) = db.by_code(query) {
        return Ok(project);
    }
    let matches = db.find(query);
    match matches.len() {
        0 => Err(Error::Protocol(format!(
            "no ddt4all project matching '{query}'"
        ))),
        1 => Ok(matches[0]),
        n => Err(Error::Protocol(format!(
            "ambiguous project query '{query}': {n} matches (use a code, e.g. {})",
            matches[0].code
        ))),
    }
}

fn opt_hex(id: Option<u32>, width: usize) -> String {
    match id {
        Some(v) => format!("\"0x{:0width$X}\"", v, width = width),
        None => "null".to_string(),
    }
}

fn run(parsed: &Parsed) -> Result<String> {
    let args = &parsed.args;
    let cmd = args
        .first()
        .ok_or_else(|| Error::Protocol(USAGE.into()))?
        .as_str();
    match cmd {
        "brands" => {
            let ids: Vec<String> = BRANDS
                .iter()
                .map(|b| format!("\"{}\"", esc(b.id)))
                .collect();
            Ok(format!("{{\"brands\":[{}]}}", ids.join(",")))
        }
        "scan" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let found = autoscan(&mut client, brand)?;
            let ecus: Vec<String> = found
                .iter()
                .map(|f| {
                    format!(
                        "{{\"name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\",\"vin\":\"{}\"}}",
                        esc(f.name),
                        f.request_id,
                        f.response_id,
                        esc(&f.vin)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"scan\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecus\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                ecus.join(",")
            ))
        }
        "sweep" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let found = sweep(&mut client, STANDARD_SWEEP_RANGES)?;
            let ecus: Vec<String> = found
                .iter()
                .map(|e| {
                    let name = brand
                        .ecus
                        .iter()
                        .find(|p| p.request_id == e.request_id)
                        .map(|p| p.name)
                        .unwrap_or("Unknown");
                    format!(
                        "{{\"name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\"}}",
                        esc(name),
                        e.request_id,
                        e.response_id
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"sweep\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecus\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                ecus.join(",")
            ))
        }
        "session" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let session = parse_hex_u8(args, 3, "session")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            client.diagnostic_session_control(ecu.request_id, session)?;
            Ok(format!(
                "{{\"command\":\"session\",\"brand\":\"{}\",\"ecu\":\"{}\",\"session\":\"0x{:02X}\",\"ok\":true}}",
                esc(brand.id),
                esc(ecu.name),
                session
            ))
        }
        "read-vin" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let vin = client.read_vin(ecu.request_id)?;
            Ok(format!(
                "{{\"command\":\"read-vin\",\"brand\":\"{}\",\"ecu\":\"{}\",\"vin\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                esc(&vin)
            ))
        }
        "read-did" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let did = parse_hex_u16(args, 3, "did")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let data = client.read_did(ecu.request_id, did)?;
            Ok(format!(
                "{{\"command\":\"read-did\",\"brand\":\"{}\",\"ecu\":\"{}\",\"did\":\"0x{:04X}\",\"data\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                did,
                hex(&data)
            ))
        }
        "write-did" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let did = parse_hex_u16(args, 3, "did")?;
            let data = parse_hex_bytes(args, 4, "data")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
            client.security_access(ecu.request_id, 0x01, sim_key_for_seed)?;
            client.write_did(ecu.request_id, did, &data)?;
            let readback = client.read_did(ecu.request_id, did)?;
            Ok(format!(
                "{{\"command\":\"write-did\",\"brand\":\"{}\",\"ecu\":\"{}\",\"did\":\"0x{:04X}\",\"written\":\"{}\",\"readback\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                did,
                hex(&data),
                hex(&readback)
            ))
        }
        "routine" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let action = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing routine action\n{USAGE}")))?;
            let rid = parse_hex_u16(args, 4, "routine_id")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            if parsed.mode == SafetyMode::Simulation {
                client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
                client.security_access(ecu.request_id, 0x01, sim_key_for_seed)?;
            }
            let record = match action.as_str() {
                "start" => client.start_routine(ecu.request_id, rid)?,
                "stop" => client.stop_routine(ecu.request_id, rid)?,
                "results" => client.routine_results(ecu.request_id, rid)?,
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown routine action '{other}' (start|stop|results)"
                    )))
                }
            };
            let status = record.first().copied().unwrap_or(0);
            Ok(format!(
                "{{\"command\":\"routine\",\"brand\":\"{}\",\"ecu\":\"{}\",\"action\":\"{}\",\"routine_id\":\"0x{:04X}\",\"routine_name\":\"{}\",\"status\":\"0x{:02X}\"}}",
                esc(brand.id),
                esc(ecu.name),
                esc(action),
                rid,
                esc(routine_name(rid).unwrap_or("unknown")),
                status
            ))
        }
        "read-dtc" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let dtcs = client.read_dtcs(ecu.request_id)?;
            let list: Vec<String> = dtcs.iter().map(|d| format!("\"{}\"", esc(d))).collect();
            Ok(format!(
                "{{\"command\":\"read-dtc\",\"brand\":\"{}\",\"ecu\":\"{}\",\"dtcs\":[{}]}}",
                esc(brand.id),
                esc(ecu.name),
                list.join(",")
            ))
        }
        "clear-dtc" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            client.clear_dtcs(ecu.request_id)?;
            Ok(format!(
                "{{\"command\":\"clear-dtc\",\"brand\":\"{}\",\"ecu\":\"{}\",\"cleared\":true}}",
                esc(brand.id),
                esc(ecu.name)
            ))
        }
        "did-scan" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let start = parse_hex_u16(args, 3, "start_did")?;
            let end = parse_hex_u16(args, 4, "end_did")?;
            if start > end {
                return Err(Error::Protocol(format!(
                    "start_did 0x{start:04X} is greater than end_did 0x{end:04X}"
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let found = scan_dids(&mut client, ecu.request_id, start, end)?;
            let dids: Vec<String> = found
                .iter()
                .map(|(did, data)| {
                    format!(
                        "{{\"did\":\"0x{:04X}\",\"data\":\"{}\"}}",
                        did,
                        hex(data)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"did-scan\",\"brand\":\"{}\",\"ecu\":\"{}\",\"mode\":\"{}\",\"range\":[\"0x{:04X}\",\"0x{:04X}\"],\"count\":{},\"dids\":[{}]}}",
                esc(brand.id),
                esc(ecu.name),
                parsed.mode.as_str(),
                start,
                end,
                dids.len(),
                dids.join(",")
            ))
        }
        "ddt4all-list" => {
            let db = read_ddt4all(args)?;
            let filter = args.get(2).map(|s| s.to_lowercase());
            let projects: Vec<&Ddt4allProject> = db
                .find("")
                .into_iter()
                .filter(|p| match &filter {
                    Some(f) => {
                        p.name.to_lowercase().contains(f) || p.code.to_lowercase().contains(f)
                    }
                    None => true,
                })
                .collect();
            let list: Vec<String> = projects
                .iter()
                .map(|p| {
                    format!(
                        "{{\"code\":\"{}\",\"name\":\"{}\",\"ecus\":{}}}",
                        esc(&p.code),
                        esc(&p.name),
                        p.ecus().len()
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"ddt4all-list\",\"count\":{},\"projects\":[{}]}}",
                list.len(),
                list.join(",")
            ))
        }
        "ddt4all-ecus" => {
            let db = read_ddt4all(args)?;
            let query = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing project code or name\n{USAGE}")))?;
            let project = resolve_project(&db, query)?;
            let ecus: Vec<String> = project
                .ecus()
                .iter()
                .map(|e| {
                    let doip = match e.doip {
                        Some(v) => v.to_string(),
                        None => "null".to_string(),
                    };
                    let key_width = if e.key <= 0xFF {
                        2
                    } else if e.key <= 0xFFF {
                        3
                    } else {
                        4
                    };
                    let key = format!("0x{:0width$X}", e.key, width = key_width);
                    format!(
                        "{{\"key\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"request_id\":{},\"response_id\":{},\"request_id_ext\":{},\"response_id_ext\":{},\"doip\":{}}}",
                        key,
                        esc(&e.name),
                        esc(&e.description),
                        opt_hex(e.request_id, 3),
                        opt_hex(e.response_id, 3),
                        opt_hex(e.request_id_ext, 8),
                        opt_hex(e.response_id_ext, 8),
                        doip
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"ddt4all-ecus\",\"project\":{{\"code\":\"{}\",\"name\":\"{}\"}},\"count\":{},\"ecus\":[{}]}}",
                esc(&project.code),
                esc(&project.name),
                ecus.len(),
                ecus.join(",")
            ))
        }
        other => Err(Error::Protocol(format!("unknown command '{other}'\n{USAGE}"))),
    }
}

fn main() {
    let output = parse_args().and_then(|p| run(&p));
    match output {
        Ok(line) => println!("{line}"),
        Err(e) => {
            eprintln!("{{\"error\":\"{}\"}}", esc(&e.to_string()));
            std::process::exit(2);
        }
    }
}
