use openlaunch_core::brands::{by_id, BrandProfile, EcuProfile, BRANDS};
use openlaunch_core::elm327::Elm327Transport;
use openlaunch_core::sim::{routine_name, sim_key_for_seed, MockTransport, SESSION_EXTENDED};
use openlaunch_core::transport::{Error, Frame, Result, SafetyMode, Transport};
use openlaunch_core::uds::{autoscan, sweep, UdsClient, STANDARD_SWEEP_RANGES};

const USAGE: &str = "usage: openlaunch-cli <command> [args] [--mode sim|real] [--elm host:port]\n\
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
flags:\n\
  --mode sim|real        sim = full write tests, real = core-enforced read-only\n\
  --elm host:port       use ELM327 ASCII over TCP instead of the in-process simulator";

struct Parsed {
    mode: SafetyMode,
    elm: Option<String>,
    args: Vec<String>,
}

fn parse_args() -> Result<Parsed> {
    let mut mode = SafetyMode::Simulation;
    let mut elm = None;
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
            "-h" | "--help" | "help" => return Err(Error::Protocol(USAGE.into())),
            other => args.push(other.to_string()),
        }
    }
    Ok(Parsed { mode, elm, args })
}

enum CliTransport {
    Sim(MockTransport),
    Elm(Elm327Transport<std::net::TcpStream>),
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

fn open_transport(parsed: &Parsed, brand: &'static BrandProfile) -> Result<CliTransport> {
    match &parsed.elm {
        Some(addr) => Elm327Transport::connect_tcp(addr).map(CliTransport::Elm),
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
