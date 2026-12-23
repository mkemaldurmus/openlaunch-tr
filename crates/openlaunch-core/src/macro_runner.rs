//! JSON TX/RX macro runner for recorded diagnostic service routines.
//!
//! Macros are plain JSON files captured from a commercial tool's serial/CAN
//! traffic (or written by hand). Each step sends one raw request payload over
//! ISO-TP and optionally checks the ECU response:
//!
//! ```json
//! {
//!   "name": "Oil service reset",
//!   "steps": [
//!     {"name": "extended session", "tx": "10 03", "expect": "50 03"},
//!     {"name": "request seed", "tx": "27 01", "expect_prefix": "67 01"},
//!     {"name": "send key", "tx": "27 02 B7 6E F3 22", "expect": "67 02"},
//!     {"name": "start routine", "tx": "31 01 FF 00", "expect_prefix": "71 01 FF 00"}
//!   ]
//! }
//! ```
//!
//! Every request goes through [`UdsClient::request_with_id`], so the core
//! [`SafetyMode`] gate is applied to each step: macros containing write
//! services are blocked in real-vehicle read-only mode before anything reaches
//! the transport.

use crate::json::{self, Json};
use crate::transport::{Error, Result, Transport};
use crate::uds::UdsClient;
use std::time::{Duration, Instant};

/// One parsed macro file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Macro {
    pub name: String,
    pub description: String,
    pub brand: Option<String>,
    /// Brand-pack ECU index override (optional; the CLI can pass one too).
    pub ecu: Option<usize>,
    /// CAN request id override for all steps (hex string or decimal number).
    pub request_id: Option<u32>,
    pub steps: Vec<MacroStep>,
}

/// One step inside a [`Macro`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroStep {
    pub name: String,
    /// Raw request payload (ISO-TP layer is added by the UDS client).
    pub tx: Option<Vec<u8>>,
    /// Optional delay before this step's request (or the whole step when `tx`
    /// is absent).
    pub delay_ms: u64,
    /// Per-step CAN request id override.
    pub request_id: Option<u32>,
    /// Exact expected response payload.
    pub expect: Option<Vec<u8>>,
    /// Expected response prefix.
    pub expect_prefix: Option<Vec<u8>>,
    /// Expected byte sequence anywhere in the response.
    pub expect_contains: Option<Vec<u8>>,
    /// Minimum response length in bytes.
    pub expect_min_len: Option<usize>,
    /// Name under which the response is saved in the run trace.
    pub save: Option<String>,
    /// Continue to later steps even when this step fails.
    pub allow_failure: bool,
}

/// One executed step in a macro run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResult {
    pub index: usize,
    pub name: String,
    pub request_id: Option<u32>,
    pub tx: Option<Vec<u8>>,
    pub response_id: Option<u32>,
    pub response: Option<Vec<u8>>,
    pub ok: bool,
    pub error: Option<String>,
    /// True when a failure was tolerated via `allow_failure`.
    pub failure_allowed: bool,
    pub saved_as: Option<String>,
    pub elapsed_ms: u64,
}

/// Result of executing a macro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroRun {
    pub name: String,
    pub passed: bool,
    pub elapsed_ms: u64,
    pub steps: Vec<StepResult>,
}

impl Macro {
    /// Parse a macro from JSON text.
    pub fn parse(input: &str) -> Result<Self> {
        let value = json::parse(input)?;
        Self::from_json(&value)
    }

    /// Build a macro from an already parsed JSON value.
    pub fn from_json(value: &Json) -> Result<Self> {
        let obj = value
            .as_object()
            .ok_or_else(|| Error::Protocol("macro must be a JSON object".into()))?;
        let name = opt_string(obj, "name")?.unwrap_or_else(|| "unnamed macro".to_string());
        let description = opt_string(obj, "description")?.unwrap_or_default();
        let brand = opt_string(obj, "brand")?;
        let ecu = match get(obj, "ecu") {
            None | Some(Json::Null) => None,
            Some(Json::Number(n)) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as usize),
            Some(_) => {
                return Err(Error::Protocol(
                    "macro field 'ecu' must be a non-negative integer".into(),
                ))
            }
        };
        let request_id = match get(obj, "request_id") {
            None | Some(Json::Null) => None,
            Some(v) => Some(parse_can_id(v, "macro request_id")?),
        };
        let steps_json = get(obj, "steps")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Protocol("macro needs a 'steps' array".into()))?;
        if steps_json.is_empty() {
            return Err(Error::Protocol("macro 'steps' array is empty".into()));
        }
        let mut steps = Vec::with_capacity(steps_json.len());
        for (i, step) in steps_json.iter().enumerate() {
            steps.push(parse_step(step, i)?);
        }
        Ok(Macro {
            name,
            description,
            brand,
            ecu,
            request_id,
            steps,
        })
    }
}

