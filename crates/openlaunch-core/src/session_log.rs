//! Automatic real-session "black box" transport.
//!
//! [`LoggingTransport`] wraps any [`Transport`] and records every raw TX/RX
//! frame to two files in the session directory (default `sessions/`):
//!
//! * `<YYYY-MM-DD>_<VIN>.jsonl` — one JSON object per frame with timestamp,
//!   direction (`tx`/`rx`), CAN id, extended flag and payload hex;
//! * `<YYYY-MM-DD>_<VIN>.candump` — canonical `candump -L` lines
//!   `(<unix>.<usec>) <iface> <id>#<hex>` directly consumable by
//!   `tools/replay_ecu.py --candump` and can-utils.
//!
//! If the VIN is not known when the connection opens the files use
//! `unknown`; as soon as a response frame containing a valid 17-character
//! VIN (UDS DID `0xF190` or OBD Mode 09 PID 02) is seen on the bus, the
//! logger renames both files to `<date>_<VIN>.*` and keeps recording.
//! Writes are flushed per frame so an unexpected cable pull does not lose
//! the frames captured before it.

use crate::isotp::Reassembler;
use crate::json::Json;
use crate::transport::{Error, Frame, Result, Transport};
use crate::vin::{find_vin_in_bytes, validate_vin};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default directory for automatic real-session logs.
pub const DEFAULT_SESSION_DIR: &str = "sessions";

/// Paths of the two session log files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLogPaths {
    pub jsonl: PathBuf,
    pub candump: PathBuf,
}

/// Transport wrapper that logs all raw frames and learns the VIN.
pub struct LoggingTransport<T: Transport> {
    inner: T,
    dir: PathBuf,
    date: String,
    vin: String,
    iface: String,
    jsonl_path: PathBuf,
    candump_path: PathBuf,
    jsonl_file: File,
    candump_file: File,
    sniffer: HashMap<u32, Reassembler>,
    started_utc_ms: u64,
}

impl<T: Transport> LoggingTransport<T> {
    /// Wrap `inner` and open (append) session files under `dir`. `vin` may be
    /// `None`; it defaults to `unknown` until sniffed from bus traffic.
    pub fn new(
        inner: T,
        dir: impl AsRef<Path>,
        vin: Option<&str>,
        iface: impl Into<String>,
    ) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir)
            .map_err(|e| Error::Io(format!("create session dir {}: {e}", dir.display())))?;
        let (date, started_utc_ms) = utc_date_and_millis();
        let vin = normalize_vin(vin.unwrap_or("unknown"));
        let iface = sanitize_iface(&iface.into());
        let (jsonl_path, candump_path) = session_paths(&dir, &date, &vin);
        let jsonl_file = open_append(&jsonl_path)?;
        let candump_file = open_append(&candump_path)?;
        Ok(LoggingTransport {
            inner,
            dir,
            date,
            vin,
            iface,
            jsonl_path,
            candump_path,
            jsonl_file,
            candump_file,
            sniffer: HashMap::new(),
            started_utc_ms,
        })
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    pub fn into_inner(self) -> T {
        self.inner
    }

    pub fn paths(&self) -> SessionLogPaths {
        SessionLogPaths {
            jsonl: self.jsonl_path.clone(),
            candump: self.candump_path.clone(),
        }
    }

    pub fn vin(&self) -> &str {
        &self.vin
    }

    pub fn started_utc_ms(&self) -> u64 {
        self.started_utc_ms
    }

    /// Explicitly set the VIN and rename the open log files from
    /// `<date>_unknown.*` (or a previous VIN) to `<date>_<VIN>.*`.
    pub fn set_vin(&mut self, vin: &str) -> Result<()> {
        let normalized = validate_vin(vin)?;
        if normalized == self.vin {
            return Ok(());
        }
        self.jsonl_file.flush().ok();
        self.candump_file.flush().ok();
        let (new_jsonl, new_candump) = session_paths(&self.dir, &self.date, &normalized);
        move_or_append(&self.jsonl_path, &new_jsonl)?;
        move_or_append(&self.candump_path, &new_candump)?;
        self.vin = normalized;
        self.jsonl_path = new_jsonl;
        self.candump_path = new_candump;
        self.jsonl_file = open_append(&self.jsonl_path)?;
        self.candump_file = open_append(&self.candump_path)?;
        Ok(())
    }

    fn log_frame(&mut self, direction: &str, frame: &Frame) {
        let (secs, micros, millis) = now_parts();
        let data_spaces: Vec<String> = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        let data_hex: String = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        let line = Json::Object(vec![
            ("ts_ms".into(), Json::Number(millis as f64)),
            (
                "ts".into(),
                Json::String(format!("{secs}.{micros:06}")),
            ),
            ("dir".into(), Json::String(direction.to_string())),
            (
                "id".into(),
                Json::String(format!("0x{:X}", frame.id)),
            ),
            ("extended".into(), Json::Bool(frame.extended)),
            ("dlc".into(), Json::Number(frame.data.len() as f64)),
            ("data".into(), Json::String(data_spaces.join(" "))),
            ("vehicle_verified".into(), Json::Bool(false)),
        ]);
        let mut json_line = crate::json::stringify(&line);
        json_line.push('\n');
        let _ = self.jsonl_file.write_all(json_line.as_bytes());
        let _ = self.jsonl_file.flush();
        let id_token = if frame.extended || frame.id > 0x7FF {
            format!("{:08X}", frame.id)
        } else {
            format!("{:03X}", frame.id)
        };
        let candump_line =
            format!("({secs}.{micros:06}) {} {id_token}#{data_hex}\n", self.iface);
        let _ = self.candump_file.write_all(candump_line.as_bytes());
        let _ = self.candump_file.flush();
    }

    fn log_error(&mut self, direction: &str, message: &str) {
        let (_, _, millis) = now_parts();
        let line = Json::Object(vec![
            ("ts_ms".into(), Json::Number(millis as f64)),
            ("event".into(), Json::String("error".into())),
            ("dir".into(), Json::String(direction.to_string())),
            ("error".into(), Json::String(message.to_string())),
        ]);
        let mut json_line = crate::json::stringify(&line);
        json_line.push('\n');
        let _ = self.jsonl_file.write_all(json_line.as_bytes());
        let _ = self.jsonl_file.flush();
    }

    fn sniff_vin(&mut self, frame: &Frame) {
        let payload = {
            let reassembler = self.sniffer.entry(frame.id).or_default();
            match reassembler.push(&frame.data) {
                Ok(Some(payload)) => Some(payload),
                Ok(None) => None,
                Err(_) => {
                    self.sniffer.remove(&frame.id);
                    None
                }
            }
        };
        if let Some(payload) = payload {
            if let Some(vin) = find_vin_in_bytes(&payload) {
                let _ = self.set_vin(&vin);
            }
        }
    }
}

