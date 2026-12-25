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
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Relative fallback directory for automatic real-session logs.
pub const DEFAULT_SESSION_DIR: &str = "sessions";

/// Resolve the per-user default session directory from environment strings
/// without touching the filesystem.
///
/// Precedence: non-empty `OPENLAUNCH_SESSION_DIR`; on Unix a non-empty
/// `XDG_DATA_HOME` (`$XDG_DATA_HOME/openlaunch/sessions`) or
/// `$HOME/.local/share/openlaunch/sessions`; on Windows a non-empty
/// `LOCALAPPDATA` (`%LOCALAPPDATA%\OpenLaunch\sessions`) or
/// `%USERPROFILE%\AppData\Local\OpenLaunch\sessions`; finally `./sessions`.
pub fn default_session_dir() -> PathBuf {
    default_session_dir_from(|key| std::env::var(key).ok())
}

fn default_session_dir_from<F>(lookup: F) -> PathBuf
where
    F: Fn(&str) -> Option<String>,
{
    let nonempty = |key: &str| lookup(key).filter(|value| !value.is_empty());
    if let Some(dir) = nonempty("OPENLAUNCH_SESSION_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(local) = nonempty("LOCALAPPDATA") {
            return PathBuf::from(local).join("OpenLaunch").join("sessions");
        }
        if let Some(profile) = nonempty("USERPROFILE") {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("OpenLaunch")
                .join("sessions");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = nonempty("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("openlaunch").join("sessions");
        }
        if let Some(home) = nonempty("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("openlaunch")
                .join("sessions");
        }
    }
    PathBuf::from(DEFAULT_SESSION_DIR)
}

/// Create the session directory, using mode `0700` on Unix when this call
/// creates it. An already existing directory is left with its current mode
/// (the caller may point `--session-dir` at any user-chosen directory).
pub fn create_private_session_dir(dir: &Path) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        match builder.create(dir) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
            Err(err) => Err(Error::Io(format!(
                "create session dir {}: {err}",
                dir.display()
            ))),
        }
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
            .map_err(|err| Error::Io(format!("create session dir {}: {err}", dir.display())))
    }
}

/// Paths of the two session log files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLogPaths {
    pub jsonl: PathBuf,
    pub candump: PathBuf,
}

/// One grouped `<date>_<vin>` session found under a session directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub stem: String,
    pub date: String,
    pub vin: String,
    pub jsonl: Option<PathBuf>,
    pub candump: Option<PathBuf>,
    pub jsonl_bytes: u64,
    pub candump_bytes: u64,
    pub frames: Option<usize>,
    pub malformed: usize,
}

/// One decoded TX/RX frame from a session `.jsonl` log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFrame {
    pub ts_ms: u64,
    pub dir: String,
    pub id: String,
    pub extended: bool,
    pub data: String,
}

/// List session logs under `dir`, grouped by stem `<date>_<vin>` from
/// `.jsonl`/`.candump` file pairs. Missing directories yield an empty list;
/// hidden/temporary files and non-session files are ignored. Entries are
/// sorted by stem descending (newest date first).
pub fn list_sessions(dir: &Path) -> Result<Vec<SessionSummary>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(Error::Io(format!(
                "read session dir {}: {err}",
                dir.display()
            )))
        }
    };
    let mut groups: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
    for entry in entries {
        let entry = entry
            .map_err(|err| Error::Io(format!("read session dir entry {}: {err}", dir.display())))?;
        let path = entry.path();
        if !entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_temp_session_name(name) {
            continue;
        }
        let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        if ext != "jsonl" && ext != "candump" {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let Some((date, vin)) = stem.split_once('_') else {
            continue;
        };
        if date.is_empty() || vin.is_empty() {
            continue;
        }
        let slot = groups.entry(stem.to_string()).or_insert((None, None));
        if ext == "jsonl" {
            slot.0 = Some(path);
        } else {
            slot.1 = Some(path);
        }
    }
    let mut out = Vec::with_capacity(groups.len());
    for (stem, (jsonl, candump)) in groups.into_iter().rev() {
        let (date, vin) = stem
            .split_once('_')
            .map(|(date, vin)| (date.to_string(), vin.to_string()))
            .unwrap_or_else(|| (stem.clone(), String::new()));
        let jsonl_bytes = match &jsonl {
            Some(path) => file_len(path)?,
            None => 0,
        };
        let candump_bytes = match &candump {
            Some(path) => file_len(path)?,
            None => 0,
        };
        let (frames, malformed) = match &jsonl {
            Some(path) => {
                let (_, total, malformed, _) = read_session_frames(path, Some(0))?;
                (Some(total), malformed)
            }
            None => (None, 0),
        };
        out.push(SessionSummary {
            stem,
            date,
            vin,
            jsonl,
            candump,
            jsonl_bytes,
            candump_bytes,
            frames,
            malformed,
        });
    }
    Ok(out)
}

