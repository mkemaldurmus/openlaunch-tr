use openlaunch_core::brands::{by_id, BrandProfile, EcuProfile, BRANDS};
use openlaunch_core::ddt4all::{Ddt4allDb, Ddt4allProject};
use openlaunch_core::dtc::{describe_or_generic, failure_type_name};
use openlaunch_core::elm327::{CanBus, Elm327Stream, Elm327Transport};
use openlaunch_core::functions::{self as functions, FunctionAction};
use openlaunch_core::health::build_health_report;
use openlaunch_core::macro_runner::{run_macro, Macro, MacroRun};
use openlaunch_core::obd::{pid_meta, ObdClient, PidReading};
use openlaunch_core::sim::{
    routine_name, routine_status_name, sim_key_for_seed, MockTransport, SESSION_EXTENDED,
};
#[cfg(target_os = "linux")]
use openlaunch_core::socketcan::SocketCanTransport;
use openlaunch_core::transport::{Error, Frame, Result, SafetyMode, Transport};
use openlaunch_core::uds::{autoscan, scan_dids, sweep, UdsClient, STANDARD_SWEEP_RANGES};

const USAGE: &str = "usage: openlaunch-cli <command> [args] [--mode sim|real] [--elm addr | --can iface]\n\
commands:\n\
  brands\n\
  health <brand> [out.json]                          read-only full vehicle health report\n\
  raw <brand> <ecu_index> <hex_payload>              raw UDS request via ISO-TP (mode-gated)\n\
  obd-raw <brand> <hex_payload>                      raw OBD-II request via functional 0x7DF\n\
  functions <brand>                                  guided service functions offered for brand\n\
  function <brand> <function_id> [run|start|stop|status] [ecu_index]  run guided function\n\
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
  obd-pids <brand>                                   supported OBD-II Mode 01 PIDs\n\
  obd-status <brand>                                 MIL, DTC count and readiness monitors\n\
  obd-read <brand> <pid_hex>                         read/decode one OBD-II PID\n\
  obd-live <brand> <pid_hex,pid_hex,...> [samples]   sample PIDs (default 1; --interval-ms)\n\
  obd-log <brand> <pid_hex,...> <samples> <out.jsonl> log live PID samples as JSON Lines\n\
  obd-dtc <brand> [stored|pending|permanent|all]     generic OBD-II DTCs + descriptions\n\
  obd-clear-dtc <brand>                              OBD Mode 04 (blocked in --mode real)\n\
  obd-freeze <brand>                                 Mode 02 freeze-frame DTC + PIDs\n\
  obd-info <brand>                                   Mode 09 VIN, calibration IDs, CVN, ECU name\n\
  macro <brand> <macro.json> [ecu_index]             run a recorded TX/RX JSON macro (exit 2 if failed)\n\
  ddt4all-list <projects.json> [filter]\n\
  ddt4all-ecus <projects.json> <project_code|name>\n\
flags:\n\
  --mode sim|real        sim = full write tests, real = core-enforced read-only\n\
  --elm host:port        ELM327/STN ASCII over TCP (e.g. openlaunch-sim)\n\
  --elm /dev/ttyUSB0     ELM327/STN serial port (Unix; append @baud to override 115200)\n\
  --baud <n>             default serial baud rate (115200)\n\
  --bus hs|ms            select HS-CAN (default) or Ford MS-CAN on an STN adapter\n\
  --can <iface>          Linux SocketCAN raw transport (e.g. can0 or virtual vcan0)\n\
  --interval-ms <n>      delay between obd-live samples (default 200)";

struct Parsed {
    mode: SafetyMode,
    elm: Option<String>,
    can: Option<String>,
    baud: u32,
    bus: CanBus,
    interval_ms: u64,
    args: Vec<String>,
}

