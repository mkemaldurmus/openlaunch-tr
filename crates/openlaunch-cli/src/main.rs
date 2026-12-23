use openlaunch_core::brands::{by_id, BrandProfile, BRANDS};
use openlaunch_core::sim::MockTransport;
use openlaunch_core::transport::{Error, Result, SafetyMode};
use openlaunch_core::uds::{autoscan, UdsClient};

const USAGE: &str = "usage: openlaunch-cli <command> [brand] [ecu_index] [--mode sim|real]\n\
commands: brands | scan <brand> | read-vin <brand> <ecu_index> | \
read-dtc <brand> <ecu_index> | clear-dtc <brand> <ecu_index>";

struct Parsed {
    mode: SafetyMode,
    args: Vec<String>,
}

fn parse_args() -> Result<Parsed> {
    let mut mode = SafetyMode::Simulation;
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
            "-h" | "--help" | "help" => return Err(Error::Protocol(USAGE.into())),
            other => args.push(other.to_string()),
        }
    }
    Ok(Parsed { mode, args })
}

fn brand(id: Option<&String>) -> Result<&'static BrandProfile> {
    let id = id.ok_or_else(|| Error::Protocol("missing brand\n".to_string() + USAGE))?;
    by_id(id).ok_or_else(|| Error::Protocol(format!("unknown brand '{id}' (try: brands)")))
}

fn ecu_index(args: &[String]) -> Result<usize> {
    let raw = args
        .get(2)
        .ok_or_else(|| Error::Protocol("missing ecu_index\n".to_string() + USAGE))?;
    raw.parse::<usize>()
        .map_err(|_| Error::Protocol(format!("bad ecu_index '{raw}'")))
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
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, parsed.mode);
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
        "read-vin" => {
            let brand = brand(args.get(1))?;
            let idx = ecu_index(args)?;
            let ecu = brand
                .ecus
                .get(idx)
                .ok_or_else(|| Error::Protocol(format!("ecu_index {idx} out of range")))?;
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, parsed.mode);
            let vin = client.read_vin(ecu.request_id)?;
            Ok(format!(
                "{{\"command\":\"read-vin\",\"brand\":\"{}\",\"ecu\":\"{}\",\"vin\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                esc(&vin)
            ))
        }
        "read-dtc" => {
            let brand = brand(args.get(1))?;
            let idx = ecu_index(args)?;
            let ecu = brand
                .ecus
                .get(idx)
                .ok_or_else(|| Error::Protocol(format!("ecu_index {idx} out of range")))?;
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, parsed.mode);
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
            let idx = ecu_index(args)?;
            let ecu = brand
                .ecus
                .get(idx)
                .ok_or_else(|| Error::Protocol(format!("ecu_index {idx} out of range")))?;
            let mut mock = MockTransport::new(brand);
            let mut client = UdsClient::new(&mut mock, parsed.mode);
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