fn file_len(path: &Path) -> Result<u64> {
    fs::metadata(path)
        .map(|meta| meta.len())
        .map_err(|err| Error::Io(format!("stat session log {}: {err}", path.display())))
}

fn is_temp_session_name(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".tmp") || name.contains(".tmp.") || name.ends_with('~')
}

/// Read a session `.jsonl` log. Returns `(frames, total_frames, malformed,
/// events)`: `total_frames` always counts every valid frame line while
/// `limit` only caps the returned vector; `event` lines (such as
/// `{"event":"error",...}`) are counted separately and malformed JSON/schema
/// lines never abort the scan.
pub fn read_session_frames(
    path: &Path,
    limit: Option<usize>,
) -> Result<(Vec<SessionFrame>, usize, usize, usize)> {
    let file = File::open(path)
        .map_err(|err| Error::Io(format!("open session log {}: {err}", path.display())))?;
    let reader = BufReader::new(file);
    let mut frames = Vec::new();
    let mut total = 0usize;
    let mut malformed = 0usize;
    let mut events = 0usize;
    for line in reader.lines() {
        let line =
            line.map_err(|err| Error::Io(format!("read session log {}: {err}", path.display())))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = crate::json::parse(line) else {
            malformed += 1;
            continue;
        };
        if value.get("event").and_then(|v| v.as_str()).is_some() {
            events += 1;
            continue;
        }
        let Some(frame) = parse_session_frame(&value) else {
            malformed += 1;
            continue;
        };
        total += 1;
        let keep = match limit {
            Some(max) => frames.len() < max,
            None => true,
        };
        if keep {
            frames.push(frame);
        }
    }
    Ok((frames, total, malformed, events))
}

fn parse_session_frame(value: &Json) -> Option<SessionFrame> {
    let ts_ms = value.get("ts_ms")?.as_f64()?;
    if !ts_ms.is_finite() || ts_ms < 0.0 || ts_ms.fract() != 0.0 || ts_ms > u64::MAX as f64 {
        return None;
    }
    let dir = value.get("dir")?.as_str()?;
    let id = value.get("id")?.as_str()?;
    if !matches!(dir, "tx" | "rx") || id.is_empty() {
        return None;
    }
    let extended = match value.get("extended")? {
        Json::Bool(flag) => *flag,
        _ => return None,
    };
    let data = value.get("data")?.as_str()?;
    Some(SessionFrame {
        ts_ms: ts_ms as u64,
        dir: dir.to_string(),
        id: id.to_string(),
        extended,
        data: data.to_string(),
    })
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
        create_private_session_dir(&dir)?;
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
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(path)
        .map_err(|e| Error::Io(format!("open session log {}: {e}", path.display())))?;
    set_private_file_permissions(path)?;
    Ok(file)
}

#[cfg(unix)]
fn set_private_file_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|e| Error::Io(format!("set session log permissions {}: {e}", path.display())))
}