fn get<'a>(obj: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    obj.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn opt_string(obj: &[(String, Json)], key: &str) -> Result<Option<String>> {
    match get(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Error::Protocol(format!(
            "macro field '{key}' must be a string"
        ))),
    }
}

fn opt_bool(obj: &[(String, Json)], key: &str) -> Result<bool> {
    match get(obj, key) {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(Error::Protocol(format!(
            "macro field '{key}' must be a boolean"
        ))),
    }
}

fn opt_hex(obj: &[(String, Json)], key: &str) -> Result<Option<Vec<u8>>> {
    match get(obj, key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(s)) => Ok(Some(parse_hex(s, key)?)),
        Some(Json::Array(items)) => {
            // Also accept an array of hex byte strings, e.g. ["10", "03"].
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let s = item.as_str().ok_or_else(|| {
                    Error::Protocol(format!(
                        "macro field '{key}' array entries must be hex strings"
                    ))
                })?;
                let bytes = parse_hex(s, key)?;
                out.extend_from_slice(&bytes);
            }
            Ok(Some(out))
        }
        Some(_) => Err(Error::Protocol(format!(
            "macro field '{key}' must be a hex string or array of hex byte strings"
        ))),
    }
}

/// Parse a CAN id from a hex string (`"0x7E0"`, `"7E0"`) or a decimal number.
fn parse_can_id(value: &Json, what: &str) -> Result<u32> {
    match value {
        Json::Number(n) if *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 => {
            Ok(*n as u32)
        }
        Json::String(s) => {
            let t = s.trim();
            let hull = t
                .strip_prefix("0x")
                .or_else(|| t.strip_prefix("0X"))
                .unwrap_or(t);
            u32::from_str_radix(hull, 16)
                .map_err(|_| Error::Protocol(format!("bad {what} '{s}' (expected hex CAN id)")))
        }
        _ => Err(Error::Protocol(format!(
            "{what} must be a hex string or decimal number"
        ))),
    }
}

/// Parse hex bytes from strings like `"10 03"`, `"1003"` or `"0x10 0x03"`.
pub fn parse_hex(text: &str, what: &str) -> Result<Vec<u8>> {
    let mut cleaned = String::new();
    for token in text.split_whitespace() {
        let token = token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
            .unwrap_or(token);
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Protocol(format!(
                "bad {what} '{text}' (expected hex bytes, e.g. '10 03')"
            )));
        }
        cleaned.push_str(token);
    }
    if cleaned.is_empty() || cleaned.len() % 2 != 0 {
        return Err(Error::Protocol(format!(
            "bad {what} '{text}' (expected an even number of hex digits)"
        )));
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_digit(pair[0]).expect("validated hex");
        let lo = hex_digit(pair[1]).expect("validated hex");
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_step(value: &Json, index: usize) -> Result<MacroStep> {
    let obj = value.as_object().ok_or_else(|| {
        Error::Protocol(format!("macro step {} must be a JSON object", index + 1))
    })?;
    let name = opt_string(obj, "name")?.unwrap_or_else(|| format!("step {}", index + 1));
    let tx = opt_hex(obj, "tx")?;
    if tx.as_ref().is_some_and(|t| t.is_empty()) {
        return Err(Error::Protocol(format!(
            "macro step {} ('{name}'): 'tx' is empty",
            index + 1
        )));
    }
    let delay_ms = match get(obj, "delay_ms") {
        None | Some(Json::Null) => 0,
        Some(Json::Number(n)) if *n >= 0.0 && n.fract() == 0.0 && *n <= 86_400_000.0 => {
            *n as u64
        }
        Some(_) => {
            return Err(Error::Protocol(format!(
                "macro step {} ('{name}'): 'delay_ms' must be a non-negative integer",
                index + 1
            )))
        }
    };
    let request_id = match get(obj, "request_id") {
        None | Some(Json::Null) => None,
        Some(v) => Some(parse_can_id(v, "step request_id")?),
    };
    let expect = opt_hex(obj, "expect")?;
    let expect_prefix = opt_hex(obj, "expect_prefix")?;
    let expect_contains = opt_hex(obj, "expect_contains")?;
    let expect_min_len = match get(obj, "expect_min_len") {
        None | Some(Json::Null) => None,
        Some(Json::Number(n)) if *n >= 0.0 && n.fract() == 0.0 && *n <= 1_000_000.0 => {
            Some(*n as usize)
        }
        Some(_) => {
            return Err(Error::Protocol(format!(
                "macro step {} ('{name}'): 'expect_min_len' must be a non-negative integer",
                index + 1
            )))
        }
    };
    let save = opt_string(obj, "save")?;
    if save.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err(Error::Protocol(format!(
            "macro step {} ('{name}'): 'save' must not be empty",
            index + 1
        )));
    }
    let allow_failure = opt_bool(obj, "allow_failure")?;
    if tx.is_none() && delay_ms == 0 {
        return Err(Error::Protocol(format!(
            "macro step {} ('{name}'): needs 'tx' and/or 'delay_ms'",
            index + 1
        )));
    }
    if tx.is_none()
        && (expect.is_some()
            || expect_prefix.is_some()
            || expect_contains.is_some()
            || expect_min_len.is_some()
            || save.is_some())
    {
        return Err(Error::Protocol(format!(
            "macro step {} ('{name}'): response checks/save require 'tx'",
            index + 1
        )));
    }
    Ok(MacroStep {
        name,
        tx,
        delay_ms,
        request_id,
        expect,
        expect_prefix,
        expect_contains,
        expect_min_len,
        save,
        allow_failure,
    })
}