impl<T: Transport> Transport for LoggingTransport<T> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        self.log_frame("tx", frame);
        match self.inner.send(frame) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.log_error("tx", &e.to_string());
                Err(e)
            }
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        match self.inner.recv() {
            Ok(Some(frame)) => {
                self.log_frame("rx", &frame);
                self.sniff_vin(&frame);
                Ok(Some(frame))
            }
            Ok(None) => Ok(None),
            Err(e) => {
                self.log_error("rx", &e.to_string());
                Err(e)
            }
        }
    }

    fn drain_rx(&mut self) -> Vec<Frame> {
        self.inner.drain_rx()
    }
}

impl<T: crate::auto_detect::AutoTransport> crate::auto_detect::AutoTransport
    for LoggingTransport<T>
{
    fn prepare_auto_phase(
        &mut self,
        phase: crate::auto_detect::AutoPhase,
    ) -> Result<()> {
        self.inner.prepare_auto_phase(phase)
    }

    fn probe_kline_vin(&mut self) -> Result<String> {
        self.inner.probe_kline_vin()
    }
}

fn open_append(path: &Path) -> Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Error::Io(format!("open session log {}: {e}", path.display())))
}

fn session_paths(dir: &Path, date: &str, vin: &str) -> (PathBuf, PathBuf) {
    let stem = format!("{date}_{vin}");
    (
        dir.join(format!("{stem}.jsonl")),
        dir.join(format!("{stem}.candump")),
    )
}

fn normalize_vin(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        return "unknown".to_string();
    }
    validate_vin(trimmed).unwrap_or_else(|_| sanitize_component(trimmed))
}

fn sanitize_iface(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect();
    if cleaned.is_empty() {
        "can0".to_string()
    } else {
        cleaned
    }
}