#[cfg(not(unix))]
fn set_private_file_permissions(_path: &Path) -> Result<()> {
    Ok(())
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
        set_private_file_permissions(to)?;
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
            set_private_file_permissions(to)?;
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

    fn resolve_session_dir(pairs: &[(&str, &str)]) -> PathBuf {
        default_session_dir_from(|key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_string())
        })
    }

    #[test]
    fn default_session_dir_resolves_env_precedence() {
        assert_eq!(
            resolve_session_dir(&[
                ("OPENLAUNCH_SESSION_DIR", "/custom/sessions"),
                ("XDG_DATA_HOME", "/xdg"),
                ("HOME", "/home/user"),
                ("LOCALAPPDATA", "C:\\Local"),
                ("USERPROFILE", "C:\\Users\\test"),
            ]),
            PathBuf::from("/custom/sessions")
        );
        assert_eq!(
            resolve_session_dir(&[("OPENLAUNCH_SESSION_DIR", "")]),
            PathBuf::from(DEFAULT_SESSION_DIR)
        );
        #[cfg(unix)]
        {
            assert_eq!(
                resolve_session_dir(&[
                    ("OPENLAUNCH_SESSION_DIR", ""),
                    ("XDG_DATA_HOME", "/xdg"),
                    ("HOME", "/home/user"),
                ]),
                PathBuf::from("/xdg/openlaunch/sessions")
            );
            assert_eq!(
                resolve_session_dir(&[("XDG_DATA_HOME", ""), ("HOME", "/home/user")]),
                PathBuf::from("/home/user/.local/share/openlaunch/sessions")
            );
            assert_eq!(
                resolve_session_dir(&[("HOME", "")]),
                PathBuf::from(DEFAULT_SESSION_DIR)
            );
        }
        #[cfg(windows)]
        {
            assert_eq!(
                resolve_session_dir(&[
                    ("LOCALAPPDATA", "C:\\Users\\test\\AppData\\Local"),
                    ("USERPROFILE", "C:\\Users\\test"),
                ]),
                PathBuf::from("C:\\Users\\test\\AppData\\Local")
                    .join("OpenLaunch")
                    .join("sessions")
            );
            assert_eq!(
                resolve_session_dir(&[("USERPROFILE", "C:\\Users\\test")]),
                PathBuf::from("C:\\Users\\test")
                    .join("AppData")
                    .join("Local")
                    .join("OpenLaunch")
                    .join("sessions")
            );
            assert_eq!(
                resolve_session_dir(&[("USERPROFILE", "")]),
                PathBuf::from(DEFAULT_SESSION_DIR)
            );
        }
        assert!(!default_session_dir().as_os_str().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn private_session_dir_uses_0700_only_when_creating() {
        use std::os::unix::fs::PermissionsExt;
        let parent = tmp_dir("priv-dir");
        let fresh = parent.join("nested").join("sessions");
        assert!(!fresh.exists());
        create_private_session_dir(&fresh).unwrap();
        assert_eq!(
            fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
            0o700
        );

        let existing = parent.join("existing");
        fs::create_dir(&existing).unwrap();
        fs::set_permissions(&existing, fs::Permissions::from_mode(0o755)).unwrap();
        create_private_session_dir(&existing).unwrap();
        assert_eq!(
            fs::metadata(&existing).unwrap().permissions().mode() & 0o777,
            0o755
        );
        let _ = fs::remove_dir_all(&parent);
    }

    #[cfg(unix)]
    #[test]
    fn session_files_use_0600_and_harden_existing_targets() {
        use std::os::unix::fs::PermissionsExt;
        let parent = tmp_dir("priv-files");
        let dir = parent.join("fresh-sessions");
        let brand = by_id("renault").unwrap();
        let mut logged =
            LoggingTransport::new(MockTransport::new(brand), &dir, Some(brand.vin), "sim").unwrap();
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let paths = logged.paths();
        assert_eq!(
            fs::metadata(&paths.jsonl).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&paths.candump)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        logged
            .send(&Frame::standard(0x7E0, vec![0x02, 0x3E, 0x00]))
            .unwrap();

        // Older/looser files are tightened on rename.
        fs::set_permissions(&paths.jsonl, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&paths.candump, fs::Permissions::from_mode(0o644)).unwrap();
        let second_vin = "VF112345678901235";
        logged.set_vin(second_vin).unwrap();
        let second = logged.paths();
        assert!(second
            .jsonl
            .to_string_lossy()
            .ends_with(&format!("_{second_vin}.jsonl")));
        assert_eq!(
            fs::metadata(&second.jsonl)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&second.candump)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        // Pre-existing destination files are tightened on both append paths
        // (the newline-joining rewrite and the direct append).
        let date = utc_date_and_millis().0;
        let third_vin = "VF112345678901236";
        let third_jsonl = dir.join(format!("{date}_{third_vin}.jsonl"));
        let third_candump = dir.join(format!("{date}_{third_vin}.candump"));
        fs::write(&third_jsonl, b"{\"pre\":true}").unwrap();
        fs::write(&third_candump, b"old").unwrap();
        fs::set_permissions(&third_jsonl, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&third_candump, fs::Permissions::from_mode(0o644)).unwrap();
        logged.set_vin(third_vin).unwrap();
        let third = logged.paths();
        assert_eq!(third.jsonl, third_jsonl);
        assert_eq!(third.candump, third_candump);
        assert_eq!(
            fs::metadata(&third.jsonl)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&third.candump)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );

        let fourth_vin = "VF112345678901237";
        let fourth_jsonl = dir.join(format!("{date}_{fourth_vin}.jsonl"));
        let fourth_candump = dir.join(format!("{date}_{fourth_vin}.candump"));
        fs::write(&fourth_jsonl, b"{}\n").unwrap();
        fs::write(&fourth_candump, b"old\n").unwrap();
        fs::set_permissions(&fourth_jsonl, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&fourth_candump, fs::Permissions::from_mode(0o644)).unwrap();
        logged.set_vin(fourth_vin).unwrap();
        let fourth = logged.paths();
        assert_eq!(
            fs::metadata(&fourth.jsonl)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&fourth.candump)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn read_session_frames_handles_events_malformed_and_limit() {
        let dir = tmp_dir("read-frames");
        let path = dir.join("2026-12-24_VINAAA.jsonl");
        let f1 = "{\"ts_ms\":1000,\"ts\":\"1.001000\",\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"dlc\":3,\"data\":\"02 3E 00\",\"vehicle_verified\":false}\n";
        let f2 = "{\"ts_ms\":2000,\"ts\":\"2.002000\",\"dir\":\"rx\",\"id\":\"0x7E8\",\"extended\":true,\"dlc\":2,\"data\":\"7E 00\",\"vehicle_verified\":false}\n";
        let event = "{\"ts_ms\":2500,\"event\":\"error\",\"dir\":\"rx\",\"error\":\"timeout\"}\n";
        let bad_json = "{oops\n";
        let bad_schema = "{\"ts_ms\":\"late\",\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"data\":\"00\"}\n";
        let bad_type = "{\"ts_ms\":10,\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":\"no\",\"data\":\"00\"}\n";
        let bad_dir = "{\"ts_ms\":10,\"dir\":\"sideways\",\"id\":\"0x7E0\",\"extended\":false,\"data\":\"00\"}\n";
        let non_object = "[1,2,3]\n";
        fs::write(
            &path,
            format!("\n{f1}{bad_json}{event}{f2}{bad_schema}{bad_type}{bad_dir}{non_object}"),
        )
        .unwrap();

        let (frames, total, malformed, events) = read_session_frames(&path, None).unwrap();
        assert_eq!(total, 2);
        assert_eq!(malformed, 5);
        assert_eq!(events, 1);
        assert_eq!(
            frames,
            vec![
                SessionFrame {
                    ts_ms: 1000,
                    dir: "tx".into(),
                    id: "0x7E0".into(),
                    extended: false,
                    data: "02 3E 00".into(),
                },
                SessionFrame {
                    ts_ms: 2000,
                    dir: "rx".into(),
                    id: "0x7E8".into(),
                    extended: true,
                    data: "7E 00".into(),
                },
            ]
        );

        let (limited, total2, malformed2, events2) =
            read_session_frames(&path, Some(1)).unwrap();
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0], frames[0]);
        assert_eq!(total2, 2);
        assert_eq!(malformed2, 5);
        assert_eq!(events2, 1);
        let (zero, total3, _, _) = read_session_frames(&path, Some(0)).unwrap();
        assert!(zero.is_empty());
        assert_eq!(total3, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_sessions_groups_sorts_and_ignores_non_session_files() {
        let dir = tmp_dir("list-sessions");
        assert!(list_sessions(&dir.join("missing")).unwrap().is_empty());

        let valid = "{\"ts_ms\":100,\"ts\":\"1.000100\",\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"dlc\":2,\"data\":\"02 3E\",\"vehicle_verified\":false}\n";
        let event = "{\"ts_ms\":101,\"event\":\"error\",\"dir\":\"tx\",\"error\":\"boom\"}\n";
        let bad = "{not json}\n";
        let jsonl_a = dir.join("2026-12-24_VINAAA.jsonl");
        let candump_a = dir.join("2026-12-24_VINAAA.candump");
        let jsonl_b = dir.join("2026-12-23_VINBBB.jsonl");
        let candump_c = dir.join("2026-12-25_VINCCC.candump");
        fs::write(&jsonl_a, format!("{valid}{valid}{event}{bad}\n")).unwrap();
        fs::write(&candump_a, "(1.000100) sim 7E0#023E\n").unwrap();
        fs::write(&jsonl_b, valid).unwrap();
        fs::write(&candump_c, "(2.000000) sim 7E0#00\n").unwrap();

        // Temp / hidden / unrelated files must not show up.
        fs::write(dir.join("2026-12-26_VINDDD.jsonl.tmp"), valid).unwrap();
        fs::write(dir.join(".2026-12-26_VINDDD.jsonl"), valid).unwrap();
        fs::write(dir.join("2026-12-26_VINDDD.tmp.jsonl"), valid).unwrap();
        fs::write(dir.join("tmp.jsonl"), valid).unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();

        let sessions = list_sessions(&dir).unwrap();
        let stems: Vec<&str> = sessions.iter().map(|s| s.stem.as_str()).collect();
        assert_eq!(
            stems,
            vec!["2026-12-25_VINCCC", "2026-12-24_VINAAA", "2026-12-23_VINBBB"]
        );

        let c = &sessions[0];
        assert_eq!(c.date, "2026-12-25");
        assert_eq!(c.vin, "VINCCC");
        assert!(c.jsonl.is_none());
        assert_eq!(c.candump.as_ref(), Some(&candump_c));
        assert_eq!(c.jsonl_bytes, 0);
        assert_eq!(c.candump_bytes, fs::metadata(&candump_c).unwrap().len());
        assert_eq!(c.frames, None);
        assert_eq!(c.malformed, 0);

        let a = &sessions[1];
        assert_eq!(a.date, "2026-12-24");
        assert_eq!(a.vin, "VINAAA");
        assert_eq!(a.jsonl.as_ref(), Some(&jsonl_a));
        assert_eq!(a.candump.as_ref(), Some(&candump_a));
        assert_eq!(a.jsonl_bytes, fs::metadata(&jsonl_a).unwrap().len());
        assert_eq!(a.candump_bytes, fs::metadata(&candump_a).unwrap().len());
        assert_eq!(a.frames, Some(2));
        assert_eq!(a.malformed, 1);

        let b = &sessions[2];
        assert_eq!(b.date, "2026-12-23");
        assert_eq!(b.vin, "VINBBB");
        assert_eq!(b.jsonl.as_ref(), Some(&jsonl_b));
        assert!(b.candump.is_none());
        assert_eq!(b.jsonl_bytes, fs::metadata(&jsonl_b).unwrap().len());
        assert_eq!(b.candump_bytes, 0);
        assert_eq!(b.frames, Some(1));
        assert_eq!(b.malformed, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_log_output_is_listable_and_readable() {
        let dir = tmp_dir("roundtrip");
        let brand = by_id("renault").unwrap();
        let mut logged =
            LoggingTransport::new(MockTransport::new(brand), &dir, None, "sim").unwrap();
        {
            let mut client = UdsClient::new(&mut logged, SafetyMode::RealReadOnly);
            assert_eq!(client.read_vin(0x7E0).unwrap(), brand.vin);
        }
        let paths = logged.paths();
        let (frames, total, malformed, events) = read_session_frames(&paths.jsonl, None).unwrap();
        assert!(total >= 2);
        assert_eq!(total, frames.len());
        assert_eq!(malformed, 0);
        assert_eq!(events, 0);
        assert!(frames
            .iter()
            .any(|frame| frame.dir == "tx" && frame.id == "0x7E0" && !frame.extended));
        assert!(frames
            .iter()
            .any(|frame| frame.dir == "rx" && frame.id == "0x7E8" && !frame.extended));

        let (one, total_one, malformed_one, events_one) =
            read_session_frames(&paths.jsonl, Some(1)).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(total_one, total);
        assert_eq!(malformed_one, 0);
        assert_eq!(events_one, 0);

        let sessions = list_sessions(&dir).unwrap();
        assert_eq!(sessions.len(), 1);
        let summary = &sessions[0];
        let expected_stem = paths
            .jsonl
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap();
        assert_eq!(summary.stem, expected_stem);
        assert_eq!(summary.date.len(), 10);
        assert_eq!(summary.vin, brand.vin);
        assert_eq!(summary.jsonl.as_ref(), Some(&paths.jsonl));
        assert_eq!(summary.candump.as_ref(), Some(&paths.candump));
        assert_eq!(summary.frames, Some(total));
        assert_eq!(summary.malformed, 0);
        assert_eq!(summary.jsonl_bytes, fs::metadata(&paths.jsonl).unwrap().len());
        assert_eq!(
            summary.candump_bytes,
            fs::metadata(&paths.candump).unwrap().len()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