fn hex_string(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Check all configured expectations against a response payload.
fn check_expectations(step: &MacroStep, response: &[u8]) -> Result<()> {
    if let Some(expected) = &step.expect {
        if response != expected.as_slice() {
            return Err(Error::Protocol(format!(
                "response mismatch: expected [{}], got [{}]",
                hex_string(expected),
                hex_string(response)
            )));
        }
    }
    if let Some(prefix) = &step.expect_prefix {
        if !response.starts_with(prefix) {
            return Err(Error::Protocol(format!(
                "response prefix mismatch: expected [{}], got [{}]",
                hex_string(prefix),
                hex_string(response)
            )));
        }
    }
    if let Some(needle) = &step.expect_contains {
        if !contains_subslice(response, needle) {
            return Err(Error::Protocol(format!(
                "response does not contain [{}]; got [{}]",
                hex_string(needle),
                hex_string(response)
            )));
        }
    }
    if let Some(min_len) = step.expect_min_len {
        if response.len() < min_len {
            return Err(Error::Protocol(format!(
                "response too short: expected at least {min_len} byte(s), got {} ([{}])",
                response.len(),
                hex_string(response)
            )));
        }
    }
    Ok(())
}

/// Execute a parsed macro through `client` using `default_request_id` unless
/// the macro or a step overrides it.
///
/// A failed step stops the run unless `allow_failure` is set. All step
/// results are returned in the trace, including the error text; `passed` is
/// true only when every step passed.
pub fn run_macro<T: Transport>(
    client: &mut UdsClient<T>,
    macro_def: &Macro,
    default_request_id: u32,
) -> MacroRun {
    let started = Instant::now();
    let mut results = Vec::with_capacity(macro_def.steps.len());
    let mut all_ok = true;

    for (index, step) in macro_def.steps.iter().enumerate() {
        let step_start = Instant::now();
        if step.delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(step.delay_ms));
        }
        let Some(tx) = &step.tx else {
            results.push(StepResult {
                index,
                name: step.name.clone(),
                request_id: None,
                tx: None,
                response_id: None,
                response: None,
                ok: true,
                error: None,
                failure_allowed: false,
                saved_as: None,
                elapsed_ms: step_start.elapsed().as_millis() as u64,
            });
            continue;
        };

        let request_id = step
            .request_id
            .or(macro_def.request_id)
            .unwrap_or(default_request_id);
        let mut result = StepResult {
            index,
            name: step.name.clone(),
            request_id: Some(request_id),
            tx: Some(tx.clone()),
            response_id: None,
            response: None,
            ok: false,
            error: None,
            failure_allowed: false,
            saved_as: None,
            elapsed_ms: 0,
        };
        match client.request_with_id(request_id, tx) {
            Ok((response_id, response)) => {
                result.response_id = Some(response_id);
                result.response = Some(response.clone());
                match check_expectations(step, &response) {
                    Ok(()) => {
                        result.ok = true;
                        if let Some(save) = &step.save {
                            result.saved_as = Some(save.clone());
                        }
                    }
                    Err(e) => result.error = Some(e.to_string()),
                }
            }
            Err(e) => result.error = Some(e.to_string()),
        }
        result.elapsed_ms = step_start.elapsed().as_millis() as u64;
        let failed = !result.ok;
        if failed {
            all_ok = false;
            result.failure_allowed = step.allow_failure;
        }
        results.push(result);
        if failed && !step.allow_failure {
            break;
        }
    }

    MacroRun {
        name: macro_def.name.clone(),
        passed: all_ok,
        elapsed_ms: started.elapsed().as_millis() as u64,
        steps: results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::{MockTransport, WRITABLE_CODING_DID};
    use crate::transport::SafetyMode;

    const OIL_RESET_JSON: &str = r#"{
      "name": "Oil service reset",
      "description": "Recorded Renault/Dacia oil service macro",
      "brand": "renault",
      "steps": [
        {"name": "extended session", "tx": "10 03", "expect": "50 03"},
        {"name": "request seed", "tx": "27 01", "expect": "67 01 12 34 56 78"},
        {"name": "send key", "tx": "27 02 B7 6E F3 22", "expect_prefix": "67 02", "save": "security"},
        {"name": "start oil reset", "tx": "31 01 FF 00", "expect": "71 01 FF 00 01"},
        {"name": "wait", "delay_ms": 5},
        {"name": "routine result", "tx": "31 03 FF 00", "expect_contains": "FF 00", "expect_min_len": 5, "save": "status"}
      ]
    }"#;

    #[test]
    fn parses_macro_fields_and_hex_variants() {
        let m = Macro::parse(OIL_RESET_JSON).unwrap();
        assert_eq!(m.name, "Oil service reset");
        assert_eq!(m.brand.as_deref(), Some("renault"));
        assert_eq!(m.steps.len(), 6);
        assert_eq!(m.steps[0].tx.as_deref(), Some(&[0x10, 0x03][..]));
        assert_eq!(m.steps[2].save.as_deref(), Some("security"));
        assert_eq!(m.steps[4].tx, None);
        assert_eq!(m.steps[4].delay_ms, 5);

        let custom = Macro::parse(
            r#"{"request_id": "0x7DF", "steps": [
                {"tx": "010C", "expect_prefix": "41 0C"},
                {"tx": ["22", "F1", "90"], "request_id": 2016, "allow_failure": true}
            ]}"#,
        )
        .unwrap();
        assert_eq!(custom.request_id, Some(0x7DF));
        assert_eq!(custom.steps[0].tx.as_deref(), Some(&[0x01, 0x0C][..]));
        assert_eq!(
            custom.steps[1].tx.as_deref(),
            Some(&[0x22, 0xF1, 0x90][..])
        );
        assert_eq!(custom.steps[1].request_id, Some(2016));
        assert!(custom.steps[1].allow_failure);
    }

    #[test]
    fn rejects_malformed_macros() {
        assert!(Macro::parse("[]").is_err());
        assert!(Macro::parse(r#"{"name":"x"}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[]}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[{}]}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[{"tx":"10 0"}]}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[{"tx":"GG"}]}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[{"delay_ms":1,"expect":"50"}]}"#).is_err());
        assert!(Macro::parse(r#"{"steps":[{"tx":"10 03","delay_ms":-1}]}"#).is_err());
        assert!(parse_hex("0x10 0x03", "tx").unwrap() == vec![0x10, 0x03]);
    }

    #[test]
    fn runs_oil_reset_macro_in_simulator() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let m = Macro::parse(OIL_RESET_JSON).unwrap();
        let req = brand.ecus[0].request_id;
        let run = run_macro(&mut client, &m, req);
        assert!(run.passed, "steps: {:?}", run.steps);
        assert_eq!(run.steps.len(), 6);
        assert_eq!(run.steps[0].response.as_deref(), Some(&[0x50, 0x03][..]));
        assert_eq!(run.steps[0].response_id, Some(0x7E8));
        assert_eq!(run.steps[2].saved_as.as_deref(), Some("security"));
        assert!(run.steps.iter().all(|s| s.ok && s.error.is_none()));
    }

    #[test]
    fn runs_write_did_and_obd_macros() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        let m = Macro::parse(
            r#"{"name":"coding write","steps":[
                {"tx":"10 03","expect":"50 03"},
                {"tx":"27 01","expect_prefix":"67 01"},
                {"tx":"27 02 B7 6E F3 22","expect":"67 02"},
                {"tx":"2E F1 99 DE AD BE EF","expect":"6E F1 99"},
                {"tx":"22 F1 99","expect":"62 F1 99 DE AD BE EF","save":"coding"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &m, req);
        assert!(run.passed, "steps: {:?}", run.steps);
        assert_eq!(
            client.read_did(req, WRITABLE_CODING_DID).unwrap(),
            vec![0xDE, 0xAD, 0xBE, 0xEF]
        );

        // OBD-II macro through functional id 0x7DF and steps with a per-step id.
        let obd = Macro::parse(
            r#"{"name":"obd rpm","request_id":"0x7DF","steps":[
                {"tx":"01 0C","expect_prefix":"41 0C","expect_min_len":4},
                {"tx":"22 F1 90","expect_prefix":"62 F1 90","request_id":"0x7E0"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &obd, 0x123);
        assert!(run.passed, "steps: {:?}", run.steps);
        assert_eq!(run.steps[0].request_id, Some(0x7DF));
        assert_eq!(run.steps[1].request_id, Some(0x7E0));
        assert_eq!(run.steps[0].tx.as_deref(), Some(&[0x01, 0x0C][..]));
    }

    #[test]
    fn expectation_failure_and_allow_failure_trace() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let req = brand.ecus[0].request_id;
        let m = Macro::parse(
            r#"{"steps":[
                {"name":"wrong","tx":"22 F1 90","expect":"62 F1 90 00"},
                {"name":"skipped","tx":"22 F1 90","expect_prefix":"62 F1 90"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &m, req);
        assert!(!run.passed);
        assert_eq!(run.steps.len(), 1);
        assert!(!run.steps[0].ok);
        assert!(run.steps[0].error.as_deref().unwrap().contains("mismatch"));
        assert_eq!(run.steps[0].response_id, Some(0x7E8));

        let m = Macro::parse(
            r#"{"steps":[
                {"name":"allowed","tx":"22 12 34","expect_prefix":"62 12 34","allow_failure":true},
                {"name":"still runs","tx":"22 F1 90","expect_prefix":"62 F1 90"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &m, req);
        assert!(!run.passed);
        assert_eq!(run.steps.len(), 2);
        assert!(run.steps[0].failure_allowed);
        assert!(!run.steps[0].ok);
        assert!(run.steps[1].ok);
    }

    #[test]
    fn real_readonly_blocks_write_macro_before_transport() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::RealReadOnly);
        let req = brand.ecus[0].request_id;
        let m = Macro::parse(
            r#"{"name":"write attempt","steps":[
                {"name":"unlock session","tx":"10 03","expect":"50 03"},
                {"name":"write coding","tx":"2E F1 99 DE AD BE EF","expect":"6E F1 99"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &m, req);
        assert!(!run.passed);
        assert_eq!(run.steps.len(), 1);
        assert!(run.steps[0].error.as_deref().unwrap().contains("blocked"));
        assert!(run.steps[0].response.is_none());
        assert!(!run.steps[0].ok);

        // Read-only macro still works in real mode.
        let read = Macro::parse(
            r#"{"steps":[
                {"tx":"22 F1 90","expect_prefix":"62 F1 90"},
                {"tx":"19 02 FF","expect_prefix":"59 02 FF"}
            ]}"#,
        )
        .unwrap();
        let run = run_macro(&mut client, &read, req);
        assert!(run.passed, "steps: {:?}", run.steps);
        assert_eq!(run.steps.len(), 2);
        // Simulator state is untouched (DTCs still present, coding default,
        // session stayed default).
        assert!(!client.read_dtcs(req).unwrap().is_empty());
    }
}