fn sanitize_component(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

/// Rename `from` to `to`; if `to` already exists, append `from`'s bytes to
/// it and remove `from` so separate sessions on the same day/VIN are kept.
fn move_or_append(from: &Path, to: &Path) -> Result<()> {
    if from == to {
        return Ok(());
    }
    if !from.exists() {
        return Ok(());
    }
    if !to.exists() {
        fs::rename(from, to).map_err(|e| {
            Error::Io(format!(
                "rename session log {} -> {}: {e}",
                from.display(),
                to.display()
            ))
        })?;
        return Ok(());
    }
    let mut data = fs::read(from)
        .map_err(|e| Error::Io(format!("read session log {}: {e}", from.display())))?;
    // Keep files line-oriented even if the existing file did not end in \n.
    if let Ok(existing) = fs::read(to) {
        if !existing.is_empty() && !existing.ends_with(b"\n") && !data.is_empty() {
            let mut joined = existing;
            joined.push(b'\n');
            joined.extend_from_slice(&data);
            data = joined;
            fs::write(to, &data)
                .map_err(|e| Error::Io(format!("append session log {}: {e}", to.display())))?;
            let _ = fs::remove_file(from);
            return Ok(());
        }
    }
    let mut file = open_append(to)?;
    file.write_all(&data)
        .map_err(|e| Error::Io(format!("append session log {}: {e}", to.display())))?;
    let _ = fs::remove_file(from);
    Ok(())
}

fn now_parts() -> (u64, u32, u64) {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (dur.as_secs(), dur.subsec_micros(), dur.as_millis() as u64)
}

fn utc_date_and_millis() -> (String, u64) {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        dur.as_millis() as u64,
    )
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 -> (Y, M, D).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::MockTransport;
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-session-log-{tag}-{}-{}",
            std::process::id(),
            now_parts().2
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn logs_tx_rx_and_renames_to_sniffed_vin() {
        let dir = tmp_dir("vin");
        let brand = by_id("renault").unwrap();
        let mut logged =
            LoggingTransport::new(MockTransport::new(brand), &dir, None, "sim").unwrap();
        let initial_paths = logged.paths();
        assert!(initial_paths.jsonl.to_string_lossy().ends_with("_unknown.jsonl"));
        {
            let mut client = UdsClient::new(&mut logged, SafetyMode::RealReadOnly);
            assert_eq!(client.read_vin(0x7E0).unwrap(), brand.vin);
        }
        let paths = logged.paths();
        assert!(
            paths.jsonl.to_string_lossy().ends_with(&format!("_{}.jsonl", brand.vin)),
            "{}",
            paths.jsonl.display()
        );
        assert!(paths.candump.to_string_lossy().ends_with(&format!("_{}.candump", brand.vin)));
        assert_eq!(logged.vin(), brand.vin);
        let jsonl = fs::read_to_string(&paths.jsonl).unwrap();
        assert!(jsonl.contains("\"dir\":\"tx\""), "{jsonl}");
        assert!(jsonl.contains("\"dir\":\"rx\""), "{jsonl}");
        assert!(jsonl.contains("\"vehicle_verified\":false"), "{jsonl}");
        assert!(jsonl.contains("\"id\":\"0x7E0\""), "{jsonl}");
        assert!(jsonl.contains("\"id\":\"0x7E8\""), "{jsonl}");
        for line in jsonl.lines() {
            let parsed = crate::json::parse(line).expect("valid jsonl line");
            assert!(parsed.as_object().is_some());
        }
        let candump = fs::read_to_string(&paths.candump).unwrap();
        let lines: Vec<&str> = candump.lines().collect();
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| l.starts_with('(') && l.contains('#')));
        assert!(lines.iter().any(|l| l.contains(" sim 7E0#")), "{candump}");
        assert!(lines.iter().any(|l| l.contains(" sim 7E8#")), "{candump}");
        assert!(!initial_paths.jsonl.exists());
        assert!(!initial_paths.candump.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_set_vin_renames_and_preserves_previous_lines() {
        let dir = tmp_dir("setvin");
        let brand = by_id("fiat").unwrap();
        let mut logged =
            LoggingTransport::new(MockTransport::new(brand), &dir, Some("ZFA35600006123456"), "can0").unwrap();
        let tx = Frame::standard(0x7E0, vec![0x02, 0x3E, 0x00]);
        logged.send(&tx).unwrap();
        let before = logged.paths();
        assert!(before.candump.to_string_lossy().contains("ZFA35600006123456"));
        // Setting the same VIN is a no-op; a different valid VIN renames.
        logged.set_vin("ZFA35600006123456").unwrap();
        assert_eq!(logged.paths(), before);
        logged.set_vin("ZFA35600006123457").unwrap();
        let after = logged.paths();
        assert!(after.candump.to_string_lossy().contains("ZFA35600006123457"));
        let cd = fs::read_to_string(&after.candump).unwrap();
        assert!(cd.contains("can0 7E0#023E00"), "{cd}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn date_conversion_matches_known_epochs() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1)); // 2024-01-01
        assert_eq!(civil_from_days(20_081), (2024, 12, 24));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