fn parse_args() -> Result<Parsed> {
    let mut mode = SafetyMode::Simulation;
    let mut elm = None;
    let mut can = None;
    let mut baud = 115_200u32;
    let mut bus = CanBus::HighSpeed;
    let mut interval_ms = 200u64;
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
            "--can" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --can".into()))?;
                can = Some(v);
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
            "--interval-ms" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --interval-ms".into()))?;
                interval_ms = v
                    .parse::<u64>()
                    .map_err(|_| Error::Protocol(format!("bad interval_ms '{v}'")))?;
            }
            "-h" | "--help" | "help" => return Err(Error::Protocol(USAGE.into())),
            other => args.push(other.to_string()),
        }
    }
    if elm.is_some() && can.is_some() {
        return Err(Error::Protocol("use either --elm or --can, not both".into()));
    }
    Ok(Parsed { mode, elm, can, baud, bus, interval_ms, args })
}

enum CliTransport {
    Sim(MockTransport),
    Elm(Elm327Transport<Elm327Stream>),
    #[cfg(target_os = "linux")]
    Can(SocketCanTransport),
}

impl Transport for CliTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        match self {
            CliTransport::Sim(t) => t.send(frame),
            CliTransport::Elm(t) => t.send(frame),
            #[cfg(target_os = "linux")]
            CliTransport::Can(t) => t.send(frame),
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        match self {
            CliTransport::Sim(t) => t.recv(),
            CliTransport::Elm(t) => t.recv(),
            #[cfg(target_os = "linux")]
            CliTransport::Can(t) => t.recv(),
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
    if let Some(iface) = &parsed.can {
        #[cfg(target_os = "linux")]
        {
            return Ok(CliTransport::Can(SocketCanTransport::open(iface)?));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = iface;
            return Err(Error::Protocol(
                "--can (SocketCAN) is only supported on Linux; use --elm host:port elsewhere".into(),
            ));
        }
    }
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

fn hex_spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn opt_str_json(value: Option<&str>) -> String {
    match value {
        Some(s) => format!("\"{}\"", esc(s)),
        None => "null".to_string(),
    }
}

fn opt_hex_json(id: Option<u32>) -> String {
    match id {
        Some(v) => format!("\"0x{v:X}\""),
        None => "null".to_string(),
    }
}

fn macro_run_json(
    run: &MacroRun,
    brand: &BrandProfile,
    file: &str,
    mode: SafetyMode,
    ecu_name: &str,
) -> String {
    let steps: Vec<String> = run
        .steps
        .iter()
        .map(|s| {
            format!(
                "{{\"index\":{},\"name\":\"{}\",\"request_id\":{},\"tx\":{},\"response_id\":{},\"response\":{},\"ok\":{},\"error\":{},\"failure_allowed\":{},\"saved_as\":{},\"elapsed_ms\":{}}}",
                s.index,
                esc(&s.name),
                opt_hex_json(s.request_id),
                s.tx.as_deref()
                    .map(|b| format!("\"{}\"", hex_spaced(b)))
                    .unwrap_or_else(|| "null".into()),
                opt_hex_json(s.response_id),
                s.response
                    .as_deref()
                    .map(|b| format!("\"{}\"", hex_spaced(b)))
                    .unwrap_or_else(|| "null".into()),
                s.ok,
                opt_str_json(s.error.as_deref()),
                s.failure_allowed,
                opt_str_json(s.saved_as.as_deref()),
                s.elapsed_ms
            )
        })
        .collect();
    let failed_index = run.steps.iter().position(|s| !s.ok);
    let failed_json = match failed_index {
        Some(i) => format!(
            "{{\"index\":{},\"name\":\"{}\"}}",
            run.steps[i].index,
            esc(&run.steps[i].name)
        ),
        None => "null".to_string(),
    };
    format!(
        "{{\"command\":\"macro\",\"brand\":\"{}\",\"ecu\":\"{}\",\"file\":\"{}\",\"name\":\"{}\",\"mode\":\"{}\",\"passed\":{},\"failed_step\":{},\"elapsed_ms\":{},\"steps\":[{}]}}",
        esc(brand.id),
        esc(ecu_name),
        esc(file),
        esc(&run.name),
        mode.as_str(),
        run.passed,
        failed_json,
        run.elapsed_ms,
        steps.join(",")
    )
}

fn parse_pid_list(raw: &str) -> Result<Vec<u8>> {
    let mut pids = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let pid = u8::from_str_radix(strip_hex(part), 16).map_err(|_| {
            Error::Protocol(format!("bad pid '{part}' (expected hex byte, e.g. 0C)"))
        })?;
        pids.push(pid);
    }
    if pids.is_empty() {
        return Err(Error::Protocol("at least one PID is required".into()));
    }
    Ok(pids)
}

fn parse_samples(raw: Option<&String>) -> Result<u32> {
    let samples = match raw {
        Some(raw) => raw
            .parse::<u32>()
            .map_err(|_| Error::Protocol(format!("bad sample count '{raw}'")))?,
        None => 1,
    };
    if samples == 0 {
        return Err(Error::Protocol("sample count must be >= 1".into()));
    }
    Ok(samples)
}

fn sample_delay(parsed: &Parsed, index: u32) -> Result<()> {
    if index > 0 && parsed.interval_ms > 0 {
        if parsed.interval_ms > 3_600_000 {
            return Err(Error::Protocol("--interval-ms is too large".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(parsed.interval_ms));
    }
    Ok(())
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn pid_reading_json(r: &PidReading) -> String {
    let value = match r.value {
        Some(v) if v.is_finite() => format!("{v}"),
        _ => "null".to_string(),
    };
    format!(
        "{{\"pid\":\"0x{:02X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw\":\"{}\"}}",
        r.pid,
        esc(r.name),
        value,
        esc(r.unit),
        esc(&r.text),
        hex(&r.raw)
    )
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
        "health" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let report = build_health_report(&mut transport, brand, parsed.mode);
            let text = report.to_json_string();
            if let Some(path) = args.get(2) {
                std::fs::write(path, format!("{text}\n"))
                    .map_err(|e| Error::Io(format!("write {path}: {e}")))?;
            }
            Ok(text)
        }
        "raw" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let payload = parse_hex_bytes(args, 3, "payload")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let (response_id, data) = client.request_with_id(ecu.request_id, &payload)?;
            Ok(format!(
                "{{\"command\":\"raw\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"tx\":\"{}\",\"response_id\":\"0x{:03X}\",\"response\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ecu.request_id,
                hex_spaced(&payload),
                response_id,
                hex_spaced(&data)
            ))
        }
        "obd-raw" => {
            let brand = brand(args.get(1))?;
            let payload = parse_hex_bytes(args, 2, "payload")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let (response_id, data) = obd.raw_request(&payload)?;
            Ok(format!(
                "{{\"command\":\"obd-raw\",\"brand\":\"{}\",\"mode\":\"{}\",\"request_id\":\"0x{:03X}\",\"tx\":\"{}\",\"response_id\":\"0x{:03X}\",\"response\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                obd.request_id(),
                hex_spaced(&payload),
                response_id,
                hex_spaced(&data)
            ))
        }
        "functions" => {
            let brand = brand(args.get(1))?;
            let list: Vec<String> = functions::for_brand(brand.id)
                .into_iter()
                .map(|f| {
                    let (idx, ecu_name, request_id) =
                        match functions::resolve_ecu_index(brand, f.role) {
                            Some(i) => {
                                let e = &brand.ecus[i];
                                (
                                    i.to_string(),
                                    format!("\"{}\"", esc(e.name)),
                                    format!("\"0x{:03X}\"", e.request_id),
                                )
                            }
                            None => ("null".into(), "null".into(), "null".into()),
                        };
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"routine_id\":\"0x{:04X}\",\"ecu_role\":\"{}\",\"ecu_index\":{},\"ecu_name\":{},\"request_id\":{},\"requires_security\":{},\"notes\":\"{}\"}}",
                        esc(f.id),
                        esc(f.name),
                        esc(f.description),
                        f.routine_id,
                        f.role.as_str(),
                        idx,
                        ecu_name,
                        request_id,
                        f.requires_security,
                        esc(f.notes)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"functions\",\"brand\":\"{}\",\"count\":{},\"functions\":[{}]}}",
                esc(brand.id),
                list.len(),
                list.join(",")
            ))
        }
        "function" => {
            let brand = brand(args.get(1))?;
            let id = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing function_id\n{USAGE}")))?;
            let f = functions::by_id(id).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown service function '{id}' (try: functions {})",
                    brand.id
                ))
            })?;
            if !f.brands.iter().any(|b| b.eq_ignore_ascii_case(brand.id)) {
                return Err(Error::Protocol(format!(
                    "function '{}' is not offered for brand '{}' (try: functions {})",
                    f.id, brand.id, brand.id
                )));
            }
            let action = match args.get(3) {
                Some(raw) => FunctionAction::parse(raw).ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown function action '{raw}' (run|start|stop|status)"
                    ))
                })?,
                None => FunctionAction::Run,
            };
            let ecu_override = match args.get(4) {
                Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad ecu_index '{raw}'"))
                })?),
                None => None,
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let run =
                functions::run_function(&mut client, brand, f, action, ecu_override)?;
            let stages: Vec<String> = run
                .stages
                .iter()
                .map(|s| {
                    format!(
                        "{{\"action\":\"{}\",\"status\":{},\"status_name\":\"{}\",\"record\":\"{}\"}}",
                        s.action,
                        s.status,
                        routine_status_name(s.status),
                        hex_spaced(&s.record)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"function\",\"brand\":\"{}\",\"mode\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"routine_id\":\"0x{:04X}\",\"ecu_index\":{},\"ecu_name\":\"{}\",\"action\":\"{}\",\"status\":{},\"status_name\":\"{}\",\"record\":\"{}\",\"stages\":[{}],\"requires_security\":{},\"notes\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(run.function_id),
                esc(run.function_name),
                esc(f.description),
                run.routine_id,
                run.ecu_index,
                esc(run.ecu_name),
                run.action.as_str(),
                run.status,
                routine_status_name(run.status),
                hex_spaced(&run.record),
                stages.join(","),
                f.requires_security,
                esc(f.notes)
            ))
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
            let records = client.read_dtc_records(ecu.request_id)?;
            let list: Vec<String> = records
                .iter()
                .map(|d| format!("\"{}\"", esc(&d.code)))
                .collect();
            let details: Vec<String> = records
                .iter()
                .map(|d| {
                    format!(
                        "{{\"code\":\"{}\",\"description\":\"{}\",\"failure_type\":\"0x{:02X}\",\"failure_type_name\":\"{}\",\"status\":\"0x{:02X}\"}}",
                        esc(&d.code),
                        esc(describe_or_generic(&d.code)),
                        d.failure_type,
                        esc(failure_type_name(d.failure_type)),
                        d.status
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"read-dtc\",\"brand\":\"{}\",\"ecu\":\"{}\",\"dtcs\":[{}],\"details\":[{}]}}",
                esc(brand.id),
                esc(ecu.name),
                list.join(","),
                details.join(",")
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
        "obd-pids" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let pids = obd.all_supported_pids()?;
            let list: Vec<String> = pids
                .iter()
                .map(|pid| {
                    let meta = pid_meta(*pid);
                    format!(
                        "{{\"pid\":\"0x{:02X}\",\"name\":\"{}\",\"bytes\":{}}}",
                        pid,
                        esc(meta.map(|m| m.name).unwrap_or("Manufacturer-specific / unknown")),
                        meta.map(|m| m.bytes).unwrap_or(0)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-pids\",\"brand\":\"{}\",\"mode\":\"{}\",\"count\":{},\"pids\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                pids.len(),
                list.join(",")
            ))
        }
        "obd-status" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let status = obd.monitor_status()?;
            let monitors: Vec<String> = status
                .monitors
                .iter()
                .map(|m| {
                    format!(
                        "{{\"name\":\"{}\",\"supported\":{},\"complete\":{}}}",
                        esc(m.name),
                        m.supported,
                        m.complete
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-status\",\"brand\":\"{}\",\"mode\":\"{}\",\"mil\":{},\"dtc_count\":{},\"ignition\":\"{}\",\"readiness_complete\":{},\"monitors\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                status.mil_on,
                status.dtc_count,
                if status.compression_ignition { "diesel" } else { "spark" },
                status.readiness_complete(),
                monitors.join(",")
            ))
        }
        "obd-read" => {
            let brand = brand(args.get(1))?;
            let pid = parse_hex_u8(args, 2, "pid")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let reading = obd.read_pid(pid)?;
            Ok(format!(
                "{{\"command\":\"obd-read\",\"brand\":\"{}\",\"mode\":\"{}\",\"reading\":{}}}",
                esc(brand.id),
                parsed.mode.as_str(),
                pid_reading_json(&reading)
            ))
        }
        "obd-live" | "obd-log" => {
            let log_mode = cmd == "obd-log";
            let brand = brand(args.get(1))?;
            let raw_pids = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing pid list\n{USAGE}")))?;
            let pids = parse_pid_list(raw_pids)?;
            let samples = parse_samples(args.get(3))?;
            let log_path = if log_mode {
                Some(
                    args.get(4)
                        .ok_or_else(|| Error::Protocol(format!("missing out.jsonl\n{USAGE}")))?,
                )
            } else {
                None
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut rows: Vec<(u128, String)> = Vec::new();
            for i in 0..samples {
                sample_delay(parsed, i)?;
                let mut readings = Vec::new();
                for &pid in &pids {
                    let reading = obd.read_pid(pid)?;
                    readings.push(pid_reading_json(&reading));
                }
                rows.push((now_ms(), readings.join(",")));
            }
            if let Some(path) = log_path {
                let mut file = String::new();
                for (ts, readings) in &rows {
                    file.push_str(&format!(
                        "{{\"t_ms\":{ts},\"brand\":\"{}\",\"mode\":\"{}\",\"readings\":[{}]}}\n",
                        esc(brand.id),
                        parsed.mode.as_str(),
                        readings
                    ));
                }
                std::fs::write(path, file)
                    .map_err(|e| Error::Io(format!("write {path}: {e}")))?;
                let pid_labels: Vec<String> = pids
                    .iter()
                    .map(|p| format!("\"0x{p:02X}\""))
                    .collect();
                return Ok(format!(
                    "{{\"command\":\"obd-log\",\"brand\":\"{}\",\"mode\":\"{}\",\"file\":\"{}\",\"samples\":{},\"pids\":[{}]}}",
                    esc(brand.id),
                    parsed.mode.as_str(),
                    esc(path),
                    samples,
                    pid_labels.join(",")
                ));
            }
            let json_rows: Vec<String> = rows
                .iter()
                .map(|(ts, readings)| format!("{{\"t_ms\":{ts},\"readings\":[{readings}]}}"))
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-live\",\"brand\":\"{}\",\"mode\":\"{}\",\"samples\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                json_rows.join(",")
            ))
        }
        "obd-dtc" => {
            let brand = brand(args.get(1))?;
            let kind = args.get(2).map(|s| s.as_str()).unwrap_or("stored");
            if !matches!(kind, "stored" | "pending" | "permanent" | "all") {
                return Err(Error::Protocol(format!(
                    "unknown obd-dtc kind '{kind}' (stored|pending|permanent|all)"
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut sections = Vec::new();
            let mut pairs: Vec<(&str, Vec<String>)> = Vec::new();
            if kind == "stored" || kind == "all" {
                pairs.push(("stored", obd.stored_dtcs()?));
            }
            if kind == "pending" || kind == "all" {
                pairs.push(("pending", obd.pending_dtcs()?));
            }
            if kind == "permanent" || kind == "all" {
                pairs.push(("permanent", obd.permanent_dtcs()?));
            }
            for (name, codes) in pairs {
                let list: Vec<String> = codes
                    .iter()
                    .map(|code| {
                        format!(
                            "{{\"code\":\"{}\",\"description\":\"{}\"}}",
                            esc(code),
                            esc(describe_or_generic(code))
                        )
                    })
                    .collect();
                sections.push(format!("\"{name}\":[{}]", list.join(",")));
            }
            Ok(format!(
                "{{\"command\":\"obd-dtc\",\"brand\":\"{}\",\"mode\":\"{}\",{}}}",
                esc(brand.id),
                parsed.mode.as_str(),
                sections.join(",")
            ))
        }
        "obd-clear-dtc" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            obd.clear_dtcs()?;
            Ok(format!(
                "{{\"command\":\"obd-clear-dtc\",\"brand\":\"{}\",\"mode\":\"{}\",\"cleared\":true}}",
                esc(brand.id),
                parsed.mode.as_str()
            ))
        }
        "obd-freeze" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let frame = obd.read_freeze_frame()?;
            let json = match frame {
                Some(ff) => {
                    let readings: Vec<String> =
                        ff.pids.iter().map(pid_reading_json).collect();
                    format!(
                        "{{\"dtc\":\"{}\",\"dtc_description\":\"{}\",\"pids\":[{}]}}",
                        esc(&ff.dtc),
                        esc(describe_or_generic(&ff.dtc)),
                        readings.join(",")
                    )
                }
                None => "null".to_string(),
            };
            Ok(format!(
                "{{\"command\":\"obd-freeze\",\"brand\":\"{}\",\"mode\":\"{}\",\"freeze_frame\":{json}}}",
                esc(brand.id),
                parsed.mode.as_str()
            ))
        }
        "obd-info" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let info = obd.vehicle_info()?;
            let cals: Vec<String> = info
                .calibration_ids
                .iter()
                .map(|c| format!("\"{}\"", esc(c)))
                .collect();
            let cvns: Vec<String> = info
                .cvns
                .iter()
                .map(|c| format!("\"{}\"", hex(c)))
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-info\",\"brand\":\"{}\",\"mode\":\"{}\",\"vin\":\"{}\",\"calibration_ids\":[{}],\"cvns\":[{}],\"ecu_name\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(&info.vin),
                cals.join(","),
                cvns.join(","),
                esc(&info.ecu_name)
            ))
        }
        "macro" => {
            let brand = brand(args.get(1))?;
            let path = args.get(2).ok_or_else(|| {
                Error::Protocol(format!("missing macro JSON path\n{USAGE}"))
            })?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let m = Macro::parse(&input)?;
            let ecu_idx = match args.get(3) {
                Some(raw) => raw
                    .parse::<usize>()
                    .map_err(|_| Error::Protocol(format!("bad ecu_index '{raw}'")))?,
                None => m.ecu.unwrap_or(0),
            };
            let ecu = brand.ecus.get(ecu_idx).ok_or_else(|| {
                Error::Protocol(format!("ecu_index {ecu_idx} out of range"))
            })?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = UdsClient::new(&mut transport, parsed.mode);
            let run = run_macro(&mut client, &m, ecu.request_id);
            let json = macro_run_json(&run, brand, path, parsed.mode, ecu.name);
            if run.passed {
                Ok(json)
            } else {
                println!("{json}");
                let _ = std::io::Write::flush(&mut std::io::stdout());
                std::process::exit(2);
            }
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
