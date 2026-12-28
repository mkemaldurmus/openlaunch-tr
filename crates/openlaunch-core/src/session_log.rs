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
//! the frames captured before it. A sibling `<stem>.manifest.json` records
//! adapter/protocol/version metadata, `sha256` of the frame log and
//! `pending_upload: true` for `telemetry-sync`; each frame line also carries
//! monotonic `ts_us`, `bus`/`bitrate`, `can_id`/`is_ext`/`data_hex` plus
//! best-effort UDS/KWP service and NRC annotations.

use crate::brands::BRANDS;
use crate::isotp::Reassembler;
use crate::json::Json;
use crate::transport::{Error, Frame, Result, Transport};
use crate::uds::UdsClient;
use crate::vin::{brand_for_wmi, find_vin_in_bytes, validate_vin};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// Paths of the session log files (raw JSONL, candump and manifest).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLogPaths {
    pub jsonl: PathBuf,
    pub candump: PathBuf,
    pub manifest: PathBuf,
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

/// Real-vs-simulator metadata collected from session event/frame lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionMetadata {
    /// Lowercased `mode` values seen on any event/frame line.
    pub modes: BTreeSet<String>,
    /// `iface` / `interface` / `transport` labels seen on event/frame lines.
    pub interfaces: Vec<String>,
    pub os: Option<String>,
    pub adapter: Option<String>,
    pub brand: Option<String>,
    pub vin: Option<String>,
    pub ecu_part_number: Option<String>,
    pub simulator_flag: bool,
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

/// Sidecar manifest writer for an active session capture. Kept in a separate
/// guard so `LoggingTransport::into_inner` still works and the manifest is
/// finalized automatically when the transport is dropped.
struct ManifestGuard {
    manifest_path: PathBuf,
    jsonl_path: PathBuf,
    candump_path: PathBuf,
    stem: String,
    vin: String,
    iface: String,
    mode: String,
    adapter: String,
    adapter_firmware: String,
    protocol: String,
    bitrate: u32,
    created_utc: String,
    frames_logged: u64,
    pending_upload: bool,
}

impl ManifestGuard {
    fn write(&self) -> Result<()> {
        let sha256 = sha256_file_hex(&self.jsonl_path).unwrap_or_default();
        let candump_sha256 = sha256_file_hex(&self.candump_path).unwrap_or_default();
        let jsonl_bytes = fs::metadata(&self.jsonl_path).map(|m| m.len()).unwrap_or(0);
        let candump_bytes = fs::metadata(&self.candump_path).map(|m| m.len()).unwrap_or(0);
        let jsonl_name = self
            .jsonl_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("frames.jsonl")
            .to_string();
        let candump_name = self
            .candump_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("raw.candump")
            .to_string();
        let manifest = Json::Object(vec![
            ("schema_version".into(), Json::Number(1.0)),
            ("session_id".into(), Json::String(self.stem.clone())),
            ("stem".into(), Json::String(self.stem.clone())),
            ("created_utc".into(), Json::String(self.created_utc.clone())),
            ("updated_utc".into(), Json::String(utc_iso_now())),
            ("adapter".into(), Json::String(self.adapter.clone())),
            ("adapter_model".into(), Json::String(self.adapter.clone())),
            (
                "adapter_firmware".into(),
                Json::String(self.adapter_firmware.clone()),
            ),
            ("os".into(), Json::String(std::env::consts::OS.to_string())),
            (
                "openlaunch_version".into(),
                Json::String(env!("CARGO_PKG_VERSION").to_string()),
            ),
            ("protocol".into(), Json::String(self.protocol.clone())),
            ("bitrate".into(), Json::Number(f64::from(self.bitrate))),
            ("iface".into(), Json::String(self.iface.clone())),
            ("mode".into(), Json::String(self.mode.clone())),
            (
                "vin".into(),
                if self.vin == "unknown" {
                    Json::Null
                } else {
                    Json::String(self.vin.clone())
                },
            ),
            ("frames_jsonl".into(), Json::String(jsonl_name)),
            ("session_file".into(), Json::String(
                self.jsonl_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("frames.jsonl")
                    .to_string(),
            )),
            ("candump".into(), Json::String(candump_name)),
            ("raw_candump".into(), Json::String(
                self.candump_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("raw.candump")
                    .to_string(),
            )),
            ("sha256".into(), Json::String(sha256.clone())),
            ("frames_sha256".into(), Json::String(sha256)),
            ("candump_sha256".into(), Json::String(candump_sha256)),
            (
                "frames_count".into(),
                Json::Number(self.frames_logged as f64),
            ),
            ("jsonl_bytes".into(), Json::Number(jsonl_bytes as f64)),
            (
                "candump_bytes".into(),
                Json::Number(candump_bytes as f64),
            ),
            (
                "pending_upload".into(),
                Json::Bool(self.pending_upload),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ]);
        let mut body = crate::json::stringify(&manifest);
        body.push('\n');
        let tmp_path = PathBuf::from(format!("{}.tmp", self.manifest_path.display()));
        {
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp_path).map_err(|e| {
                Error::Io(format!(
                    "write session manifest {}: {e}",
                    tmp_path.display()
                ))
            })?;
            file.write_all(body.as_bytes()).map_err(|e| {
                Error::Io(format!(
                    "write session manifest {}: {e}",
                    tmp_path.display()
                ))
            })?;
            file.flush().map_err(|e| {
                Error::Io(format!(
                    "flush session manifest {}: {e}",
                    tmp_path.display()
                ))
            })?;
        }
        if fs::rename(&tmp_path, &self.manifest_path).is_err() {
            let _ = fs::remove_file(&self.manifest_path);
            fs::rename(&tmp_path, &self.manifest_path).map_err(|e| {
                Error::Io(format!(
                    "rename session manifest {}: {e}",
                    self.manifest_path.display()
                ))
            })?;
        }
        set_private_file_permissions(&self.manifest_path)?;
        Ok(())
    }
}

impl Drop for ManifestGuard {
    fn drop(&mut self) {
        let _ = self.write();
    }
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
    active_services: HashMap<u32, u8>,
    started_utc_ms: u64,
    started_instant: Instant,
    manifest: ManifestGuard,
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
        Self::open(inner, dir, vin, iface, None)
    }

    /// Start a real-vehicle session log with an explicit `mode:"real"`
    /// metadata header line (used by the CLI for real-mode connections).
    pub fn new_real(
        inner: T,
        dir: impl AsRef<Path>,
        vin: Option<&str>,
        iface: impl Into<String>,
    ) -> Result<Self> {
        Self::open(inner, dir, vin, iface, Some("real"))
    }

    /// Start a real-vehicle session log with adapter/protocol metadata
    /// recorded in the sidecar manifest.
    #[allow(clippy::too_many_arguments)]
    pub fn new_real_with_metadata(
        inner: T,
        dir: impl AsRef<Path>,
        vin: Option<&str>,
        iface: impl Into<String>,
        adapter: &str,
        adapter_firmware: &str,
        protocol: &str,
        bitrate: u32,
    ) -> Result<Self> {
        let mut logged = Self::open(inner, dir, vin, iface, Some("real"))?;
        logged.set_capture_metadata(
            adapter,
            adapter_firmware,
            protocol,
            bitrate,
        )?;
        Ok(logged)
    }

    /// Update adapter/protocol metadata and refresh the manifest.
    pub fn set_capture_metadata(
        &mut self,
        adapter: &str,
        adapter_firmware: &str,
        protocol: &str,
        bitrate: u32,
    ) -> Result<()> {
        if !adapter.trim().is_empty() {
            self.manifest.adapter = adapter.trim().to_string();
        }
        if !adapter_firmware.trim().is_empty() {
            self.manifest.adapter_firmware = adapter_firmware.trim().to_string();
        }
        if !protocol.trim().is_empty() {
            self.manifest.protocol = protocol.trim().to_string();
        }
        self.manifest.bitrate = bitrate;
        self.finalize_manifest()
    }

    /// Flush both raw logs and atomically rewrite the sidecar manifest with
    /// fresh SHA-256 hashes.
    pub fn finalize_manifest(&mut self) -> Result<()> {
        let _ = self.jsonl_file.flush();
        let _ = self.candump_file.flush();
        self.manifest.write()
    }

    fn open(
        inner: T,
        dir: impl AsRef<Path>,
        vin: Option<&str>,
        iface: impl Into<String>,
        header_mode: Option<&str>,
    ) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        create_private_session_dir(&dir)?;
        let (date, started_utc_ms) = utc_date_and_millis();
        let vin = normalize_vin(vin.unwrap_or("unknown"));
        let iface = sanitize_iface(&iface.into());
        let (jsonl_path, candump_path, manifest_path) = session_paths(&dir, &date, &vin);
        let jsonl_file = open_append(&jsonl_path)?;
        let candump_file = open_append(&candump_path)?;
        let stem = format!("{date}_{vin}");
        let mode = header_mode.unwrap_or("capture").to_string();
        let manifest = ManifestGuard {
            manifest_path: manifest_path.clone(),
            jsonl_path: jsonl_path.clone(),
            candump_path: candump_path.clone(),
            stem,
            vin: vin.clone(),
            iface: iface.clone(),
            mode: mode.clone(),
            adapter: "unknown".to_string(),
            adapter_firmware: "unknown".to_string(),
            protocol: "UDS/ISO-TP over CAN".to_string(),
            bitrate: 500_000,
            created_utc: utc_iso_now(),
            frames_logged: 0,
            pending_upload: true,
        };
        let mut logged = LoggingTransport {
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
            active_services: HashMap::new(),
            started_utc_ms,
            started_instant: Instant::now(),
            manifest,
        };
        if let Some(mode) = header_mode {
            logged.log_session_header(mode);
        }
        logged.finalize_manifest().ok();
        Ok(logged)
    }

    fn log_session_header(&mut self, mode: &str) {
        let (secs, micros, millis) = now_parts();
        let line = Json::Object(vec![
            ("ts_ms".into(), Json::Number(millis as f64)),
            ("ts".into(), Json::String(format!("{secs}.{micros:06}"))),
            ("event".into(), Json::String("session".into())),
            ("mode".into(), Json::String(mode.to_string())),
            ("iface".into(), Json::String(self.iface.clone())),
            (
                "os".into(),
                Json::String(std::env::consts::OS.to_string()),
            ),
            ("vehicle_verified".into(), Json::Bool(false)),
        ]);
        let mut json_line = crate::json::stringify(&line);
        json_line.push('\n');
        let _ = self.jsonl_file.write_all(json_line.as_bytes());
        let _ = self.jsonl_file.flush();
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
            manifest: self.manifest.manifest_path.clone(),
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
        let old_manifest = self.manifest.manifest_path.clone();
        let (new_jsonl, new_candump, new_manifest) =
            session_paths(&self.dir, &self.date, &normalized);
        move_or_append(&self.jsonl_path, &new_jsonl)?;
        move_or_append(&self.candump_path, &new_candump)?;
        if old_manifest != new_manifest && old_manifest.exists() {
            let _ = fs::remove_file(&old_manifest);
        }
        self.vin = normalized.clone();
        self.jsonl_path = new_jsonl.clone();
        self.candump_path = new_candump.clone();
        self.jsonl_file = open_append(&self.jsonl_path)?;
        self.candump_file = open_append(&self.candump_path)?;
        self.manifest.manifest_path = new_manifest;
        self.manifest.jsonl_path = new_jsonl;
        self.manifest.candump_path = new_candump;
        self.manifest.vin = normalized;
        self.manifest.stem = format!("{}_{}", self.date, self.manifest.vin);
        self.finalize_manifest()?;
        Ok(())
    }

    fn log_frame(&mut self, direction: &str, frame: &Frame) {
        let (secs, micros, millis) = now_parts();
        let ts_us = self.started_instant.elapsed().as_micros() as u64;
        let data_spaces: Vec<String> = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        let data_hex: String = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        let id_text = format!("0x{:X}", frame.id);
        let pci = frame.data.first().map(|byte| byte >> 4);
        let (mut service_id, _annotated_name, nrc_code, nrc_text) =
            annotate_frame_payload(&frame.data);
        if service_id.is_none() && pci == Some(0x2) {
            service_id = self.active_services.get(&frame.id).copied();
        }
        if let (Some(sid), Some(0x1)) = (service_id, pci) {
            self.active_services.insert(frame.id, sid);
        }
        let service_name = service_id
            .and_then(uds_service_name)
            .map(str::to_string);
        let line = Json::Object(vec![
            ("ts_ms".into(), Json::Number(millis as f64)),
            ("ts_us".into(), Json::Number(ts_us as f64)),
            (
                "ts".into(),
                Json::String(format!("{secs}.{micros:06}")),
            ),
            (
                "bus".into(),
                Json::String(self.iface.clone()),
            ),
            (
                "bitrate".into(),
                Json::Number(f64::from(self.manifest.bitrate)),
            ),
            ("dir".into(), Json::String(direction.to_string())),
            ("id".into(), Json::String(id_text.clone())),
            ("can_id".into(), Json::String(id_text)),
            ("extended".into(), Json::Bool(frame.extended)),
            ("is_ext".into(), Json::Bool(frame.extended)),
            ("dlc".into(), Json::Number(frame.data.len() as f64)),
            ("data".into(), Json::String(data_spaces.join(" "))),
            ("data_hex".into(), Json::String(data_hex.clone())),
            (
                "service".into(),
                service_id
                    .map(|s| Json::String(format!("0x{s:02X}")))
                    .unwrap_or(Json::Null),
            ),
            (
                "service_name".into(),
                service_name
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "nrc".into(),
                nrc_code
                    .map(|n| Json::String(format!("0x{n:02X}")))
                    .unwrap_or(Json::Null),
            ),
            (
                "nrc_name".into(),
                nrc_text
                    .as_ref()
                    .map(|_| {
                        Json::String(
                            nrc_name(nrc_code.unwrap_or(0))
                                .unwrap_or("unknownNrc")
                                .to_string(),
                        )
                    })
                    .unwrap_or(Json::Null),
            ),
            (
                "nrc_text".into(),
                nrc_text
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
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
        self.manifest.frames_logged += 1;
        if self.manifest.frames_logged.is_multiple_of(64) {
            let _ = self.finalize_manifest();
        }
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

fn session_paths(dir: &Path, date: &str, vin: &str) -> (PathBuf, PathBuf, PathBuf) {
    let stem = format!("{date}_{vin}");
    (
        dir.join(format!("{stem}.jsonl")),
        dir.join(format!("{stem}.candump")),
        dir.join(format!("{stem}.manifest.json")),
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


// ---------------------------------------------------------------------------
// Read-only session verification / ISO-TP evidence analyzer (`verify-session`)
// ---------------------------------------------------------------------------

/// One row matched in the unified SQLite index (read-only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbMatch {
    pub table: String,
    pub identifier: String,
    pub kind: Option<String>,
    pub name: Option<String>,
    pub brand: Option<String>,
    pub source: Option<String>,
}

impl DbMatch {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("table".into(), Json::String(self.table.clone())),
            ("identifier".into(), Json::String(self.identifier.clone())),
            ("kind".into(), opt_json(&self.kind)),
            ("name".into(), opt_json(&self.name)),
            ("brand".into(), opt_json(&self.brand)),
            ("source".into(), opt_json(&self.source)),
        ])
    }
}

/// Read-only unified-DB lookup summary attached to a DID / DTC / NRC event.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DbLookup {
    pub known: bool,
    pub rows: usize,
    pub name: Option<String>,
    pub source: Option<String>,
    pub matches: Vec<DbMatch>,
}

impl DbLookup {
    fn from_matches(matches: Vec<DbMatch>) -> Self {
        let rows = matches.len();
        let name = matches
            .first()
            .and_then(|m| m.name.clone().or_else(|| Some(m.identifier.clone())));
        let source = matches.first().and_then(|m| m.source.clone());
        DbLookup {
            known: rows > 0,
            rows,
            name,
            source,
            matches,
        }
    }

    fn matches_json(&self) -> Json {
        Json::Array(self.matches.iter().map(DbMatch::to_json).collect())
    }
}

/// Positive `0x62` DID response extracted from an ISO-TP reassembled payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositiveDid {
    /// 4-hex uppercase DID (e.g. `F190`).
    pub id: String,
    /// Response data bytes after SID + DID, contiguous uppercase hex.
    pub data_hex: String,
    pub request_id: Option<String>,
    pub response_id: String,
    pub matched_request: bool,
    pub db: DbLookup,
}

impl PositiveDid {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("data_hex".into(), Json::String(self.data_hex.clone())),
            ("request_id".into(), opt_json(&self.request_id)),
            ("response_id".into(), Json::String(self.response_id.clone())),
            ("matched_request".into(), Json::Bool(self.matched_request)),
            ("sqlite_known".into(), Json::Bool(self.db.known)),
            ("sqlite_rows".into(), Json::Number(self.db.rows as f64)),
            ("sqlite_name".into(), opt_json(&self.db.name)),
            ("sqlite_source".into(), opt_json(&self.db.source)),
            ("sqlite_matches".into(), self.db.matches_json()),
        ])
    }
}

/// Positive `0x59` (UDS) / `0x58` (KWP) DTC response record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositiveDtc {
    /// 5-character SAE/J2012 base code (e.g. `P0301`).
    pub code: String,
    pub base_code: String,
    /// UDS 7-character code (`base_code` + failure type byte hex); equals
    /// `base_code` for 2-byte KWP records.
    pub full_code: String,
    pub failure_type: Option<u8>,
    pub status: u8,
    pub response_id: String,
    pub matched_request: bool,
    pub db: DbLookup,
}

impl PositiveDtc {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("base_code".into(), Json::String(self.base_code.clone())),
            ("full_code".into(), Json::String(self.full_code.clone())),
            (
                "failure_type".into(),
                match self.failure_type {
                    Some(ft) => Json::String(format!("0x{ft:02X}")),
                    None => Json::Null,
                },
            ),
            ("status".into(), Json::String(format!("0x{:02X}", self.status))),
            ("status_byte".into(), Json::Number(self.status as f64)),
            ("response_id".into(), Json::String(self.response_id.clone())),
            ("matched_request".into(), Json::Bool(self.matched_request)),
            ("sqlite_known".into(), Json::Bool(self.db.known)),
            ("sqlite_rows".into(), Json::Number(self.db.rows as f64)),
            ("sqlite_title".into(), opt_json(&self.db.name)),
            ("sqlite_name".into(), opt_json(&self.db.name)),
            ("sqlite_source".into(), opt_json(&self.db.source)),
            ("sqlite_matches".into(), self.db.matches_json()),
        ])
    }
}

/// Negative response `0x7F` event (service + NRC) with optional DID context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NrcEvent {
    pub service: u8,
    pub code: u8,
    pub did: Option<String>,
    pub request_id: Option<String>,
    pub response_id: String,
    pub matched_request: bool,
    pub db: Option<DbLookup>,
}

impl NrcEvent {
    fn to_json(&self) -> Json {
        let db = self.db.as_ref();
        let did_known = db.map(|d| d.known).unwrap_or(false);
        let did_rows = db.map(|d| d.rows).unwrap_or(0);
        Json::Object(vec![
            ("service".into(), Json::String(format!("0x{:02X}", self.service))),
            ("service_byte".into(), Json::Number(self.service as f64)),
            ("code".into(), Json::String(format!("0x{:02X}", self.code))),
            ("nrc".into(), Json::String(format!("0x{:02X}", self.code))),
            ("nrc_byte".into(), Json::Number(self.code as f64)),
            (
                "nrc_name".into(),
                nrc_name(self.code)
                    .map(|n| Json::String(n.to_string()))
                    .unwrap_or(Json::Null),
            ),
            ("did".into(), opt_json(&self.did)),
            ("request_id".into(), opt_json(&self.request_id)),
            ("response_id".into(), Json::String(self.response_id.clone())),
            ("matched_request".into(), Json::Bool(self.matched_request)),
            ("sqlite_known".into(), Json::Bool(did_known)),
            ("sqlite_rows".into(), Json::Number(did_rows as f64)),
            ("sqlite_name".into(), opt_json(&db.and_then(|d| d.name.clone()))),
            ("sqlite_source".into(), opt_json(&db.and_then(|d| d.source.clone()))),
            ("did_sqlite_known".into(), Json::Bool(did_known)),
            ("did_sqlite_rows".into(), Json::Number(did_rows as f64)),
            (
                "did_sqlite_name".into(),
                opt_json(&db.and_then(|d| d.name.clone())),
            ),
            (
                "did_sqlite_source".into(),
                opt_json(&db.and_then(|d| d.source.clone())),
            ),
            (
                "sqlite_matches".into(),
                db.map(DbLookup::matches_json).unwrap_or_else(|| Json::Array(Vec::new())),
            ),
        ])
    }
}

/// Response that could not be associated with a pending request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnmatchedResponse {
    pub id: String,
    pub direction: String,
    pub service: u8,
    pub payload_hex: String,
    pub reason: String,
}

impl UnmatchedResponse {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("direction".into(), Json::String(self.direction.clone())),
            ("service".into(), Json::String(format!("0x{:02X}", self.service))),
            ("payload_hex".into(), Json::String(self.payload_hex.clone())),
            ("reason".into(), Json::String(self.reason.clone())),
        ])
    }
}

/// Unclassified / malformed payload evidence record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownPayload {
    pub id: String,
    pub direction: String,
    pub data_hex: String,
    pub reason: String,
}

impl UnknownPayload {
    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("id".into(), Json::String(self.id.clone())),
            ("direction".into(), Json::String(self.direction.clone())),
            ("data_hex".into(), Json::String(self.data_hex.clone())),
            ("reason".into(), Json::String(self.reason.clone())),
        ])
    }
}

/// Read-only result of analyzing a recorded session `.jsonl` log.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SessionVerification {
    pub path: Option<String>,
    pub frames: usize,
    pub tx_frames: usize,
    pub rx_frames: usize,
    pub malformed_lines: usize,
    pub event_lines: usize,
    pub malformed_frames: usize,
    pub malformed_payloads: usize,
    pub unknown_payloads: usize,
    pub incomplete_iso_tp: usize,
    pub did_requests: usize,
    pub dtc_requests: usize,
    pub harmless_requests: usize,
    pub other_requests: usize,
    pub positive_dids: Vec<PositiveDid>,
    pub positive_dtcs: Vec<PositiveDtc>,
    pub nrc: Vec<NrcEvent>,
    pub unmatched: Vec<UnmatchedResponse>,
    pub unknown: Vec<UnknownPayload>,
    pub sqlite_path: Option<String>,
    pub sqlite_available: bool,
    pub sqlite_error: Option<String>,
}


impl SessionVerification {
    /// Compact report JSON (CLI adds `command`, `mode`, `path`).
    pub fn to_json(&self) -> Json {
        let malformed_total = self.malformed_lines
            + self.malformed_frames
            + self.malformed_payloads;
        Json::Object(vec![
            ("path".into(), opt_json(&self.path)),
            ("read_only".into(), Json::Bool(true)),
            ("vehicle_verified".into(), Json::Bool(false)),
            (
                "counts".into(),
                Json::Object(vec![
                    ("frames".into(), Json::Number(self.frames as f64)),
                    ("tx".into(), Json::Number(self.tx_frames as f64)),
                    ("rx".into(), Json::Number(self.rx_frames as f64)),
                    ("malformed".into(), Json::Number(malformed_total as f64)),
                    (
                        "malformed_lines".into(),
                        Json::Number(self.malformed_lines as f64),
                    ),
                    (
                        "malformed_frames".into(),
                        Json::Number(self.malformed_frames as f64),
                    ),
                    (
                        "malformed_payloads".into(),
                        Json::Number(self.malformed_payloads as f64),
                    ),
                    ("events".into(), Json::Number(self.event_lines as f64)),
                    ("did_requests".into(), Json::Number(self.did_requests as f64)),
                    ("dtc_requests".into(), Json::Number(self.dtc_requests as f64)),
                    (
                        "harmless_requests".into(),
                        Json::Number(self.harmless_requests as f64),
                    ),
                    (
                        "other_requests".into(),
                        Json::Number(self.other_requests as f64),
                    ),
                    (
                        "positive_dids".into(),
                        Json::Number(self.positive_dids.len() as f64),
                    ),
                    (
                        "positive_dtcs".into(),
                        Json::Number(self.positive_dtcs.len() as f64),
                    ),
                    ("nrc".into(), Json::Number(self.nrc.len() as f64)),
                    ("unmatched".into(), Json::Number(self.unmatched.len() as f64)),
                    ("unknown".into(), Json::Number(self.unknown.len() as f64)),
                    (
                        "incomplete_iso_tp".into(),
                        Json::Number(self.incomplete_iso_tp as f64),
                    ),
                ]),
            ),
            (
                "malformed".into(),
                Json::Object(vec![
                    ("lines".into(), Json::Number(self.malformed_lines as f64)),
                    ("frames".into(), Json::Number(self.malformed_frames as f64)),
                    (
                        "payloads".into(),
                        Json::Number(self.malformed_payloads as f64),
                    ),
                    ("total".into(), Json::Number(malformed_total as f64)),
                ]),
            ),
            (
                "sqlite".into(),
                Json::Object(vec![
                    ("path".into(), opt_json(&self.sqlite_path)),
                    ("available".into(), Json::Bool(self.sqlite_available)),
                    ("read_only".into(), Json::Bool(true)),
                    ("error".into(), opt_json(&self.sqlite_error)),
                ]),
            ),
            (
                "positive_dids".into(),
                Json::Array(self.positive_dids.iter().map(PositiveDid::to_json).collect()),
            ),
            (
                "positive_dtcs".into(),
                Json::Array(self.positive_dtcs.iter().map(PositiveDtc::to_json).collect()),
            ),
            (
                "nrc".into(),
                Json::Array(self.nrc.iter().map(NrcEvent::to_json).collect()),
            ),
            (
                "unmatched".into(),
                Json::Array(self.unmatched.iter().map(UnmatchedResponse::to_json).collect()),
            ),
            (
                "unknown".into(),
                Json::Array(self.unknown.iter().map(UnknownPayload::to_json).collect()),
            ),
        ])
    }
}

fn opt_json(value: &Option<String>) -> Json {
    value
        .as_ref()
        .map(|s| Json::String(s.clone()))
        .unwrap_or(Json::Null)
}

fn hex_compact(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

fn parse_hex_payload(raw: &str) -> Option<Vec<u8>> {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_whitespace() || ch == ':' || ch == '-' || ch == '_' {
            continue;
        }
        if !ch.is_ascii_hexdigit() {
            return None;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return None;
    }
    let bytes = cleaned.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
    }
    Some(out)
}

fn parse_can_id(raw: &str) -> Option<u32> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    if s.chars().all(|c| c.is_ascii_hexdigit()) {
        return u32::from_str_radix(s, 16).ok();
    }
    s.parse::<u32>().ok()
}

fn response_id_matches_request_id(request_id: u32, response_id: u32) -> bool {
    if request_id == response_id {
        return true;
    }
    if request_id == 0x7DF {
        return (0x7E8..=0x7EF).contains(&response_id);
    }
    if request_id <= 0x7F7 {
        return request_id.wrapping_add(8) == response_id;
    }
    if request_id & 0xFFFF_0000 == 0x18DA_0000 && response_id & 0xFFFF_0000 == 0x18DA_0000 {
        let req_ta = (request_id >> 8) & 0xFF;
        let req_sa = request_id & 0xFF;
        let resp_ta = (response_id >> 8) & 0xFF;
        let resp_sa = response_id & 0xFF;
        return req_ta == resp_sa && req_sa == resp_ta;
    }
    false
}

fn decode_sae_dtc(a: u8, b: u8) -> String {
    let prefix = match a >> 6 {
        0 => 'P',
        1 => 'C',
        2 => 'B',
        _ => 'U',
    };
    let d0 = (a >> 4) & 0x03;
    let d1 = a & 0x0F;
    let d2 = b >> 4;
    let d3 = b & 0x0F;
    format!("{prefix}{d0}{d1:X}{d2:X}{d3:X}")
}

fn nrc_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x11 => "serviceNotSupported",
        0x12 => "subFunctionNotSupported",
        0x13 => "incorrectMessageLengthOrInvalidFormat",
        0x21 => "busyRepeatRequest",
        0x22 => "conditionsNotCorrect",
        0x24 => "requestSequenceError",
        0x31 => "requestOutOfRange",
        0x33 => "securityAccessDenied",
        0x35 => "invalidKey",
        0x36 => "exceedNumberOfAttempts",
        0x37 => "requiredTimeDelayNotExpired",
        0x70 => "uploadDownloadNotAccepted",
        0x71 => "transferDataSuspended",
        0x72 => "generalProgrammingFailure",
        0x73 => "wrongBlockSequenceCounter",
        0x78 => "requestCorrectlyReceivedResponsePending",
        0x7E => "subFunctionNotSupportedInActiveSession",
        0x7F => "serviceNotSupportedInActiveSession",
        _ => return None,
    })
}

fn uds_service_name(service: u8) -> Option<&'static str> {
    Some(match service {
        0x10 | 0x50 => "DiagnosticSessionControl",
        0x11 | 0x51 => "ECUReset",
        0x14 | 0x54 => "ClearDiagnosticInformation",
        0x18 | 0x58 => "ReadDTCByStatus",
        0x19 | 0x59 => "ReadDTCInformation",
        0x1A | 0x5A => "ReadEcuIdentification",
        0x21 | 0x61 => "ReadDataByLocalIdentifier",
        0x22 | 0x62 => "ReadDataByIdentifier",
        0x23 | 0x63 => "ReadMemoryByAddress",
        0x27 | 0x67 => "SecurityAccess",
        0x28 | 0x68 => "CommunicationControl",
        0x29 | 0x69 => "Authentication",
        0x2E | 0x6E => "WriteDataByIdentifier",
        0x2F | 0x6F => "InputOutputControlByIdentifier",
        0x31 | 0x71 => "RoutineControl",
        0x34 | 0x74 => "RequestDownload",
        0x35 | 0x75 => "RequestUpload",
        0x36 | 0x76 => "TransferData",
        0x37 | 0x77 => "RequestTransferExit",
        0x3E | 0x7E => "TesterPresent",
        0x85 | 0xC5 => "ControlDTCSetting",
        0x86 | 0xC6 => "ResponseOnEvent",
        0x87 | 0xC7 => "LinkControl",
        0x7F => "NegativeResponse",
        _ => return None,
    })
}

/// Best-effort UDS/KWP annotation for a raw CAN frame: extracts the service
/// byte (and NRC for `0x7F`) from ISO-TP single/first frames without
/// buffering state.
fn annotate_frame_payload(data: &[u8]) -> (Option<u8>, Option<String>, Option<u8>, Option<String>) {
    if data.is_empty() {
        return (None, None, None, None);
    }
    let pci = data[0] >> 4;
    let payload: &[u8] = match pci {
        0x0 => {
            let len = (data[0] & 0x0F) as usize;
            if len == 0 || 1 + len > data.len() {
                return (None, None, None, None);
            }
            &data[1..1 + len]
        }
        0x1 => {
            if data.len() < 3 {
                return (None, None, None, None);
            }
            &data[2..]
        }
        _ => return (None, None, None, None),
    };
    let Some(&service) = payload.first() else {
        return (None, None, None, None);
    };
    let service_name = uds_service_name(service).map(str::to_string);
    if service == 0x7F && payload.len() >= 3 {
        let nrc = payload[2];
        let name = nrc_name(nrc).unwrap_or("unknownNrc");
        return (
            Some(service),
            service_name,
            Some(nrc),
            Some(format!("0x{nrc:02X} {name}")),
        );
    }
    (Some(service), service_name, None, None)
}

fn is_other_request_service(service: u8) -> bool {
    matches!(
        service,
        0x11 | 0x14 | 0x21 | 0x23 | 0x27 | 0x28 | 0x2E | 0x2F | 0x31 | 0x34 | 0x36 | 0x37 | 0x85
            | 0x86
            | 0x87
    )
}

#[derive(Clone, Debug)]
struct PendingRequest {
    service: u8,
    did: Option<String>,
    req_id_num: u32,
    req_id_label: String,
}

#[derive(Clone, Debug)]
struct ReassemblyState {
    expected: usize,
    data: Vec<u8>,
    next_seq: u8,
}

#[derive(Clone, Debug)]
struct ParsedDtcRecord {
    base_code: String,
    full_code: String,
    failure_type: Option<u8>,
    status: u8,
}

struct Analyzer {
    v: SessionVerification,
    pending: Vec<PendingRequest>,
    states: HashMap<(u32, bool), ReassemblyState>,
}

impl Analyzer {
    fn new() -> Self {
        Analyzer {
            v: SessionVerification::default(),
            pending: Vec::new(),
            states: HashMap::new(),
        }
    }

    fn push_unknown(&mut self, id: &str, direction: &str, data_hex: String, reason: &str) {
        self.v.unknown_payloads += 1;
        self.v.unknown.push(UnknownPayload {
            id: id.to_string(),
            direction: direction.to_string(),
            data_hex,
            reason: reason.to_string(),
        });
    }

    fn push_pending(&mut self, service: u8, did: Option<String>, id: u32, id_label: &str) {
        self.pending.push(PendingRequest {
            service,
            did,
            req_id_num: id,
            req_id_label: id_label.to_string(),
        });
    }

    fn take_pending_service(&mut self, service: u8, resp_id: u32) -> Option<PendingRequest> {
        if let Some(pos) = self.pending.iter().rposition(|p| {
            p.service == service && response_id_matches_request_id(p.req_id_num, resp_id)
        }) {
            return Some(self.pending.remove(pos));
        }
        self.pending
            .iter()
            .rposition(|p| p.service == service)
            .map(|pos| self.pending.remove(pos))
    }

    fn take_pending_did(&mut self, resp_id: u32, did: &str) -> Option<PendingRequest> {
        if let Some(pos) = self.pending.iter().rposition(|p| {
            p.service == 0x22
                && p.did.as_deref() == Some(did)
                && response_id_matches_request_id(p.req_id_num, resp_id)
        }) {
            return Some(self.pending.remove(pos));
        }
        if let Some(pos) = self.pending.iter().rposition(|p| {
            p.service == 0x22 && response_id_matches_request_id(p.req_id_num, resp_id)
        }) {
            return Some(self.pending.remove(pos));
        }
        if let Some(pos) = self
            .pending
            .iter()
            .rposition(|p| p.service == 0x22 && p.did.as_deref() == Some(did))
        {
            return Some(self.pending.remove(pos));
        }
        self.take_pending_service(0x22, resp_id)
    }

    fn push_frame(&mut self, frame: &SessionFrame) {
        let is_tx = frame.dir == "tx";
        if is_tx {
            self.v.tx_frames += 1;
        } else {
            self.v.rx_frames += 1;
        }
        let Some(id_num) = parse_can_id(&frame.id) else {
            self.v.malformed_frames += 1;
            self.push_unknown(
                &frame.id,
                &frame.dir,
                frame.data.clone(),
                "invalid_can_id",
            );
            return;
        };
        let Some(bytes) = parse_hex_payload(&frame.data) else {
            self.v.malformed_frames += 1;
            self.push_unknown(&frame.id, &frame.dir, frame.data.clone(), "invalid_hex_data");
            return;
        };
        if bytes.is_empty() {
            self.v.malformed_frames += 1;
            self.push_unknown(&frame.id, &frame.dir, String::new(), "empty_payload");
            return;
        }
        let pci = bytes[0] >> 4;
        match pci {
            0x0 => {
                let len = (bytes[0] & 0x0F) as usize;
                if len == 0 || len + 1 > bytes.len() {
                    self.v.malformed_frames += 1;
                    self.push_unknown(
                        &frame.id,
                        &frame.dir,
                        hex_compact(&bytes),
                        "invalid_single_frame_length",
                    );
                    return;
                }
                let payload = bytes[1..1 + len].to_vec();
                self.handle_payload(id_num, &frame.id, &frame.dir, &payload);
            }
            0x1 => {
                if bytes.len() < 2 {
                    self.v.malformed_frames += 1;
                    self.push_unknown(
                        &frame.id,
                        &frame.dir,
                        hex_compact(&bytes),
                        "truncated_first_frame",
                    );
                    return;
                }
                let total = (((bytes[0] & 0x0F) as usize) << 8) | bytes[1] as usize;
                if total == 0 {
                    self.v.malformed_frames += 1;
                    self.push_unknown(
                        &frame.id,
                        &frame.dir,
                        hex_compact(&bytes),
                        "zero_first_frame_length",
                    );
                    return;
                }
                let start = 2.min(bytes.len());
                let mut data = bytes[start..].to_vec();
                if data.len() >= total {
                    data.truncate(total);
                    self.handle_payload(id_num, &frame.id, &frame.dir, &data);
                } else {
                    self.states.insert(
                        (id_num, is_tx),
                        ReassemblyState {
                            expected: total,
                            data,
                            next_seq: 1,
                        },
                    );
                }
            }
            0x2 => {
                let seq = bytes[0] & 0x0F;
                let key = (id_num, is_tx);
                let mut completed: Option<Vec<u8>> = None;
                let mut failure: Option<&'static str> = None;
                if let Some(state) = self.states.get_mut(&key) {
                    if seq != state.next_seq {
                        failure = Some("iso_tp_sequence_error");
                        self.states.remove(&key);
                    } else {
                        state.data.extend_from_slice(&bytes[1..]);
                        state.next_seq = (seq + 1) & 0x0F;
                        if state.data.len() >= state.expected {
                            let mut payload = std::mem::take(&mut state.data);
                            payload.truncate(state.expected);
                            self.states.remove(&key);
                            completed = Some(payload);
                        }
                    }
                } else {
                    failure = Some("orphan_consecutive_frame");
                }
                if let Some(reason) = failure {
                    self.v.malformed_frames += 1;
                    self.push_unknown(&frame.id, &frame.dir, hex_compact(&bytes), reason);
                } else if let Some(payload) = completed {
                    self.handle_payload(id_num, &frame.id, &frame.dir, &payload);
                }
            }
            0x3 => {
                // Flow control frame: not an application payload.
            }
            _ => {
                self.v.malformed_frames += 1;
                self.push_unknown(
                    &frame.id,
                    &frame.dir,
                    hex_compact(&bytes),
                    "invalid_isotp_pci",
                );
            }
        }
    }

    fn handle_payload(&mut self, id_num: u32, id_label: &str, direction: &str, payload: &[u8]) {
        let Some(&sid) = payload.first() else {
            return;
        };
        match sid {
            0x22 => {
                if payload.len() < 3 {
                    self.v.malformed_payloads += 1;
                    self.push_unknown(id_label, direction, hex_compact(payload), "truncated_0x22");
                    return;
                }
                let did = format!("{:04X}", ((payload[1] as u16) << 8) | payload[2] as u16);
                self.v.did_requests += 1;
                self.push_pending(0x22, Some(did), id_num, id_label);
            }
            0x19 | 0x18 => {
                self.v.dtc_requests += 1;
                self.push_pending(sid, None, id_num, id_label);
            }
            0x10 | 0x3E => {
                self.v.harmless_requests += 1;
                self.push_pending(sid, None, id_num, id_label);
            }
            service if is_other_request_service(service) => {
                self.v.other_requests += 1;
                self.push_pending(service, None, id_num, id_label);
            }
            0x62 => self.handle_did_response(id_num, id_label, direction, payload),
            0x59 => self.handle_dtc_response(id_num, id_label, direction, payload, false),
            0x58 => self.handle_dtc_response(id_num, id_label, direction, payload, true),
            0x7F => self.handle_nrc(id_num, id_label, direction, payload),
            service if (0x40..=0x7E).contains(&service) => {
                let expected = service - 0x40;
                let matched = self.take_pending_service(expected, id_num);
                if matched.is_none() {
                    self.v.unmatched.push(UnmatchedResponse {
                        id: id_label.to_string(),
                        direction: direction.to_string(),
                        service,
                        payload_hex: hex_compact(payload),
                        reason: format!("no_matching_0x{expected:02X}_request"),
                    });
                }
            }
            _ => {
                self.push_unknown(
                    id_label,
                    direction,
                    hex_compact(payload),
                    "unrecognized_service",
                );
            }
        }
    }

    fn handle_did_response(&mut self, id_num: u32, id_label: &str, direction: &str, payload: &[u8]) {
        if payload.len() < 3 {
            self.v.malformed_payloads += 1;
            self.push_unknown(id_label, direction, hex_compact(payload), "truncated_0x62");
            return;
        }
        let did = format!("{:04X}", ((payload[1] as u16) << 8) | payload[2] as u16);
        let matched = self.take_pending_did(id_num, &did);
        let request_id = matched.as_ref().map(|p| p.req_id_label.clone());
        if matched.is_none() {
            self.v.unmatched.push(UnmatchedResponse {
                id: id_label.to_string(),
                direction: direction.to_string(),
                service: 0x62,
                payload_hex: hex_compact(payload),
                reason: "no_matching_0x22_request".to_string(),
            });
        }
        self.v.positive_dids.push(PositiveDid {
            id: did,
            data_hex: hex_compact(&payload[3..]),
            request_id,
            response_id: id_label.to_string(),
            matched_request: matched.is_some(),
            db: DbLookup::default(),
        });
    }

    fn handle_dtc_response(
        &mut self,
        id_num: u32,
        id_label: &str,
        direction: &str,
        payload: &[u8],
        kwp: bool,
    ) {
        let expected_service = if kwp { 0x18 } else { 0x19 };
        let matched = self.take_pending_service(expected_service, id_num);
        let parsed = if kwp {
            parse_kwp_58(payload)
        } else {
            parse_uds_59(payload)
        };
        match parsed {
            Ok(records) => {
                if matched.is_none() {
                    self.v.unmatched.push(UnmatchedResponse {
                        id: id_label.to_string(),
                        direction: direction.to_string(),
                        service: payload[0],
                        payload_hex: hex_compact(payload),
                        reason: format!("no_matching_0x{expected_service:02X}_request"),
                    });
                }
                for rec in records {
                    self.v.positive_dtcs.push(PositiveDtc {
                        code: rec.base_code.clone(),
                        base_code: rec.base_code,
                        full_code: rec.full_code,
                        failure_type: rec.failure_type,
                        status: rec.status,
                        response_id: id_label.to_string(),
                        matched_request: matched.is_some(),
                        db: DbLookup::default(),
                    });
                }
            }
            Err(reason) => {
                self.v.malformed_payloads += 1;
                self.push_unknown(id_label, direction, hex_compact(payload), reason);
                if matched.is_none() {
                    self.v.unmatched.push(UnmatchedResponse {
                        id: id_label.to_string(),
                        direction: direction.to_string(),
                        service: payload[0],
                        payload_hex: hex_compact(payload),
                        reason: format!("no_matching_0x{expected_service:02X}_request"),
                    });
                }
            }
        }
    }

    fn handle_nrc(&mut self, id_num: u32, id_label: &str, direction: &str, payload: &[u8]) {
        if payload.len() < 3 {
            self.v.malformed_payloads += 1;
            self.push_unknown(id_label, direction, hex_compact(payload), "truncated_0x7F");
            return;
        }
        let service = payload[1];
        let code = payload[2];
        let matched = self.take_pending_service(service, id_num);
        let did = matched.as_ref().and_then(|p| p.did.clone());
        let request_id = matched.as_ref().map(|p| p.req_id_label.clone());
        if matched.is_none() {
            self.v.unmatched.push(UnmatchedResponse {
                id: id_label.to_string(),
                direction: direction.to_string(),
                service: 0x7F,
                payload_hex: hex_compact(payload),
                reason: format!("no_matching_0x{service:02X}_request"),
            });
        }
        self.v.nrc.push(NrcEvent {
            service,
            code,
            did,
            request_id,
            response_id: id_label.to_string(),
            matched_request: matched.is_some(),
            db: None,
        });
    }

    fn finish(mut self, db_path: Option<&Path>) -> SessionVerification {
        if !self.states.is_empty() {
            let leftovers: Vec<(u32, bool, ReassemblyState)> = self
                .states
                .drain()
                .map(|((id, is_tx), state)| (id, is_tx, state))
                .collect();
            for (id, is_tx, state) in leftovers {
                self.v.incomplete_iso_tp += 1;
                let label = format!("0x{id:X}");
                self.push_unknown(
                    &label,
                    if is_tx { "tx" } else { "rx" },
                    hex_compact(&state.data),
                    "incomplete_isotp_message",
                );
            }
        }
        enrich_with_sqlite(&mut self.v, db_path);
        self.v
    }
}

fn parse_dtc_record(rec: &[u8], uds: bool) -> ParsedDtcRecord {
    let base_code = decode_sae_dtc(rec[0], rec[1]);
    let (failure_type, full_code) = if uds {
        let ft = rec[2];
        (Some(ft), format!("{base_code}{ft:02X}"))
    } else {
        (None, base_code.clone())
    };
    ParsedDtcRecord {
        base_code,
        full_code,
        failure_type,
        status: if uds { rec[3] } else { rec[2] },
    }
}

fn parse_uds_59(payload: &[u8]) -> std::result::Result<Vec<ParsedDtcRecord>, &'static str> {
    if payload.len() < 2 {
        return Err("truncated_0x59");
    }
    let sub = payload[1];
    if matches!(sub, 0x01 | 0x03) {
        return Ok(Vec::new());
    }
    let body = &payload[2..];
    if matches!(sub, 0x04 | 0x06 | 0x08) {
        if payload.len() < 6 {
            return Err("truncated_0x59_snapshot");
        }
        return Ok(vec![parse_dtc_record(&payload[2..6], true)]);
    }
    let records = if matches!(sub, 0x02 | 0x0A | 0x0B) {
        if body.len() >= 4 && body.len().is_multiple_of(4) {
            // Tolerate synthetic flows without the availability mask byte.
            body
        } else if body.is_empty() {
            return Err("truncated_0x59");
        } else if (body.len() - 1).is_multiple_of(4) {
            &body[1..]
        } else {
            return Err("truncated_0x59_dtc_records");
        }
    } else if body.len().is_multiple_of(4) {
        body
    } else if !body.is_empty() && (body.len() - 1).is_multiple_of(4) {
        &body[1..]
    } else {
        return Ok(Vec::new());
    };
    if !records.len().is_multiple_of(4) {
        return Err("truncated_0x59_dtc_records");
    }
    Ok(records
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| parse_dtc_record(c, true))
        .collect())
}

fn parse_kwp_58(payload: &[u8]) -> std::result::Result<Vec<ParsedDtcRecord>, &'static str> {
    if payload.len() < 2 {
        return Err("truncated_0x58");
    }
    let count = payload[1] as usize;
    let records: &[u8] = if payload.len() == 2 + count * 3 {
        &payload[2..]
    } else if payload.len() >= 3 && (payload.len() - 1).is_multiple_of(3) && count > 0 {
        // Tolerate synthetic KWP flows without an explicit count byte.
        &payload[1..]
    } else if payload.len() == 2 && count == 0 {
        &[]
    } else {
        return Err("truncated_0x58_dtc_records");
    };
    if !records.len().is_multiple_of(3) {
        return Err("truncated_0x58_dtc_records");
    }
    Ok(records
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| parse_dtc_record(c, false))
        .collect())
}

fn build_lookup(matches: Vec<DbMatch>) -> DbLookup {
    DbLookup::from_matches(matches)
}

fn lookup_did(conn: &rusqlite::Connection, did: &str) -> DbLookup {
    let norm = did.trim().to_ascii_uppercase();
    let pref = format!("0X{norm}");
    let mut matches = Vec::new();
    let full_sql = "SELECT kind, identifier, name, brand, source FROM dids_pids \
                    WHERE UPPER(TRIM(identifier)) = ?1 OR UPPER(TRIM(identifier)) = ?2 \
                    ORDER BY kind, brand, identifier LIMIT 100";
    if let Ok(mut stmt) = conn.prepare(full_sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![norm, pref], |row| {
            Ok(DbMatch {
                table: "dids_pids".to_string(),
                kind: row.get::<_, Option<String>>(0)?,
                identifier: row.get::<_, String>(1)?,
                name: row.get::<_, Option<String>>(2)?,
                brand: row.get::<_, Option<String>>(3)?,
                source: row.get::<_, Option<String>>(4)?,
            })
        }) {
            for row in rows.flatten() {
                matches.push(row);
            }
        }
        return build_lookup(matches);
    }
    // Fallback for minimal test databases lacking optional columns.
    let fallback_sql = "SELECT identifier, name, source FROM dids_pids \
                        WHERE UPPER(TRIM(identifier)) = ?1 OR UPPER(TRIM(identifier)) = ?2 LIMIT 100";
    if let Ok(mut stmt) = conn.prepare(fallback_sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![norm, pref], |row| {
            Ok(DbMatch {
                table: "dids_pids".to_string(),
                identifier: row.get::<_, String>(0)?,
                kind: None,
                name: row.get::<_, Option<String>>(1)?,
                brand: None,
                source: row.get::<_, Option<String>>(2)?,
            })
        }) {
            for row in rows.flatten() {
                matches.push(row);
            }
        }
    }
    build_lookup(matches)
}

fn lookup_dtc(conn: &rusqlite::Connection, full_code: &str, base_code: &str) -> DbLookup {
    let full = full_code.trim().to_ascii_uppercase();
    let base = base_code.trim().to_ascii_uppercase();
    let mut matches = Vec::new();
    let full_sql = "SELECT code, brand, title, source FROM dtcs \
                    WHERE UPPER(TRIM(code)) = ?1 OR UPPER(TRIM(code)) = ?2 \
                    ORDER BY brand, code LIMIT 100";
    if let Ok(mut stmt) = conn.prepare(full_sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![full, base], |row| {
            Ok(DbMatch {
                table: "dtcs".to_string(),
                identifier: row.get::<_, String>(0)?,
                kind: None,
                name: row.get::<_, Option<String>>(2)?,
                brand: row.get::<_, Option<String>>(1)?,
                source: row.get::<_, Option<String>>(3)?,
            })
        }) {
            for row in rows.flatten() {
                matches.push(row);
            }
        }
        return build_lookup(matches);
    }
    let fallback_sql = "SELECT code, title, source FROM dtcs \
                        WHERE UPPER(TRIM(code)) = ?1 OR UPPER(TRIM(code)) = ?2 LIMIT 100";
    if let Ok(mut stmt) = conn.prepare(fallback_sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![full, base], |row| {
            Ok(DbMatch {
                table: "dtcs".to_string(),
                identifier: row.get::<_, String>(0)?,
                kind: None,
                name: row.get::<_, Option<String>>(1)?,
                brand: None,
                source: row.get::<_, Option<String>>(2)?,
            })
        }) {
            for row in rows.flatten() {
                matches.push(row);
            }
        }
    }
    build_lookup(matches)
}

fn open_sqlite_read_only(path: &Path) -> std::result::Result<rusqlite::Connection, String> {
    if !path.is_file() {
        return Err(format!("database not found: {}", path.display()));
    }
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(path, flags)
        .map_err(|err| format!("open read-only {}: {err}", path.display()))?;
    conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })
    .map_err(|err| format!("validate {}: {err}", path.display()))?;
    Ok(conn)
}

fn enrich_with_sqlite(v: &mut SessionVerification, db_path: Option<&Path>) {
    let Some(path) = db_path else {
        v.sqlite_path = None;
        v.sqlite_available = false;
        return;
    };
    v.sqlite_path = Some(path.to_string_lossy().into_owned());
    let conn = match open_sqlite_read_only(path) {
        Ok(conn) => conn,
        Err(err) => {
            v.sqlite_available = false;
            v.sqlite_error = Some(err);
            return;
        }
    };
    v.sqlite_available = true;
    v.sqlite_error = None;
    for pd in &mut v.positive_dids {
        pd.db = lookup_did(&conn, &pd.id);
    }
    for dt in &mut v.positive_dtcs {
        dt.db = lookup_dtc(&conn, &dt.full_code, &dt.base_code);
    }
    for nrc in &mut v.nrc {
        if let Some(did) = nrc.did.clone() {
            nrc.db = Some(lookup_did(&conn, &did));
        }
    }
}

/// Analyze raw session frames (reassembling ISO-TP and optionally matching
/// DIDs/DTCs against a read-only unified SQLite index).
pub fn analyze_session_frames(
    frames: &[SessionFrame],
    db_path: Option<&Path>,
) -> SessionVerification {
    let mut analyzer = Analyzer::new();
    for frame in frames {
        analyzer.v.frames += 1;
        analyzer.push_frame(frame);
    }
    analyzer.finish(db_path)
}

/// Parsed session `.jsonl` contents plus metadata extracted from event and
/// frame lines, used by both read-only verification and `--promote`.
#[derive(Clone, Debug, Default)]
struct SessionDetails {
    frames: Vec<SessionFrame>,
    total: usize,
    malformed: usize,
    events: usize,
    metadata: SessionMetadata,
}

fn set_first_metadata_string(slot: &mut Option<String>, value: &Json) {
    if slot.is_none() {
        if let Some(raw) = value.as_str() {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                *slot = Some(trimmed.to_string());
            }
        }
    }
}

fn collect_session_metadata(value: &Json, meta: &mut SessionMetadata) {
    let Json::Object(entries) = value else {
        return;
    };
    for (key, val) in entries {
        match key.trim().to_ascii_lowercase().as_str() {
            "mode" => {
                if let Some(raw) = val.as_str() {
                    let norm = raw.trim().to_ascii_lowercase();
                    if !norm.is_empty() {
                        meta.modes.insert(norm);
                    }
                }
            }
            "iface" | "interface" | "transport" => {
                if let Some(raw) = val.as_str() {
                    let label = raw.trim();
                    if !label.is_empty()
                        && !meta.interfaces.iter().any(|existing| existing == label)
                    {
                        meta.interfaces.push(label.to_string());
                    }
                }
            }
            "os" | "platform" => set_first_metadata_string(&mut meta.os, val),
            "adapter" => set_first_metadata_string(&mut meta.adapter, val),
            "brand" => set_first_metadata_string(&mut meta.brand, val),
            "vin" => set_first_metadata_string(&mut meta.vin, val),
            "ecu_part_number" | "part_number" => {
                set_first_metadata_string(&mut meta.ecu_part_number, val)
            }
            "simulator" => {
                let flag = match val {
                    Json::Bool(flag) => *flag,
                    Json::String(raw) => raw.trim().eq_ignore_ascii_case("true"),
                    _ => false,
                };
                if flag {
                    meta.simulator_flag = true;
                }
            }
            "metadata" | "meta" | "header" | "session" if val.as_object().is_some() => {
                collect_session_metadata(val, meta);
            }
            _ => {}
        }
    }
}

fn read_session_details(path: &Path) -> Result<SessionDetails> {
    let file = File::open(path)
        .map_err(|err| Error::Io(format!("open session log {}: {err}", path.display())))?;
    let reader = BufReader::new(file);
    let mut details = SessionDetails::default();
    for line in reader.lines() {
        let line =
            line.map_err(|err| Error::Io(format!("read session log {}: {err}", path.display())))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = crate::json::parse(line) else {
            details.malformed += 1;
            continue;
        };
        if value.as_object().is_some() {
            collect_session_metadata(&value, &mut details.metadata);
        }
        if value.get("event").and_then(|v| v.as_str()).is_some() {
            details.events += 1;
            continue;
        }
        let Some(frame) = parse_session_frame(&value) else {
            details.malformed += 1;
            continue;
        };
        details.total += 1;
        details.frames.push(frame);
    }
    Ok(details)
}

fn verify_details(
    path: &Path,
    details: &SessionDetails,
    db_path: Option<&Path>,
) -> SessionVerification {
    let mut analyzer = Analyzer::new();
    for frame in &details.frames {
        analyzer.v.frames += 1;
        analyzer.push_frame(frame);
    }
    analyzer.v.malformed_lines = details.malformed;
    analyzer.v.event_lines = details.events;
    let mut report = analyzer.finish(db_path);
    report.path = Some(path.to_string_lossy().into_owned());
    report.frames = details.total;
    report
}

/// Read a session `.jsonl` file and produce a read-only verification report.
/// Never writes to the session log or the unified SQLite database.
pub fn verify_session_file(path: &Path, db_path: Option<&Path>) -> Result<SessionVerification> {
    let details = read_session_details(path)?;
    Ok(verify_details(path, &details, db_path))
}

// ---------------------------------------------------------------------------
// WP27 real-vehicle promotion (`verify-session --promote`)
// ---------------------------------------------------------------------------

/// Whether `vin` exactly matches any built-in brand-pack simulator VIN.
pub fn is_known_simulator_vin(raw: &str) -> bool {
    let trimmed = raw.trim();
    BRANDS
        .iter()
        .any(|brand| brand.vin.eq_ignore_ascii_case(trimmed))
}

/// Validate a VIN for real-vehicle promotion: 17 valid ISO-3779 characters,
/// not a brand-pack simulator VIN, not a `VINAAA`/`XXX` placeholder, not a
/// repeated-character or all-zero-serial placeholder.
pub fn validate_real_vehicle_vin(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::Protocol("missing VIN".into()));
    }
    if is_known_simulator_vin(trimmed) {
        return Err(Error::Blocked(format!(
            "simulator brand-pack VIN {trimmed} cannot be promoted"
        )));
    }
    let upper_raw = trimmed.to_ascii_uppercase();
    if upper_raw.starts_with("VIN")
        || upper_raw.contains("VINAAA")
        || upper_raw.contains("XXX")
        || upper_raw.contains("AAA")
    {
        return Err(Error::Blocked(format!(
            "placeholder VIN {upper_raw} cannot be promoted"
        )));
    }
    let vin = validate_vin(trimmed)?;
    let unique: BTreeSet<char> = vin.chars().collect();
    if unique.len() <= 3 {
        return Err(Error::Blocked(format!(
            "repeated-character placeholder VIN {vin} cannot be promoted"
        )));
    }
    let serial: Vec<char> = vin.chars().skip(11).collect();
    if serial.windows(2).all(|pair| pair[0] == pair[1]) {
        return Err(Error::Blocked(format!(
            "placeholder serial VIN {vin} cannot be promoted"
        )));
    }
    Ok(vin)
}

fn is_simulator_interface_label(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if matches!(lower.as_str(), "sim" | "mock" | "simulator" | "simulation") {
        return true;
    }
    lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| token.starts_with("sim") || token.starts_with("mock"))
}

fn validate_real_session_metadata(meta: &SessionMetadata) -> std::result::Result<(), String> {
    if meta.simulator_flag {
        return Err("simulator session metadata flag rejected; only real-vehicle sessions can be promoted".into());
    }
    if meta.modes.is_empty() {
        return Err(
            "missing session mode metadata (expected explicit mode=\"real\"); cannot promote"
                .into(),
        );
    }
    let modes: Vec<&str> = meta.modes.iter().map(String::as_str).collect();
    if modes
        .iter()
        .any(|mode| matches!(*mode, "sim" | "simulation" | "mock" | "simulator"))
    {
        return Err(format!(
            "simulator session mode rejected (modes: {}); only mode=\"real\" can be promoted",
            modes.join(", ")
        ));
    }
    if modes.iter().any(|mode| *mode != "real") {
        return Err(format!(
            "non-real session mode rejected (modes: {}); only mode=\"real\" can be promoted",
            modes.join(", ")
        ));
    }
    for label in &meta.interfaces {
        if is_simulator_interface_label(label) {
            return Err(format!(
                "simulator interface/transport '{label}' rejected; only real-vehicle sessions can be promoted"
            ));
        }
    }
    Ok(())
}

fn frame_vin_evidence(verification: &SessionVerification) -> Option<String> {
    for did in &verification.positive_dids {
        let raw = did.id.trim();
        let norm = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        if norm.eq_ignore_ascii_case("F190") {
            if let Some(bytes) = parse_hex_payload(&did.data_hex) {
                if let Some(vin) = find_vin_in_bytes(&bytes) {
                    return Some(vin);
                }
            }
        }
    }
    None
}

fn frame_ecu_part_number_evidence(verification: &SessionVerification) -> Option<String> {
    for did in &verification.positive_dids {
        let raw = did.id.trim();
        let norm = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        if norm.eq_ignore_ascii_case("F187") {
            let Some(bytes) = parse_hex_payload(&did.data_hex) else {
                continue;
            };
            let trimmed: Vec<u8> = bytes
                .into_iter()
                .skip_while(|byte| *byte == 0 || *byte == b' ')
                .collect();
            let text: String = trimmed
                .into_iter()
                .take_while(|byte| *byte != 0 && *byte != b'\r' && *byte != b'\n')
                .filter(|byte| byte.is_ascii_graphic() || *byte == b' ')
                .map(char::from)
                .collect();
            let text = text.trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
            if !did.data_hex.is_empty() {
                return Some(did.data_hex.clone());
            }
        }
    }
    None
}

fn filename_vin_evidence(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let (_, vin) = stem.split_once('_')?;
    let trimmed = vin.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        return None;
    }
    if trimmed.len() == 17 {
        Some(trimmed.to_ascii_uppercase())
    } else {
        None
    }
}

fn resolve_session_vin(
    meta: &SessionMetadata,
    path: &Path,
    verification: &SessionVerification,
) -> std::result::Result<String, String> {
    let mut candidates: Vec<(&str, String)> = Vec::new();
    if let Some(vin) = &meta.vin {
        candidates.push(("metadata", vin.clone()));
    }
    if let Some(vin) = frame_vin_evidence(verification) {
        candidates.push(("frame", vin));
    }
    if let Some(vin) = filename_vin_evidence(path) {
        candidates.push(("filename", vin));
    }
    if candidates.is_empty() {
        return Err(
            "missing valid 17-character VIN in session metadata, filename or frame evidence"
                .into(),
        );
    }
    let mut chosen: Option<String> = None;
    for (source, raw) in candidates {
        match validate_real_vehicle_vin(&raw) {
            Ok(vin) => {
                if let Some(previous) = &chosen {
                    if previous != &vin {
                        return Err(format!(
                            "conflicting VIN evidence: {previous} vs {vin} ({source})"
                        ));
                    }
                } else {
                    chosen = Some(vin);
                }
            }
            Err(err) => return Err(format!("{source} VIN rejected: {err}")),
        }
    }
    chosen.ok_or_else(|| "missing valid 17-character VIN".into())
}

fn session_brand_for(vin: &str, meta: &SessionMetadata) -> String {
    if let Some(profile) = brand_for_wmi(&vin[..3]) {
        return profile.id.to_string();
    }
    meta.brand
        .as_deref()
        .map(|brand| brand.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn opt_str_json(value: Option<&str>) -> Json {
    value
        .map(|text| Json::String(text.to_string()))
        .unwrap_or(Json::Null)
}

fn sha256_file_hex(path: &Path) -> Result<String> {
    let mut file = File::open(path)
        .map_err(|err| Error::Io(format!("open session log {}: {err}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|err| Error::Io(format!("read session log {}: {err}", path.display())))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

fn utc_iso_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let seconds_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[derive(Clone, Debug)]
struct PromotedOverlayRecord {
    kind: String,
    identifier: String,
    brand: String,
    data_hex: String,
    evidence_json: String,
}

fn create_private_overlay_file(path: &Path) -> Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(err) => {
            return Err(Error::Io(format!(
                "create verified overlay {}: {err}",
                path.display()
            )))
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_verified_overlay(
    overlay_path: &Path,
    source_path: &str,
    session_sha256: &str,
    vin: &str,
    verified_at: &str,
    iface: Option<&str>,
    os: Option<&str>,
    adapter: Option<&str>,
    records: &[PromotedOverlayRecord],
) -> Result<()> {
    if let Some(parent) = overlay_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                Error::Io(format!(
                    "create verified overlay dir {}: {err}",
                    parent.display()
                ))
            })?;
        }
    }
    create_private_overlay_file(overlay_path)?;
    let mut conn = rusqlite::Connection::open(overlay_path).map_err(|err| {
        Error::Io(format!(
            "open verified overlay {}: {err}",
            overlay_path.display()
        ))
    })?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
    crate::unified_db::init_verified_overlay_schema(&conn)?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO verified_sessions \
         (session_sha256, source_path, vin, verified_at, iface, os, adapter, \
          records_promoted, vehicle_verified) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)",
        rusqlite::params![
            session_sha256,
            source_path,
            vin,
            verified_at,
            iface,
            os,
            adapter,
            records.len() as i64,
        ],
    )?;
    for record in records {
        tx.execute(
            "INSERT OR REPLACE INTO verified_records \
             (kind, identifier, brand, vin, verified_at, session_sha256, \
              evidence_json, data_hex) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                record.kind,
                record.identifier,
                record.brand,
                vin,
                verified_at,
                session_sha256,
                record.evidence_json,
                record.data_hex,
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Structured result of `verify-session --promote`. Rejections are returned
/// as `promoted: false` with an explicit `reason` and never create an overlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromotionReport {
    pub path: String,
    pub overlay_path: String,
    pub promoted: bool,
    pub vehicle_verified: bool,
    pub reason: Option<String>,
    pub session_sha256: Option<String>,
    pub vin: Option<String>,
    pub verified_at: Option<String>,
    pub iface: Option<String>,
    pub os: Option<String>,
    pub adapter: Option<String>,
    pub records_promoted: usize,
    pub did_records: usize,
    pub dtc_records: usize,
    pub verification: SessionVerification,
}

impl PromotionReport {
    pub fn to_json(&self) -> Json {
        let mut entries: Vec<(String, Json)> = vec![
            ("command".into(), Json::String("verify-session".into())),
            ("path".into(), Json::String(self.path.clone())),
            ("read_only".into(), Json::Bool(false)),
            ("promoted".into(), Json::Bool(self.promoted)),
            ("vehicle_verified".into(), Json::Bool(self.vehicle_verified)),
            ("overlay_path".into(), Json::String(self.overlay_path.clone())),
            (
                "records_promoted".into(),
                Json::Number(self.records_promoted as f64),
            ),
            ("did_records".into(), Json::Number(self.did_records as f64)),
            ("dtc_records".into(), Json::Number(self.dtc_records as f64)),
            ("session_sha256".into(), opt_json(&self.session_sha256)),
            ("vin".into(), opt_json(&self.vin)),
            ("verified_at".into(), opt_json(&self.verified_at)),
            ("iface".into(), opt_json(&self.iface)),
            ("os".into(), opt_json(&self.os)),
            ("adapter".into(), opt_json(&self.adapter)),
            ("rejected".into(), Json::Bool(!self.promoted)),
            ("rejected_reason".into(), opt_json(&self.reason)),
            ("reason".into(), opt_json(&self.reason)),
        ];
        if let Json::Object(verification_entries) = self.verification.to_json() {
            for (key, value) in verification_entries {
                if matches!(key.as_str(), "path" | "read_only" | "vehicle_verified") {
                    continue;
                }
                entries.push((key, value));
            }
        }
        Json::Object(entries)
    }
}

/// Verify a recorded session and promote only proven positive `0x62` DID and
/// `0x59`/`0x58` DTC responses from an explicit `mode:"real"` session with a
/// valid non-simulator VIN into the runtime verified overlay SQLite DB.
/// Never modifies the session log or the base unified SQLite database.
pub fn promote_session_file(
    path: &Path,
    db_path: Option<&Path>,
    overlay_path: &Path,
) -> Result<PromotionReport> {
    let details = read_session_details(path)?;
    let verification = verify_details(path, &details, db_path);
    let session_sha256 = sha256_file_hex(path)?;
    let verified_at = utc_iso_now();
    let source_path = path.to_string_lossy().into_owned();
    let iface = details.metadata.interfaces.first().cloned();
    let os = details.metadata.os.clone();
    let adapter = details.metadata.adapter.clone();
    let mut report = PromotionReport {
        path: source_path.clone(),
        overlay_path: overlay_path.to_string_lossy().into_owned(),
        promoted: false,
        vehicle_verified: false,
        reason: None,
        session_sha256: Some(session_sha256.clone()),
        vin: None,
        verified_at: Some(verified_at.clone()),
        iface: iface.clone(),
        os: os.clone(),
        adapter: adapter.clone(),
        records_promoted: 0,
        did_records: 0,
        dtc_records: 0,
        verification: verification.clone(),
    };
    let reject = |mut report: PromotionReport, reason: String| {
        report.promoted = false;
        report.vehicle_verified = false;
        report.reason = Some(reason);
        Ok(report)
    };
    if let Err(reason) = validate_real_session_metadata(&details.metadata) {
        return reject(report, reason);
    }
    let vin = match resolve_session_vin(&details.metadata, path, &verification) {
        Ok(vin) => vin,
        Err(reason) => return reject(report, reason),
    };
    report.vin = Some(vin.clone());
    let brand = session_brand_for(&vin, &details.metadata);
    let ecu_part_number_owned = details
        .metadata
        .ecu_part_number
        .clone()
        .or_else(|| frame_ecu_part_number_evidence(&verification));
    let ecu_part_number = ecu_part_number_owned.as_deref();
    let mut records: BTreeMap<(String, String), PromotedOverlayRecord> = BTreeMap::new();

    for did in &verification.positive_dids {
        let identifier = did.id.trim().to_ascii_uppercase();
        if identifier.is_empty() {
            continue;
        }
        let evidence = Json::Object(vec![
            ("type".into(), Json::String("did".into())),
            ("kind".into(), Json::String("did".into())),
            ("identifier".into(), Json::String(identifier.clone())),
            ("data_hex".into(), Json::String(did.data_hex.clone())),
            ("request_id".into(), opt_json(&did.request_id)),
            ("response_id".into(), Json::String(did.response_id.clone())),
            ("matched_request".into(), Json::Bool(did.matched_request)),
            ("sqlite_known".into(), Json::Bool(did.db.known)),
            ("sqlite_name".into(), opt_json(&did.db.name)),
            ("source_path".into(), Json::String(source_path.clone())),
            ("session_sha256".into(), Json::String(session_sha256.clone())),
            ("vin".into(), Json::String(vin.clone())),
            ("verified_at".into(), Json::String(verified_at.clone())),
            ("mode".into(), Json::String("real".into())),
            ("iface".into(), opt_str_json(iface.as_deref())),
            ("os".into(), opt_str_json(os.as_deref())),
            ("adapter".into(), opt_str_json(adapter.as_deref())),
            ("ecu_part_number".into(), opt_str_json(ecu_part_number)),
            ("vehicle_verified".into(), Json::Bool(true)),
        ]);
        records.insert(
            ("did".to_string(), identifier.clone()),
            PromotedOverlayRecord {
                kind: "did".to_string(),
                identifier,
                brand: brand.clone(),
                data_hex: did.data_hex.clone(),
                evidence_json: crate::json::stringify(&evidence),
            },
        );
    }

    for dtc in &verification.positive_dtcs {
        let identifier = dtc.base_code.trim().to_ascii_uppercase();
        if identifier.is_empty() {
            continue;
        }
        let evidence = Json::Object(vec![
            ("type".into(), Json::String("dtc".into())),
            ("kind".into(), Json::String("dtc".into())),
            ("identifier".into(), Json::String(identifier.clone())),
            ("base_code".into(), Json::String(dtc.base_code.clone())),
            ("full_code".into(), Json::String(dtc.full_code.clone())),
            (
                "failure_type".into(),
                match dtc.failure_type {
                    Some(value) => Json::String(format!("0x{value:02X}")),
                    None => Json::Null,
                },
            ),
            (
                "status".into(),
                Json::String(format!("0x{:02X}", dtc.status)),
            ),
            (
                "response_id".into(),
                Json::String(dtc.response_id.clone()),
            ),
            ("matched_request".into(), Json::Bool(dtc.matched_request)),
            ("sqlite_known".into(), Json::Bool(dtc.db.known)),
            ("sqlite_name".into(), opt_json(&dtc.db.name)),
            ("source_path".into(), Json::String(source_path.clone())),
            ("session_sha256".into(), Json::String(session_sha256.clone())),
            ("vin".into(), Json::String(vin.clone())),
            ("verified_at".into(), Json::String(verified_at.clone())),
            ("mode".into(), Json::String("real".into())),
            ("iface".into(), opt_str_json(iface.as_deref())),
            ("os".into(), opt_str_json(os.as_deref())),
            ("adapter".into(), opt_str_json(adapter.as_deref())),
            ("ecu_part_number".into(), opt_str_json(ecu_part_number)),
            ("vehicle_verified".into(), Json::Bool(true)),
        ]);
        records.insert(
            ("dtc".to_string(), identifier.clone()),
            PromotedOverlayRecord {
                kind: "dtc".to_string(),
                identifier,
                brand: brand.clone(),
                data_hex: format!("{:02X}", dtc.status),
                evidence_json: crate::json::stringify(&evidence),
            },
        );
    }

    if records.is_empty() {
        return reject(
            report,
            "no positive 0x62 DID or 0x59/0x58 DTC responses found; nothing to promote".into(),
        );
    }
    let did_records = records.values().filter(|r| r.kind == "did").count();
    let dtc_records = records.values().filter(|r| r.kind == "dtc").count();
    let ordered: Vec<PromotedOverlayRecord> = records.into_values().collect();
    write_verified_overlay(
        overlay_path,
        &source_path,
        &session_sha256,
        &vin,
        &verified_at,
        iface.as_deref(),
        os.as_deref(),
        adapter.as_deref(),
        &ordered,
    )?;
    report.promoted = true;
    report.vehicle_verified = true;
    report.reason = None;
    report.records_promoted = ordered.len();
    report.did_records = did_records;
    report.dtc_records = dtc_records;
    Ok(report)
}

// ---------------------------------------------------------------------------
// Triggered ring-buffer "flight recorder" (read-only live sampling)
// ---------------------------------------------------------------------------

/// Default number of pre-trigger samples kept in the flight-recorder ring.
pub const DEFAULT_FLIGHT_PRE: usize = 30;
/// Default number of post-trigger samples collected after the trigger.
pub const DEFAULT_FLIGHT_POST: usize = 30;
/// Default delay between flight-recorder samples in milliseconds.
pub const DEFAULT_FLIGHT_INTERVAL_MS: u64 = 200;
/// Default wall-clock timeout for one flight-recorder capture in milliseconds.
pub const DEFAULT_FLIGHT_TIMEOUT_MS: u64 = 60_000;
/// Upper bound for configurable pre/post window sizes.
pub const MAX_FLIGHT_WINDOW: usize = 1_000_000;
/// Upper bound for the pre-trigger sample safety cap.
pub const MAX_FLIGHT_SAMPLES: usize = 10_000_000;
/// Upper bound for the sampling interval in milliseconds (one hour).
pub const MAX_FLIGHT_INTERVAL_MS: u64 = 3_600_000;
/// Upper bound for the wall-clock timeout in milliseconds (24 hours).
pub const MAX_FLIGHT_TIMEOUT_MS: u64 = 86_400_000;

/// Which trigger ends the pre-trigger ring-buffer phase.
#[derive(Clone, Debug, PartialEq)]
pub enum FlightTrigger {
    /// Poll ReadDTCInformation (`0x19 0x02`, read-only) and fire as soon as
    /// the ECU reports any stored DTC.
    Dtc,
    /// Fire when the numeric live value decoded for `did` is strictly greater
    /// than `threshold`. Non-catalog DIDs / failed reads never trigger.
    Gt { did: u16, threshold: f64 },
}

impl FlightTrigger {
    pub fn type_name(&self) -> &'static str {
        match self {
            FlightTrigger::Dtc => "dtc",
            FlightTrigger::Gt { .. } => "gt",
        }
    }

    pub fn to_json(&self) -> Json {
        match self {
            FlightTrigger::Dtc => Json::Object(vec![
                ("type".into(), Json::String("dtc".into())),
                ("service".into(), Json::String("0x19 0x02".into())),
            ]),
            FlightTrigger::Gt { did, threshold } => Json::Object(vec![
                ("type".into(), Json::String("gt".into())),
                ("did".into(), Json::String(format!("0x{did:04X}"))),
                ("threshold".into(), Json::Number(*threshold)),
            ]),
        }
    }
}

/// Phase of a captured sample relative to the trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightPhase {
    Pre,
    Trigger,
    Post,
}

impl FlightPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            FlightPhase::Pre => "pre",
            FlightPhase::Trigger => "trigger",
            FlightPhase::Post => "post",
        }
    }
}

/// One decoded reading for a requested DID inside a flight-recorder sample.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightReading {
    pub did: u16,
    pub name: String,
    /// Decoded physical value from [`crate::signals::SIGNAL_CATALOG`]. `None`
    /// for raw-hex fallback DIDs or failed reads.
    pub value: Option<f64>,
    pub unit: String,
    /// Raw DID record bytes as uppercase hex (empty when the read failed).
    pub raw: String,
    pub raw_value: Option<i64>,
    pub error: Option<String>,
}

impl FlightReading {
    pub fn to_json(&self) -> Json {
        let mut fields: Vec<(String, Json)> = vec![
            ("did".into(), Json::String(format!("0x{:04X}", self.did))),
            ("name".into(), Json::String(self.name.clone())),
            (
                "value".into(),
                self.value
                    .filter(|v| v.is_finite())
                    .map(Json::Number)
                    .unwrap_or(Json::Null),
            ),
            ("unit".into(), Json::String(self.unit.clone())),
            ("raw".into(), Json::String(self.raw.clone())),
            (
                "raw_value".into(),
                self.raw_value
                    .map(|v| Json::Number(v as f64))
                    .unwrap_or(Json::Null),
            ),
        ];
        if let Some(error) = &self.error {
            fields.push(("error".into(), Json::String(error.clone())));
        }
        Json::Object(fields)
    }
}

/// One captured flight-recorder sample (all requested DIDs at one instant).
#[derive(Clone, Debug, PartialEq)]
pub struct FlightSample {
    /// Unix epoch timestamp in milliseconds.
    pub t_ms: u64,
    pub phase: FlightPhase,
    pub triggered: bool,
    pub readings: Vec<FlightReading>,
    /// DTC codes polled via `0x19 0x02` when the trigger is
    /// [`FlightTrigger::Dtc`] (empty otherwise or on poll failure).
    pub dtcs: Vec<String>,
    /// DTC poll error, when the `0x19 0x02` read failed but DID reads worked.
    pub dtc_error: Option<String>,
}

/// Result of reading all requested DIDs (and DTCs for a DTC trigger) once.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightObservation {
    pub readings: Vec<FlightReading>,
    pub dtcs: Vec<String>,
    pub dtc_error: Option<String>,
}

/// Ring buffer retaining the latest `pre` samples before a trigger and then
/// collecting `post` samples after the trigger (the trigger sample itself is
/// preserved with phase [`FlightPhase::Trigger`]).
#[derive(Clone, Debug)]
pub struct FlightBuffer {
    pre_capacity: usize,
    post_capacity: usize,
    pre: VecDeque<FlightSample>,
    trigger_sample: Option<FlightSample>,
    post: Vec<FlightSample>,
}

impl FlightBuffer {
    pub fn new(pre_capacity: usize, post_capacity: usize) -> Self {
        FlightBuffer {
            pre_capacity,
            post_capacity,
            pre: VecDeque::new(),
            trigger_sample: None,
            post: Vec::new(),
        }
    }

    pub fn pre_capacity(&self) -> usize {
        self.pre_capacity
    }

    pub fn post_capacity(&self) -> usize {
        self.post_capacity
    }

    pub fn is_triggered(&self) -> bool {
        self.trigger_sample.is_some()
    }

    /// True once the trigger happened and `post_capacity` post samples exist
    /// (also true immediately after a trigger with `post_capacity == 0`).
    pub fn is_complete(&self) -> bool {
        self.trigger_sample.is_some() && self.post.len() >= self.post_capacity
    }

    pub fn pre_len(&self) -> usize {
        self.pre.len()
    }

    pub fn trigger_len(&self) -> usize {
        usize::from(self.trigger_sample.is_some())
    }

    pub fn post_len(&self) -> usize {
        self.post.len()
    }

    pub fn total_len(&self) -> usize {
        self.pre.len() + self.trigger_len() + self.post.len()
    }

    /// Push one sample, assigning its phase/triggered flag from the buffer
    /// state and `triggered_now`. Returns [`Self::is_complete`].
    ///
    /// Before the trigger the ring buffer keeps only the latest
    /// `pre_capacity` samples (evicting the oldest). The triggering sample is
    /// stored separately as the `trigger` phase, then up to `post_capacity`
    /// samples are retained as `post`.
    pub fn push(&mut self, mut sample: FlightSample, triggered_now: bool) -> bool {
        if self.trigger_sample.is_some() {
            if self.post.len() < self.post_capacity {
                sample.phase = FlightPhase::Post;
                sample.triggered = true;
                self.post.push(sample);
            }
        } else if triggered_now {
            sample.phase = FlightPhase::Trigger;
            sample.triggered = true;
            self.trigger_sample = Some(sample);
        } else {
            sample.phase = FlightPhase::Pre;
            sample.triggered = false;
            if self.pre_capacity > 0 {
                if self.pre.len() == self.pre_capacity {
                    self.pre.pop_front();
                }
                self.pre.push_back(sample);
            }
        }
        self.is_complete()
    }

    /// Ordered snapshot: retained `pre` samples, trigger sample (if any), and
    /// collected `post` samples.
    pub fn samples(&self) -> Vec<FlightSample> {
        let mut out = Vec::with_capacity(self.total_len());
        out.extend(self.pre.iter().cloned());
        if let Some(sample) = &self.trigger_sample {
            out.push(sample.clone());
        }
        out.extend(self.post.iter().cloned());
        out
    }

    pub fn into_samples(self) -> Vec<FlightSample> {
        let mut out = Vec::with_capacity(self.total_len());
        out.extend(self.pre);
        if let Some(sample) = self.trigger_sample {
            out.push(sample);
        }
        out.extend(self.post);
        out
    }
}

/// Flight-recorder capture configuration and safety bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightConfig {
    pub brand: String,
    pub dids: Vec<u16>,
    pub trigger: FlightTrigger,
    pub pre: usize,
    pub post: usize,
    pub interval_ms: u64,
    /// Safety cap for samples taken before the trigger fires. `0` selects the
    /// default `pre + post + 1`, so an untriggered capture always terminates.
    pub max_samples: usize,
    /// Wall-clock timeout in milliseconds (`0` disables the time bound; the
    /// sample cap still terminates the loop).
    pub timeout_ms: u64,
}

impl FlightConfig {
    pub fn new(brand: impl Into<String>, dids: Vec<u16>, trigger: FlightTrigger) -> Self {
        FlightConfig {
            brand: brand.into(),
            dids,
            trigger,
            pre: DEFAULT_FLIGHT_PRE,
            post: DEFAULT_FLIGHT_POST,
            interval_ms: DEFAULT_FLIGHT_INTERVAL_MS,
            max_samples: 0,
            timeout_ms: DEFAULT_FLIGHT_TIMEOUT_MS,
        }
    }

    /// Effective pre-trigger sample cap (`max_samples`, or `pre + post + 1`).
    pub fn effective_max_samples(&self) -> usize {
        if self.max_samples == 0 {
            self.pre
                .saturating_add(self.post)
                .saturating_add(1)
        } else {
            self.max_samples
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.dids.is_empty() {
            return Err(Error::Protocol(
                "flight recorder needs at least one DID".into(),
            ));
        }
        if self.pre > MAX_FLIGHT_WINDOW || self.post > MAX_FLIGHT_WINDOW {
            return Err(Error::Protocol(format!(
                "flight recorder pre/post must be <= {MAX_FLIGHT_WINDOW}"
            )));
        }
        if self.max_samples > MAX_FLIGHT_SAMPLES {
            return Err(Error::Protocol(format!(
                "flight recorder max_samples must be <= {MAX_FLIGHT_SAMPLES}"
            )));
        }
        if self.interval_ms > MAX_FLIGHT_INTERVAL_MS {
            return Err(Error::Protocol(format!(
                "flight recorder interval_ms must be <= {MAX_FLIGHT_INTERVAL_MS}"
            )));
        }
        if self.timeout_ms > MAX_FLIGHT_TIMEOUT_MS {
            return Err(Error::Protocol(format!(
                "flight recorder timeout_ms must be <= {MAX_FLIGHT_TIMEOUT_MS}"
            )));
        }
        if let FlightTrigger::Gt { threshold, .. } = &self.trigger {
            if !threshold.is_finite() {
                return Err(Error::Protocol(
                    "flight recorder --trigger-gt threshold must be finite".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Why the flight-recorder capture loop stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightStopReason {
    Triggered,
    MaxSamples,
    Timeout,
}

impl FlightStopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            FlightStopReason::Triggered => "triggered",
            FlightStopReason::MaxSamples => "max_samples",
            FlightStopReason::Timeout => "timeout",
        }
    }
}

/// Complete captured window returned by the recorder.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightCapture {
    /// Ordered retained samples: `pre`..., `trigger` (if fired), `post`...
    pub samples: Vec<FlightSample>,
    pub triggered: bool,
    pub pre_samples: usize,
    pub trigger_samples: usize,
    pub post_samples: usize,
    pub total_samples: usize,
    /// How many sampling iterations actually ran (including evicted pre ones).
    pub samples_taken: usize,
    pub elapsed_ms: u64,
    pub stop_reason: FlightStopReason,
}

/// Paths of the files written for a flight-recorder capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlightFiles {
    pub csv: PathBuf,
    pub jsonl: PathBuf,
    pub meta: PathBuf,
}

/// Capture result plus the persisted file paths.
#[derive(Clone, Debug, PartialEq)]
pub struct FlightRun {
    pub capture: FlightCapture,
    pub files: FlightFiles,
}

/// Decode one DID record into a flight reading using the live-data signal
/// catalog, falling back to raw hex for DIDs without a catalog definition.
pub fn decode_flight_reading(did: u16, data: &[u8]) -> FlightReading {
    let raw = hex_compact(data);
    match crate::signals::by_did(did) {
        Some(def) => match crate::signals::decode_signal(def, data) {
            Ok(reading) => FlightReading {
                did,
                name: def.name.to_string(),
                value: Some(reading.value),
                unit: def.unit.to_string(),
                raw,
                raw_value: Some(reading.raw_value),
                error: None,
            },
            Err(err) => FlightReading {
                did,
                name: def.name.to_string(),
                value: None,
                unit: def.unit.to_string(),
                raw,
                raw_value: None,
                error: Some(err.to_string()),
            },
        },
        None => FlightReading {
            did,
            name: format!("DID 0x{did:04X}"),
            value: None,
            unit: String::new(),
            raw,
            raw_value: None,
            error: None,
        },
    }
}

/// Pure `--trigger-gt` evaluation: true when a reading for `did` has a finite
/// decoded numeric value strictly greater than `threshold`.
pub fn evaluate_trigger_gt(readings: &[FlightReading], did: u16, threshold: f64) -> bool {
    if !threshold.is_finite() {
        return false;
    }
    readings.iter().any(|reading| {
        reading.did == did
            && reading
                .value
                .is_some_and(|value| value.is_finite() && value > threshold)
    })
}

/// Pure `--trigger-dtc` evaluation: true as soon as any DTC is present.
pub fn evaluate_trigger_dtc(dtcs: &[String]) -> bool {
    !dtcs.is_empty()
}

/// Pure trigger dispatch used by the capture loop and unit tests.
pub fn evaluate_flight_trigger(
    trigger: &FlightTrigger,
    readings: &[FlightReading],
    dtcs: &[String],
) -> bool {
    match trigger {
        FlightTrigger::Dtc => evaluate_trigger_dtc(dtcs),
        FlightTrigger::Gt { did, threshold } => {
            evaluate_trigger_gt(readings, *did, *threshold)
        }
    }
}

/// Read one flight observation (all DIDs read-only via `0x22`, plus
/// ReadDTCInformation `0x19 0x02` when the trigger is [`FlightTrigger::Dtc`]).
///
/// Individual DID failures are recorded on the reading so other DIDs and the
/// window still work; if every DID read fails (or safety mode blocks a
/// service) the error is returned and the capture fails closed.
pub fn read_flight_observation<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    dids: &[u16],
    trigger: &FlightTrigger,
) -> Result<FlightObservation> {
    if dids.is_empty() {
        return Err(Error::Protocol(
            "flight recorder needs at least one DID".into(),
        ));
    }
    let mut readings = Vec::with_capacity(dids.len());
    let mut failed = 0usize;
    let mut last_error: Option<Error> = None;
    for &did in dids {
        match client.read_did(request_id, did) {
            Ok(data) => readings.push(decode_flight_reading(did, &data)),
            Err(err @ Error::Blocked(_)) => return Err(err),
            Err(err) => {
                failed += 1;
                let (name, unit) = crate::signals::by_did(did)
                    .map(|def| (def.name.to_string(), def.unit.to_string()))
                    .unwrap_or_else(|| (format!("DID 0x{did:04X}"), String::new()));
                readings.push(FlightReading {
                    did,
                    name,
                    value: None,
                    unit,
                    raw: String::new(),
                    raw_value: None,
                    error: Some(err.to_string()),
                });
                last_error = Some(err);
            }
        }
    }
    if failed == dids.len() {
        return Err(last_error.unwrap_or_else(|| {
            Error::Protocol("all flight-recorder DID reads failed".into())
        }));
    }
    let mut dtcs = Vec::new();
    let mut dtc_error = None;
    if matches!(trigger, FlightTrigger::Dtc) {
        match client.read_dtc_records(request_id) {
            Ok(records) => dtcs = records.into_iter().map(|record| record.code).collect(),
            Err(err @ Error::Blocked(_)) => return Err(err),
            Err(err) => dtc_error = Some(err.to_string()),
        }
    }
    Ok(FlightObservation {
        readings,
        dtcs,
        dtc_error,
    })
}

/// Run the bounded read-only flight-recorder capture loop against an already
/// configured [`UdsClient`] (so the caller controls safety mode, CAN FD
/// framing, response-id overrides, etc.).
///
/// The loop stops when the trigger fires and `post` samples are collected,
/// or when `effective_max_samples()` samples were taken without a trigger
/// (`triggered == false`, latest `pre` samples returned), or at the
/// wall-clock timeout. It never sends anything except read-class `0x22`
/// reads and `0x19 0x02` DTC polls.
pub fn record_flight_window<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    config: &FlightConfig,
) -> Result<FlightCapture> {
    config.validate()?;
    let max_samples = config.effective_max_samples();
    let started = Instant::now();
    let mut buffer = FlightBuffer::new(config.pre, config.post);
    let mut samples_taken = 0usize;
    let stop_reason;
    loop {
        if config.timeout_ms > 0
            && started.elapsed().as_millis() as u64 >= config.timeout_ms
        {
            stop_reason = FlightStopReason::Timeout;
            break;
        }
        if samples_taken > 0 && config.interval_ms > 0 {
            let mut delay = Duration::from_millis(config.interval_ms);
            if config.timeout_ms > 0 {
                let elapsed = started.elapsed().as_millis() as u64;
                let remaining = config.timeout_ms.saturating_sub(elapsed);
                if remaining == 0 {
                    stop_reason = FlightStopReason::Timeout;
                    break;
                }
                let remaining_delay = Duration::from_millis(remaining);
                if delay > remaining_delay {
                    delay = remaining_delay;
                }
            }
            std::thread::sleep(delay);
            if config.timeout_ms > 0
                && started.elapsed().as_millis() as u64 >= config.timeout_ms
            {
                stop_reason = FlightStopReason::Timeout;
                break;
            }
        }
        let observation =
            read_flight_observation(client, request_id, &config.dids, &config.trigger)?;
        let triggered_now = evaluate_flight_trigger(
            &config.trigger,
            &observation.readings,
            &observation.dtcs,
        );
        let sample = FlightSample {
            t_ms: now_parts().2,
            phase: FlightPhase::Pre,
            triggered: false,
            readings: observation.readings,
            dtcs: observation.dtcs,
            dtc_error: observation.dtc_error,
        };
        samples_taken += 1;
        let complete = buffer.push(sample, triggered_now);
        if buffer.is_triggered() && complete {
            stop_reason = FlightStopReason::Triggered;
            break;
        }
        if !buffer.is_triggered() && samples_taken >= max_samples {
            stop_reason = FlightStopReason::MaxSamples;
            break;
        }
    }
    let triggered = buffer.is_triggered();
    let pre_samples = buffer.pre_len();
    let trigger_samples = buffer.trigger_len();
    let post_samples = buffer.post_len();
    let samples = buffer.into_samples();
    let total_samples = samples.len();
    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(FlightCapture {
        samples,
        triggered,
        pre_samples,
        trigger_samples,
        post_samples,
        total_samples,
        samples_taken,
        elapsed_ms,
        stop_reason,
    })
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        let mut out = String::with_capacity(field.len() + 2);
        out.push('"');
        for ch in field.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
        out
    } else {
        field.to_string()
    }
}

fn fmt_csv_value(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v}"),
        _ => String::new(),
    }
}

/// Render captured samples as CSV: `t_ms,phase,triggered,dtcs` followed by
/// `<DID>_value,<DID>_unit,<DID>_raw` columns for each requested DID.
pub fn flight_csv_string(config: &FlightConfig, capture: &FlightCapture) -> String {
    let mut header: Vec<String> = vec![
        "t_ms".into(),
        "phase".into(),
        "triggered".into(),
        "dtcs".into(),
    ];
    for did in &config.dids {
        header.push(format!("0x{did:04X}_value"));
        header.push(format!("0x{did:04X}_unit"));
        header.push(format!("0x{did:04X}_raw"));
    }
    let mut out = header.join(",");
    out.push('\n');
    for sample in &capture.samples {
        let mut row: Vec<String> = vec![
            sample.t_ms.to_string(),
            sample.phase.as_str().to_string(),
            sample.triggered.to_string(),
            csv_escape(&sample.dtcs.join(";")),
        ];
        for did in &config.dids {
            if let Some(reading) = sample.readings.iter().find(|r| r.did == *did) {
                row.push(fmt_csv_value(reading.value));
                row.push(csv_escape(&reading.unit));
                row.push(csv_escape(&reading.raw));
            } else {
                row.push(String::new());
                row.push(String::new());
                row.push(String::new());
            }
        }
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

/// One JSONL sample object (`t_ms`, `phase`, `brand`, `triggered`, `trigger`,
/// `readings[]`, `dtcs`, `vehicle_verified:false`, ...).
pub fn flight_sample_json(config: &FlightConfig, mode: &str, sample: &FlightSample) -> Json {
    let readings: Vec<Json> = sample.readings.iter().map(FlightReading::to_json).collect();
    let dtcs: Vec<Json> = sample
        .dtcs
        .iter()
        .map(|code| Json::String(code.clone()))
        .collect();
    let fields: Vec<(String, Json)> = vec![
        ("t_ms".into(), Json::Number(sample.t_ms as f64)),
        ("phase".into(), Json::String(sample.phase.as_str().into())),
        ("brand".into(), Json::String(config.brand.clone())),
        ("mode".into(), Json::String(mode.to_string())),
        ("triggered".into(), Json::Bool(sample.triggered)),
        ("trigger".into(), config.trigger.to_json()),
        ("readings".into(), Json::Array(readings)),
        ("dtcs".into(), Json::Array(dtcs)),
        (
            "dtc_error".into(),
            sample
                .dtc_error
                .as_ref()
                .map(|e| Json::String(e.clone()))
                .unwrap_or(Json::Null),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
    ];
    Json::Object(fields)
}

/// Render all captured samples as JSON Lines (one object per sample).
pub fn flight_jsonl_string(config: &FlightConfig, mode: &str, capture: &FlightCapture) -> String {
    let mut out = String::new();
    for sample in &capture.samples {
        out.push_str(&crate::json::stringify(&flight_sample_json(
            config, mode, sample,
        )));
        out.push('\n');
    }
    out
}

/// Short trigger/metadata sidecar object for one capture.
pub fn flight_meta_json(config: &FlightConfig, mode: &str, capture: &FlightCapture) -> Json {
    let dids: Vec<Json> = config
        .dids
        .iter()
        .map(|did| Json::String(format!("0x{did:04X}")))
        .collect();
    Json::Object(vec![
        ("command".into(), Json::String("flight-record".into())),
        ("brand".into(), Json::String(config.brand.clone())),
        ("mode".into(), Json::String(mode.to_string())),
        ("dids".into(), Json::Array(dids)),
        ("trigger".into(), config.trigger.to_json()),
        ("pre".into(), Json::Number(config.pre as f64)),
        ("post".into(), Json::Number(config.post as f64)),
        (
            "interval_ms".into(),
            Json::Number(config.interval_ms as f64),
        ),
        (
            "max_samples".into(),
            Json::Number(config.effective_max_samples() as f64),
        ),
        ("timeout_ms".into(), Json::Number(config.timeout_ms as f64)),
        ("triggered".into(), Json::Bool(capture.triggered)),
        (
            "stop_reason".into(),
            Json::String(capture.stop_reason.as_str().into()),
        ),
        (
            "counts".into(),
            Json::Object(vec![
                ("pre".into(), Json::Number(capture.pre_samples as f64)),
                (
                    "trigger".into(),
                    Json::Number(capture.trigger_samples as f64),
                ),
                ("post".into(), Json::Number(capture.post_samples as f64)),
                ("total".into(), Json::Number(capture.total_samples as f64)),
                (
                    "taken".into(),
                    Json::Number(capture.samples_taken as f64),
                ),
            ]),
        ),
        (
            "elapsed_ms".into(),
            Json::Number(capture.elapsed_ms as f64),
        ),
        ("read_only".into(), Json::Bool(true)),
        ("vehicle_verified".into(), Json::Bool(false)),
    ])
}

fn write_private_new_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|e| Error::Io(format!("create flight recorder file {}: {e}", path.display())))?;
    set_private_file_permissions(path)?;
    file.write_all(bytes)
        .map_err(|e| Error::Io(format!("write flight recorder file {}: {e}", path.display())))?;
    file.flush()
        .map_err(|e| Error::Io(format!("flush flight recorder file {}: {e}", path.display())))?;
    // Dropping `file` closes it cleanly after the flush above.
    Ok(())
}

/// Persist a captured window as `<stem>.csv`, `<stem>.jsonl` and a short
/// `<stem>.meta.json` sidecar under `dir`, using private `0600` files (and a
/// `0700` directory when created) on Unix. The file stem intentionally has no
/// underscore so `list_sessions` never mistakes flight files for raw session
/// frame logs.
pub fn write_flight_files(
    dir: &Path,
    config: &FlightConfig,
    mode: &str,
    capture: &FlightCapture,
) -> Result<FlightFiles> {
    config.validate()?;
    create_private_session_dir(dir)?;
    let (date, millis) = utc_date_and_millis();
    let brand_token: String = config
        .brand
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let brand_token = if brand_token.is_empty() {
        "unknown".to_string()
    } else {
        brand_token
    };
    let base = format!("flight-{date}-{brand_token}-{millis}");
    let mut suffix = 0u32;
    let (csv, jsonl, meta) = loop {
        let stem = if suffix == 0 {
            base.clone()
        } else {
            format!("{base}-{suffix}")
        };
        let csv = dir.join(format!("{stem}.csv"));
        let jsonl = dir.join(format!("{stem}.jsonl"));
        let meta = dir.join(format!("{stem}.meta.json"));
        if !csv.exists() && !jsonl.exists() && !meta.exists() {
            break (csv, jsonl, meta);
        }
        suffix += 1;
    };
    let csv_text = flight_csv_string(config, capture);
    let jsonl_text = flight_jsonl_string(config, mode, capture);
    let mut meta_text = crate::json::stringify(&flight_meta_json(config, mode, capture));
    meta_text.push('\n');
    write_private_new_file(&csv, csv_text.as_bytes())?;
    write_private_new_file(&jsonl, jsonl_text.as_bytes())?;
    write_private_new_file(&meta, meta_text.as_bytes())?;
    Ok(FlightFiles { csv, jsonl, meta })
}

/// Record a bounded flight-recorder window and persist CSV + JSONL (+ meta)
/// under `dir`. Read-only on the vehicle: only `0x22` DID reads and, for a
/// DTC trigger, `0x19 0x02` DTC polls are sent; every output keeps
/// `vehicle_verified:false`.
pub fn run_flight_recorder<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    dir: &Path,
    config: &FlightConfig,
    mode: &str,
) -> Result<FlightRun> {
    let capture = record_flight_window(client, request_id, config)?;
    let files = write_flight_files(dir, config, mode, &capture)?;
    Ok(FlightRun { capture, files })
}

/// Resolve and analyze a session file or directory for `capture-summary`.
/// Supports `.jsonl`, `.candump`, `manifest.json` and directories of session
/// logs. Read-only: never writes to the session or any database.
pub fn capture_summary_path(path: &Path) -> Result<crate::sniff_learn::PassiveAnalysis> {
    use crate::sniff_learn::{analyze_frames, read_replay_file, PassiveAnalysis};
    if path.is_file() {
        let manifest_frames = if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "manifest.json" || n.ends_with(".manifest.json"))
        {
            resolve_manifest_frames(path)?
        } else {
            None
        };
        let target = manifest_frames.unwrap_or_else(|| path.to_path_buf());
        let frames = read_replay_file(&target)?;
        return Ok(analyze_frames(&frames));
    }
    if !path.is_dir() {
        return Err(Error::Io(format!(
            "session path not found: {}",
            path.display()
        )));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| Error::Io(format!("read session dir {}: {e}", path.display())))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    let mut top_jsonl: HashMap<String, PathBuf> = HashMap::new();
    let mut top_candump: HashMap<String, PathBuf> = HashMap::new();
    for entry in entries {
        let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_temp_session_name(name) {
            continue;
        }
        if entry.is_file() {
            match entry.extension().and_then(|e| e.to_str()) {
                Some("jsonl") => {
                    if let Some(stem) = entry.file_stem().and_then(|s| s.to_str()) {
                        top_jsonl.insert(stem.to_string(), entry.clone());
                    }
                }
                Some("candump") => {
                    if let Some(stem) = entry.file_stem().and_then(|s| s.to_str()) {
                        top_candump.insert(stem.to_string(), entry.clone());
                    }
                }
                _ => {}
            }
        } else if entry.is_dir() {
            let manifest = entry.join("manifest.json");
            if manifest.is_file() {
                if let Ok(Some(frames)) = resolve_manifest_frames(&manifest) {
                    files.push(frames);
                }
            } else {
                let jsonl = entry.join("frames.jsonl");
                let candump = entry.join("raw.candump");
                if jsonl.is_file() {
                    files.push(jsonl);
                } else if candump.is_file() {
                    files.push(candump);
                }
            }
        }
    }
    let mut stems: BTreeSet<String> = BTreeSet::new();
    stems.extend(top_jsonl.keys().cloned());
    stems.extend(top_candump.keys().cloned());
    for stem in stems {
        if let Some(jsonl) = top_jsonl.get(&stem) {
            files.push(jsonl.clone());
        } else if let Some(candump) = top_candump.get(&stem) {
            files.push(candump.clone());
        }
    }
    let mut merged = PassiveAnalysis::default();
    for file in files {
        let frames = read_replay_file(&file)?;
        merged.merge(analyze_frames(&frames));
    }
    Ok(merged)
}

fn resolve_manifest_frames(manifest_path: &Path) -> Result<Option<PathBuf>> {
    let text = fs::read_to_string(manifest_path).map_err(|e| {
        Error::Io(format!(
            "read session manifest {}: {e}",
            manifest_path.display()
        ))
    })?;
    let value = crate::json::parse(&text).map_err(|e| {
        Error::Protocol(format!(
            "invalid session manifest {}: {e}",
            manifest_path.display()
        ))
    })?;
    let parent = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    for key in ["frames_jsonl", "session_file", "frames_file", "jsonl"] {
        if let Some(name) = value.get(key).and_then(|v| v.as_str()) {
            let candidate = parent.join(name);
            if candidate.is_file() {
                return Ok(Some(candidate));
            }
        }
    }
    for key in ["raw_candump", "candump"] {
        if let Some(name) = value.get(key).and_then(|v| v.as_str()) {
            let candidate = parent.join(name);
            if candidate.is_file() {
                return Ok(Some(candidate));
            }
        }
    }
    let candidate = parent.join("frames.jsonl");
    if candidate.is_file() {
        return Ok(Some(candidate));
    }
    Ok(None)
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
    fn frame(ts_ms: u64, dir: &str, id: &str, data: &str) -> SessionFrame {
        SessionFrame {
            ts_ms,
            dir: dir.into(),
            id: id.into(),
            extended: id.trim_start_matches("0x").len() > 3,
            data: data.into(),
        }
    }

    fn temp_verify_db(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "openlaunch-verify-session-{tag}-{}-{}.sqlite",
            std::process::id(),
            now_parts().2
        ));
        let _ = fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE dids_pids (
                kind TEXT NOT NULL, identifier TEXT NOT NULL, name TEXT,
                brand TEXT, source TEXT NOT NULL
             );
             CREATE TABLE dtcs (
                code TEXT NOT NULL, brand TEXT, title TEXT, source TEXT NOT NULL
             );
             INSERT INTO dids_pids VALUES ('obd_pid','F190','Vehicle Identification Number','generic','fixture/dids.json');
             INSERT INTO dids_pids VALUES ('obd_pid','010C','Engine speed','renault','fixture/dids.json');
             INSERT INTO dtcs VALUES ('P0100','renault','Mass air flow sensor A','fixture/dtcs.json');
             INSERT INTO dtcs VALUES ('P123456','generic','UDS DTC with failure type','fixture/uds_dtcs.json');",
        )
        .unwrap();
        path
    }

    #[test]
    fn analyzer_reassembles_isotp_single_multi_and_29bit_flows() {
        let frames = vec![
            // 11-bit single-frame request + multi-frame DID response (0x7E0/0x7E8).
            frame(1, "tx", "0x7E0", "03 22 F1 90"),
            frame(2, "rx", "0x7E8", "10 0B 62 F1 90 56 46 31"),
            frame(3, "rx", "0x7E8", "21 32 33 34 35 36"),
            // 29-bit ISO-TP normal fixed addressing pair.
            frame(4, "tx", "0x18DA10F1", "03 22 12 34"),
            frame(5, "rx", "0x18DAF110", "06 62 12 34 01 02 03"),
            // Harmless TesterPresent request + positive response.
            frame(6, "tx", "0x7E0", "02 3E 00"),
            frame(7, "rx", "0x7E8", "02 7E 00"),
        ];
        let report = analyze_session_frames(&frames, None);
        assert_eq!(report.frames, 7);
        assert_eq!(report.tx_frames, 3);
        assert_eq!(report.rx_frames, 4);
        assert_eq!(report.malformed_frames, 0);
        assert_eq!(report.did_requests, 2);
        assert_eq!(report.positive_dids.len(), 2);
        assert_eq!(report.positive_dids[0].id, "F190");
        assert_eq!(report.positive_dids[0].data_hex, "5646313233343536");
        assert_eq!(report.positive_dids[0].request_id.as_deref(), Some("0x7E0"));
        assert_eq!(report.positive_dids[0].response_id, "0x7E8");
        assert!(report.positive_dids[0].matched_request);
        assert_eq!(report.positive_dids[1].id, "1234");
        assert_eq!(report.positive_dids[1].data_hex, "010203");
        assert_eq!(report.positive_dids[1].request_id.as_deref(), Some("0x18DA10F1"));
        assert_eq!(report.positive_dids[1].response_id, "0x18DAF110");
        assert_eq!(report.harmless_requests, 1);
        assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
        assert_eq!(report.nrc.len(), 0);
        assert_eq!(report.positive_dtcs.len(), 0);
    }

    #[test]
    fn analyzer_matches_positive_did_and_unknown_did_against_sqlite() {
        let db_path = temp_verify_db("did");
        let frames = vec![
            frame(1, "tx", "0x7E0", "03 22 F1 90"),
            frame(2, "rx", "0x7E8", "06 62 F1 90 41 42 43"),
            frame(3, "tx", "0x7E0", "03 22 99 99"),
            frame(4, "rx", "0x7E8", "05 62 99 99 01 02"),
        ];
        let report = verify_session_file_for_frames(&frames, Some(&db_path));
        assert!(report.sqlite_available, "{:?}", report.sqlite_error);
        assert_eq!(report.positive_dids.len(), 2);
        let known = &report.positive_dids[0];
        assert_eq!(known.id, "F190");
        assert_eq!(known.data_hex, "414243");
        assert!(known.db.known);
        assert_eq!(known.db.rows, 1);
        assert_eq!(known.db.name.as_deref(), Some("Vehicle Identification Number"));
        assert_eq!(known.db.source.as_deref(), Some("fixture/dids.json"));
        let unknown = &report.positive_dids[1];
        assert_eq!(unknown.id, "9999");
        assert!(!unknown.db.known);
        assert_eq!(unknown.db.rows, 0);
        let json_text = crate::json::stringify(&report.to_json());
        assert!(json_text.contains("\"sqlite_known\":true"), "{json_text}");
        assert!(json_text.contains("\"sqlite_known\":false"), "{json_text}");
        assert!(json_text.contains("\"read_only\":true"), "{json_text}");
        assert!(json_text.contains("\"vehicle_verified\":false"), "{json_text}");
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn analyzer_parses_0x59_and_kwp_0x58_positive_dtcs_with_sqlite() {
        let db_path = temp_verify_db("dtc");
        let frames = vec![
            // UDS 19 02 FF -> 59 02 FB + 4-byte record [01 00 00 24] = P0100 FT 00 status 0x24.
            frame(1, "tx", "0x7E0", "03 19 02 FF"),
            frame(2, "rx", "0x7E8", "07 59 02 FB 01 00 00 24"),
            // UDS record matching the 7-char full code P123456.
            frame(3, "tx", "0x7E0", "03 19 02 FF"),
            frame(4, "rx", "0x7E8", "07 59 02 FB 12 34 56 20"),
            // KWP 18 02 -> 58 01 [01 00][24] = 2-byte DTC P0100 status 0x24.
            frame(5, "tx", "0x7E0", "02 18 02"),
            frame(6, "rx", "0x7E8", "05 58 01 01 00 24"),
        ];
        let report = verify_session_file_for_frames(&frames, Some(&db_path));
        assert_eq!(report.dtc_requests, 3);
        assert_eq!(report.positive_dtcs.len(), 3);
        let uds0 = &report.positive_dtcs[0];
        assert_eq!(uds0.code, "P0100");
        assert_eq!(uds0.full_code, "P010000");
        assert_eq!(uds0.failure_type, Some(0x00));
        assert_eq!(uds0.status, 0x24);
        assert!(uds0.matched_request);
        assert!(uds0.db.known);
        assert_eq!(uds0.db.rows, 1);
        assert_eq!(uds0.db.source.as_deref(), Some("fixture/dtcs.json"));
        let uds1 = &report.positive_dtcs[1];
        assert_eq!(uds1.code, "P1234");
        assert_eq!(uds1.full_code, "P123456");
        assert_eq!(uds1.failure_type, Some(0x56));
        assert_eq!(uds1.status, 0x20);
        assert!(uds1.db.known);
        assert_eq!(uds1.db.rows, 1);
        assert_eq!(uds1.db.source.as_deref(), Some("fixture/uds_dtcs.json"));
        let kwp = &report.positive_dtcs[2];
        assert_eq!(kwp.code, "P0100");
        assert_eq!(kwp.full_code, "P0100");
        assert_eq!(kwp.failure_type, None);
        assert_eq!(kwp.status, 0x24);
        assert!(kwp.db.known);
        assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn analyzer_reports_nrc_with_service_code_did_and_sqlite_context() {
        let db_path = temp_verify_db("nrc");
        let frames = vec![
            frame(1, "tx", "0x7E0", "03 22 F1 90"),
            frame(2, "rx", "0x7E8", "03 7F 22 31"),
        ];
        let report = verify_session_file_for_frames(&frames, Some(&db_path));
        assert_eq!(report.did_requests, 1);
        assert_eq!(report.nrc.len(), 1);
        let nrc = &report.nrc[0];
        assert_eq!(nrc.service, 0x22);
        assert_eq!(nrc.code, 0x31);
        assert_eq!(nrc.did.as_deref(), Some("F190"));
        assert_eq!(nrc.request_id.as_deref(), Some("0x7E0"));
        assert_eq!(nrc.response_id, "0x7E8");
        assert!(nrc.matched_request);
        let db = nrc.db.as_ref().expect("did sqlite context");
        assert!(db.known);
        assert_eq!(db.rows, 1);
        assert_eq!(db.name.as_deref(), Some("Vehicle Identification Number"));
        let json_text = crate::json::stringify(&report.to_json());
        assert!(json_text.contains("\"nrc\":\"0x31\""), "{json_text}");
        assert!(json_text.contains("\"nrc_name\":\"requestOutOfRange\""), "{json_text}");
        assert!(json_text.contains("\"did_sqlite_known\":true"), "{json_text}");
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn analyzer_handles_malformed_and_unknown_frames_without_failing() {
        let frames = vec![
            frame(1, "tx", "0x7E0", "07 22 F1 90"), // malformed hex? actually valid SF len7 truncated
            frame(2, "tx", "0x7E0", "ZZ"),
            frame(3, "tx", "not-a-can-id", "02 3E 00"),
            frame(4, "rx", "0x7E8", "21 00"), // orphan consecutive frame
            frame(5, "tx", "0x7E0", "10 0B 62 F1 90 56 46 31"),
            frame(6, "rx", "0x7E8", "22 32 33 34 35 36"), // wrong sequence (expected 21)
            frame(7, "rx", "0x7E8", "01 99"), // unknown service 0x99
        ];
        let report = analyze_session_frames(&frames, None);
        assert_eq!(report.frames, 7);
        assert!(report.malformed_frames >= 4, "{report:?}");
        assert!(!report.unknown.is_empty());
        assert!(report.positive_dids.is_empty());
        assert!(report.positive_dtcs.is_empty());
        let json_text = crate::json::stringify(&report.to_json());
        assert!(json_text.contains("\"unknown\""), "{json_text}");
        assert!(json_text.contains("\"malformed\""), "{json_text}");
    }

    fn verify_session_file_for_frames(
        frames: &[SessionFrame],
        db_path: Option<&Path>,
    ) -> SessionVerification {
        let mut analyzer = Analyzer::new();
        for frame in frames {
            analyzer.v.frames += 1;
            analyzer.push_frame(frame);
        }
        analyzer.finish(db_path)
    }

    fn flight_test_sample(t_ms: u64, rpm: f64, coolant: f64) -> FlightSample {
        FlightSample {
            t_ms,
            phase: FlightPhase::Pre,
            triggered: false,
            readings: vec![
                FlightReading {
                    did: 0x2001,
                    name: "Engine speed".into(),
                    value: Some(rpm),
                    unit: "rpm".into(),
                    raw: format!("{:04X}", (rpm * 4.0) as u32),
                    raw_value: Some((rpm * 4.0) as i64),
                    error: None,
                },
                FlightReading {
                    did: 0x2002,
                    name: "Engine coolant temperature".into(),
                    value: Some(coolant),
                    unit: "°C".into(),
                    raw: format!("{:02X}", (coolant + 40.0) as u8),
                    raw_value: Some((coolant + 40.0) as i64),
                    error: None,
                },
            ],
            dtcs: Vec::new(),
            dtc_error: None,
        }
    }

    #[test]
    fn flight_buffer_evicts_old_pre_and_orders_trigger_then_post() {
        let mut buffer = FlightBuffer::new(2, 2);
        assert!(!buffer.push(flight_test_sample(1, 780.0, 89.0), false));
        assert!(!buffer.push(flight_test_sample(2, 795.0, 90.0), false));
        // Ring capacity 2: the third pre sample evicts sample 1.
        assert!(!buffer.push(flight_test_sample(3, 810.0, 91.0), false));
        assert_eq!(buffer.pre_len(), 2);
        assert_eq!(buffer.pre_capacity(), 2);
        assert_eq!(
            buffer
                .samples()
                .iter()
                .map(|s| s.t_ms)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert!(buffer
            .samples()
            .iter()
            .all(|s| s.phase == FlightPhase::Pre && !s.triggered));

        // Trigger sample is preserved separately (not evicted from pre).
        assert!(!buffer.push(flight_test_sample(4, 900.0, 92.0), true));
        assert!(buffer.is_triggered());
        assert!(!buffer.is_complete());
        assert_eq!(buffer.trigger_len(), 1);

        // First post sample: still short of post_capacity.
        assert!(!buffer.push(flight_test_sample(5, 870.0, 93.0), false));
        assert_eq!(buffer.post_len(), 1);
        // Second post sample completes; triggered_now is ignored afterwards.
        assert!(buffer.push(flight_test_sample(6, 840.0, 94.0), true));
        assert!(buffer.is_complete());
        assert_eq!(buffer.total_len(), 5);

        let samples = buffer.into_samples();
        assert_eq!(
            samples.iter().map(|s| s.t_ms).collect::<Vec<_>>(),
            vec![2, 3, 4, 5, 6]
        );
        assert_eq!(
            samples.iter().map(|s| s.phase).collect::<Vec<_>>(),
            vec![
                FlightPhase::Pre,
                FlightPhase::Pre,
                FlightPhase::Trigger,
                FlightPhase::Post,
                FlightPhase::Post
            ]
        );
        assert_eq!(
            samples.iter().map(|s| s.triggered).collect::<Vec<_>>(),
            vec![false, false, true, true, true]
        );

        // Zero post window completes on the trigger sample itself; zero pre
        // capacity keeps no pre samples.
        let mut immediate = FlightBuffer::new(0, 0);
        assert!(immediate.push(flight_test_sample(7, 780.0, 89.0), true));
        assert_eq!(immediate.pre_len(), 0);
        assert_eq!(immediate.post_len(), 0);
        let one = immediate.into_samples();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].phase, FlightPhase::Trigger);
    }

    #[test]
    fn flight_trigger_gt_and_dtc_evaluation_is_pure() {
        let readings = vec![
            FlightReading {
                did: 0x2001,
                name: "Engine speed".into(),
                value: Some(800.0),
                unit: "rpm".into(),
                raw: "0C80".into(),
                raw_value: Some(3200),
                error: None,
            },
            FlightReading {
                did: 0x2002,
                name: "Engine coolant temperature".into(),
                value: Some(90.0),
                unit: "°C".into(),
                raw: "82".into(),
                raw_value: Some(130),
                error: None,
            },
            FlightReading {
                did: 0x2003,
                name: "NaN".into(),
                value: Some(f64::NAN),
                unit: "".into(),
                raw: "00".into(),
                raw_value: Some(0),
                error: None,
            },
        ];
        // Strictly greater than threshold.
        assert!(!evaluate_trigger_gt(&readings, 0x2001, 800.0));
        assert!(evaluate_trigger_gt(&readings, 0x2001, 799.99));
        assert!(evaluate_trigger_gt(&readings, 0x2002, 89.5));
        assert!(!evaluate_trigger_gt(&readings, 0x2002, 90.0));
        assert!(!evaluate_trigger_gt(&readings, 0x9999, 0.0));
        assert!(!evaluate_trigger_gt(&readings, 0x2003, -1.0));
        assert!(!evaluate_trigger_gt(&readings, 0x2001, f64::NAN));

        // Raw-hex fallback has no invented numeric value and never triggers.
        let fallback = decode_flight_reading(0x1234, &[0xDE, 0xAD]);
        assert_eq!(fallback.name, "DID 0x1234");
        assert_eq!(fallback.raw, "DEAD");
        assert!(fallback.value.is_none());
        assert!(fallback.raw_value.is_none());
        assert_eq!(fallback.unit, "");
        assert!(!evaluate_trigger_gt(&[fallback], 0x1234, -1_000_000.0));

        assert!(!evaluate_trigger_dtc(&[]));
        assert!(evaluate_trigger_dtc(&["P0301".to_string()]));
        assert!(evaluate_flight_trigger(
            &FlightTrigger::Dtc,
            &[],
            &["P0301".to_string()]
        ));
        assert!(!evaluate_flight_trigger(&FlightTrigger::Dtc, &readings, &[]));
        assert!(evaluate_flight_trigger(
            &FlightTrigger::Gt {
                did: 0x2001,
                threshold: 799.0,
            },
            &readings,
            &[]
        ));
        assert!(!evaluate_flight_trigger(
            &FlightTrigger::Gt {
                did: 0x2001,
                threshold: 800.0,
            },
            &readings,
            &["P0301".to_string()]
        ));
    }

    #[test]
    fn flight_decode_uses_signal_catalog_and_raw_fallback() {
        let rpm = decode_flight_reading(0x2001, &[0x0C, 0x30]);
        assert_eq!(rpm.did, 0x2001);
        assert_eq!(rpm.name, "Engine speed");
        assert_eq!(rpm.value, Some(780.0));
        assert_eq!(rpm.raw_value, Some(3120));
        assert_eq!(rpm.unit, "rpm");
        assert_eq!(rpm.raw, "0C30");
        assert!(rpm.error.is_none());

        let temp = decode_flight_reading(0x2002, &[0x81]);
        assert_eq!(temp.name, "Engine coolant temperature");
        assert_eq!(temp.value, Some(89.0));
        assert_eq!(temp.unit, "°C");

        // Too-short record for a catalog signal keeps raw hex and an error.
        let short = decode_flight_reading(0x2001, &[0x0C]);
        assert_eq!(short.raw, "0C");
        assert!(short.value.is_none());
        assert!(short.error.is_some());

        let raw = decode_flight_reading(0xABCD, &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(raw.name, "DID 0xABCD");
        assert_eq!(raw.raw, "DEADBEEF");
        assert!(raw.value.is_none());
        assert!(raw.raw_value.is_none());
    }

    #[test]
    fn flight_files_write_csv_jsonl_and_meta_with_private_permissions() {
        let dir = tmp_dir("flight-files");
        let config = FlightConfig {
            brand: "renault".into(),
            dids: vec![0x2001, 0x2002],
            trigger: FlightTrigger::Gt {
                did: 0x2001,
                threshold: 800.0,
            },
            pre: 2,
            post: 1,
            interval_ms: 0,
            max_samples: 10,
            timeout_ms: 5_000,
        };
        let capture = {
            let mut buffer = FlightBuffer::new(2, 1);
            buffer.push(flight_test_sample(1, 780.0, 89.0), false);
            buffer.push(flight_test_sample(2, 795.0, 90.0), false);
            buffer.push(flight_test_sample(3, 810.0, 91.0), true);
            buffer.push(flight_test_sample(4, 825.0, 92.0), false);
            assert!(buffer.is_triggered());
            assert!(buffer.is_complete());
            let triggered = buffer.is_triggered();
            let pre_samples = buffer.pre_len();
            let trigger_samples = buffer.trigger_len();
            let post_samples = buffer.post_len();
            let samples = buffer.into_samples();
            let total_samples = samples.len();
            FlightCapture {
                samples,
                triggered,
                pre_samples,
                trigger_samples,
                post_samples,
                total_samples,
                samples_taken: 4,
                elapsed_ms: 12,
                stop_reason: FlightStopReason::Triggered,
            }
        };
        let files = write_flight_files(&dir, &config, "sim", &capture).unwrap();

        let csv = fs::read_to_string(&files.csv).unwrap();
        let csv_lines: Vec<&str> = csv.lines().collect();
        assert_eq!(csv_lines.len(), 5);
        assert_eq!(
            csv_lines[0],
            "t_ms,phase,triggered,dtcs,0x2001_value,0x2001_unit,0x2001_raw,0x2002_value,0x2002_unit,0x2002_raw"
        );
        let phases: Vec<&str> = csv_lines[1..]
            .iter()
            .map(|line| line.split(',').nth(1).unwrap())
            .collect();
        assert_eq!(phases, vec!["pre", "pre", "trigger", "post"]);
        let trigger_fields: Vec<&str> = csv_lines[3].split(',').collect();
        assert_eq!(trigger_fields.len(), 10);
        assert_eq!(trigger_fields[1], "trigger");
        assert_eq!(trigger_fields[2], "true");
        assert_eq!(trigger_fields[4], "810");
        assert_eq!(trigger_fields[5], "rpm");
        assert_eq!(trigger_fields[6], "0CA8"); // 810 * 4 = 3240 = 0x0CA8
        assert_eq!(trigger_fields[7], "91");
        assert_eq!(trigger_fields[8], "°C");
        assert_eq!(trigger_fields[9], "83"); // 91 + 40 = 131 = 0x83
        assert!(csv_lines[1].contains("780"));
        assert!(csv_lines[1].contains("0C30"));

        let jsonl = fs::read_to_string(&files.jsonl).unwrap();
        let json_lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(json_lines.len(), 4);
        let mut json_phases = Vec::new();
        for (index, line) in json_lines.iter().enumerate() {
            let value = crate::json::parse(line).expect("valid flight JSONL line");
            assert_eq!(value.get("brand").and_then(Json::as_str), Some("renault"));
            assert_eq!(value.get("mode").and_then(Json::as_str), Some("sim"));
            assert_eq!(
                value.get("vehicle_verified"),
                Some(&Json::Bool(false))
            );
            let trigger = value.get("trigger").expect("trigger object");
            assert_eq!(trigger.get("type").and_then(Json::as_str), Some("gt"));
            assert_eq!(trigger.get("did").and_then(Json::as_str), Some("0x2001"));
            assert_eq!(
                trigger.get("threshold").and_then(Json::as_f64),
                Some(800.0)
            );
            let triggered = value.get("triggered").expect("triggered bool");
            assert_eq!(*triggered == Json::Bool(true), index >= 2);
            let readings = value
                .get("readings")
                .and_then(Json::as_array)
                .expect("readings array");
            assert_eq!(readings.len(), 2);
            assert_eq!(
                readings[0].get("did").and_then(Json::as_str),
                Some("0x2001")
            );
            assert_eq!(
                readings[0].get("name").and_then(Json::as_str),
                Some("Engine speed")
            );
            assert_eq!(
                readings[0].get("unit").and_then(Json::as_str),
                Some("rpm")
            );
            assert!(readings[0].get("raw").and_then(Json::as_str).is_some());
            assert!(readings[0].get("value").and_then(Json::as_f64).is_some());
            assert!(readings[0]
                .get("raw_value")
                .and_then(Json::as_f64)
                .is_some());
            json_phases.push(
                value
                    .get("phase")
                    .and_then(Json::as_str)
                    .unwrap()
                    .to_string(),
            );
        }
        assert_eq!(json_phases, vec!["pre", "pre", "trigger", "post"]);

        let meta = crate::json::parse(&fs::read_to_string(&files.meta).unwrap()).unwrap();
        assert_eq!(
            meta.get("command").and_then(Json::as_str),
            Some("flight-record")
        );
        assert_eq!(meta.get("triggered"), Some(&Json::Bool(true)));
        assert_eq!(meta.get("read_only"), Some(&Json::Bool(true)));
        assert_eq!(meta.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(
            meta.get("counts")
                .and_then(|counts| counts.get("total"))
                .and_then(Json::as_f64),
            Some(4.0)
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [&files.csv, &files.jsonl, &files.meta] {
                assert_eq!(
                    fs::metadata(path).unwrap().permissions().mode() & 0o777,
                    0o600,
                    "{} must be 0600",
                    path.display()
                );
            }
        }

        // Flight files use a hyphenated stem so `list_sessions` ignores them.
        assert!(list_sessions(&dir).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    struct FailingTransport;

    impl Transport for FailingTransport {
        fn send(&mut self, _frame: &Frame) -> Result<()> {
            Err(Error::Io("wire unplugged".into()))
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(None)
        }
    }

    struct SpyTransport {
        inner: MockTransport,
        sent: std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>,
    }

    impl Transport for SpyTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.borrow_mut().push(frame.data.clone());
            self.inner.send(frame)
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            self.inner.recv()
        }
    }

    #[test]
    fn flight_recorder_propagates_read_failure_without_writing_files() {
        let parent = tmp_dir("flight-fail");
        let dir = parent.join("out");
        let mut failing = FailingTransport;
        let mut client = UdsClient::new(&mut failing, SafetyMode::RealReadOnly);
        let mut config = FlightConfig::new(
            "renault",
            vec![0x2001],
            FlightTrigger::Gt {
                did: 0x2001,
                threshold: 800.0,
            },
        );
        config.interval_ms = 0;
        config.timeout_ms = 1_000;
        let err = run_flight_recorder(&mut client, 0x7E0, &dir, &config, "real").unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(!dir.exists(), "failed capture must not write files");
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn flight_recorder_real_readonly_sends_only_read_class_frames() {
        let brand = by_id("renault").unwrap();
        let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut transport = SpyTransport {
            inner: MockTransport::new(brand),
            sent: sent.clone(),
        };
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let mut config = FlightConfig::new(
            "renault",
            vec![0x2001, 0x2002],
            FlightTrigger::Gt {
                did: 0x2001,
                threshold: 800.0,
            },
        );
        config.pre = 1;
        config.post = 1;
        config.interval_ms = 0;
        config.max_samples = 10;
        config.timeout_ms = 5_000;
        let capture =
            record_flight_window(&mut client, brand.ecus[0].request_id, &config).unwrap();
        assert!(capture.triggered);
        assert!(!sent.borrow().is_empty());
        for data in sent.borrow().iter() {
            if data[0] >> 4 == 3 {
                continue; // tester Flow Control for a multi-frame ECU reply
            }
            assert_eq!(data[0] >> 4, 0, "single-frame request expected");
            assert_eq!(data[1], 0x22, "only ReadDataByIdentifier allowed");
        }

        // DTC-triggered capture additionally uses only 0x19 0x02.
        let sent_dtc = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut transport = SpyTransport {
            inner: MockTransport::new(brand),
            sent: sent_dtc.clone(),
        };
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let mut config = FlightConfig::new("renault", vec![0x2001], FlightTrigger::Dtc);
        config.pre = 1;
        config.post = 1;
        config.interval_ms = 0;
        config.max_samples = 5;
        config.timeout_ms = 5_000;
        let capture =
            record_flight_window(&mut client, brand.ecus[0].request_id, &config).unwrap();
        assert!(capture.triggered);
        assert!(sent_dtc
            .borrow()
            .iter()
            .any(|data| data[0] >> 4 == 0 && data[1] == 0x19));
        for data in sent_dtc.borrow().iter() {
            if data[0] >> 4 == 3 {
                continue; // tester Flow Control for a multi-frame ECU reply
            }
            assert_eq!(data[0] >> 4, 0, "single-frame request expected");
            assert!(
                matches!(data[1], 0x22 | 0x19),
                "only 0x22/0x19 read-class services allowed, got 0x{:02X}",
                data[1]
            );
            if data[1] == 0x19 {
                assert_eq!(&data[2..4], &[0x02, 0xFF]);
            }
        }
    }

    #[test]
    fn flight_recorder_dtc_trigger_fires_in_simulator_with_post_samples() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let mut config = FlightConfig::new("renault", vec![0x2001], FlightTrigger::Dtc);
        config.pre = 2;
        config.post = 2;
        config.interval_ms = 0;
        config.max_samples = 10;
        config.timeout_ms = 5_000;
        let capture =
            record_flight_window(&mut client, brand.ecus[0].request_id, &config).unwrap();
        assert!(capture.triggered);
        assert_eq!(capture.stop_reason, FlightStopReason::Triggered);
        assert_eq!(capture.pre_samples, 0);
        assert_eq!(capture.trigger_samples, 1);
        assert_eq!(capture.post_samples, 2);
        assert_eq!(capture.total_samples, 3);
        assert_eq!(capture.samples[0].phase, FlightPhase::Trigger);
        assert!(!capture.samples[0].dtcs.is_empty());
        assert!(capture.samples[0].dtcs.iter().any(|code| code == "P0301"));
        assert_eq!(capture.samples[2].phase, FlightPhase::Post);
    }

    #[test]
    fn flight_recorder_no_trigger_stops_at_max_samples_and_keeps_latest_pre() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let mut config = FlightConfig::new(
            "renault",
            vec![0x2001],
            FlightTrigger::Gt {
                did: 0x2001,
                threshold: 100_000.0,
            },
        );
        config.pre = 3;
        config.post = 2;
        config.interval_ms = 0;
        config.max_samples = 7;
        config.timeout_ms = 5_000;
        let capture =
            record_flight_window(&mut client, brand.ecus[0].request_id, &config).unwrap();
        assert!(!capture.triggered);
        assert_eq!(capture.stop_reason, FlightStopReason::MaxSamples);
        assert_eq!(capture.samples_taken, 7);
        assert_eq!(capture.trigger_samples, 0);
        assert_eq!(capture.post_samples, 0);
        assert_eq!(capture.pre_samples, 3);
        assert_eq!(capture.total_samples, 3);
        assert!(capture
            .samples
            .iter()
            .all(|sample| sample.phase == FlightPhase::Pre && !sample.triggered));

        // Bounded file output for an untriggered capture holds the pre window.
        let dir = tmp_dir("flight-no-trigger");
        let files = write_flight_files(&dir, &config, "sim", &capture).unwrap();
        let jsonl = fs::read_to_string(&files.jsonl).unwrap();
        assert_eq!(jsonl.lines().count(), 3);
        for line in jsonl.lines() {
            let value = crate::json::parse(line).unwrap();
            assert_eq!(value.get("phase").and_then(Json::as_str), Some("pre"));
            assert_eq!(value.get("triggered"), Some(&Json::Bool(false)));
            assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flight_recorder_timeout_bounds_untriggered_loop() {
        let brand = by_id("renault").unwrap();
        let mut mock = MockTransport::new(brand);
        let mut client = UdsClient::new(&mut mock, SafetyMode::Simulation);
        let mut config = FlightConfig::new(
            "renault",
            vec![0x2001],
            FlightTrigger::Gt {
                did: 0x2001,
                threshold: 100_000.0,
            },
        );
        config.pre = 2;
        config.post = 2;
        config.interval_ms = 20;
        config.max_samples = 1_000_000;
        config.timeout_ms = 5;
        let started = Instant::now();
        let capture =
            record_flight_window(&mut client, brand.ecus[0].request_id, &config).unwrap();
        assert!(!capture.triggered);
        assert_eq!(capture.stop_reason, FlightStopReason::Timeout);
        assert!(capture.samples_taken < 100);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    const REAL_VIN: &str = "VF1ABC123DE456789";
    const REAL_FRAMES: &[(&str, &str, &str)] = &[
        ("tx", "0x7E0", "03 22 01 0C"),
        ("rx", "0x7E8", "05 62 01 0C 0B B8"),
        ("tx", "0x7E0", "03 19 02 FF"),
        ("rx", "0x7E8", "07 59 02 FB 01 00 00 24"),
    ];

    fn write_session_lines(
        path: &Path,
        header: Option<&str>,
        frames: &[(&str, &str, &str)],
        frame_mode: Option<&str>,
    ) {
        let mut lines: Vec<String> = Vec::new();
        if let Some(header) = header {
            lines.push(header.to_string());
        }
        for (index, (dir, id, data)) in frames.iter().enumerate() {
            let ts_ms = 100 + index as u64 * 10;
            let mut fields = vec![
                format!("\"ts_ms\":{ts_ms}"),
                format!("\"ts\":\"1.{ts_ms:06}\""),
                format!("\"dir\":\"{dir}\""),
                format!("\"id\":\"{id}\""),
                "\"extended\":false".to_string(),
                format!("\"dlc\":{}", data.split_whitespace().count()),
                format!("\"data\":\"{data}\""),
                "\"vehicle_verified\":false".to_string(),
            ];
            if let Some(mode) = frame_mode {
                fields.push(format!("\"mode\":\"{mode}\""));
            }
            lines.push(format!("{{{}}}", fields.join(",")));
        }
        fs::write(path, format!("{}\n", lines.join("\n"))).unwrap();
    }

    fn real_header(mode: &str, iface: &str, vin: &str) -> String {
        format!(
            "{{\"ts_ms\":1,\"ts\":\"1.000001\",\"event\":\"session\",\"mode\":\"{mode}\",\"iface\":\"{iface}\",\"os\":\"linux\",\"vin\":\"{vin}\",\"vehicle_verified\":false}}"
        )
    }

    #[test]
    fn validate_real_vehicle_vin_rejects_brand_simulator_and_placeholders() {
        for brand in BRANDS {
            assert!(
                validate_real_vehicle_vin(brand.vin).is_err(),
                "brand simulator VIN {} must be rejected",
                brand.vin
            );
        }
        for bad in [
            "VIN00000000000000",
            "VINAAAAAAAAAAAAAA",
            "AAAAAAAAAAAAAAAAA",
            "11111111111111111",
            "VF1ABC123DE45678",  // 16 chars
            "VF1ABC123DE45678I", // forbidden I
            "VF1ABC123DE4567890",
        ] {
            assert!(
                validate_real_vehicle_vin(bad).is_err(),
                "placeholder VIN {bad} must be rejected"
            );
        }
        assert_eq!(
            validate_real_vehicle_vin(" vf1abc123de456789 ").unwrap(),
            REAL_VIN
        );
    }

    #[test]
    fn promote_real_session_writes_overlay_rows_and_keeps_sources_untouched() {
        let dir = tmp_dir("promote-real");
        let db_path = temp_verify_db("promote");
        let overlay_path = dir.join("verified_overlay.sqlite");
        let session_path = dir.join(format!("2026-12-27_{REAL_VIN}.jsonl"));
        let header = real_header("real", "can0", REAL_VIN);
        write_session_lines(&session_path, Some(&header), REAL_FRAMES, None);
        let db_before = fs::read(&db_path).unwrap();
        let session_before = fs::read(&session_path).unwrap();

        let report = promote_session_file(&session_path, Some(&db_path), &overlay_path)
            .expect("promote real session");
        assert!(report.promoted, "{report:?}");
        assert!(report.vehicle_verified);
        assert_eq!(report.reason, None);
        assert_eq!(report.records_promoted, 2);
        assert_eq!(report.did_records, 1);
        assert_eq!(report.dtc_records, 1);
        assert_eq!(report.vin.as_deref(), Some(REAL_VIN));
        assert_eq!(report.iface.as_deref(), Some("can0"));
        assert_eq!(report.os.as_deref(), Some("linux"));
        let verified_at = report.verified_at.as_deref().unwrap();
        assert!(verified_at.ends_with('Z') && verified_at.contains('T'), "{verified_at}");
        let expected_sha = format!("{:x}", Sha256::digest(&session_before));
        assert_eq!(report.session_sha256.as_deref(), Some(expected_sha.as_str()));
        let json = report.to_json();
        assert_eq!(json.get("command").and_then(Json::as_str), Some("verify-session"));
        assert_eq!(json.get("promoted"), Some(&Json::Bool(true)));
        assert_eq!(json.get("vehicle_verified"), Some(&Json::Bool(true)));
        assert_eq!(
            json.get("overlay_path").and_then(Json::as_str),
            Some(overlay_path.to_string_lossy().as_ref())
        );
        assert_eq!(json.get("records_promoted").and_then(Json::as_f64), Some(2.0));
        assert_eq!(
            json.get("counts")
                .and_then(|counts| counts.get("positive_dids"))
                .and_then(Json::as_f64),
            Some(1.0)
        );

        assert!(overlay_path.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&overlay_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        {
            let conn = rusqlite::Connection::open_with_flags(
                &overlay_path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            let (sha, vin, at, count, verified): (String, String, String, i64, i64) = conn
                .query_row(
                    "SELECT session_sha256, vin, verified_at, records_promoted, vehicle_verified \
                     FROM verified_sessions",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(sha, expected_sha);
            assert_eq!(vin, REAL_VIN);
            assert_eq!(at, verified_at);
            assert_eq!(count, 2);
            assert_eq!(verified, 1);
            let mut stmt = conn
                .prepare(
                    "SELECT kind, identifier, brand, vin, verified_at, session_sha256, \
                            evidence_json, data_hex \
                     FROM verified_records ORDER BY kind, identifier",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(rows.len(), 2);
            let did = &rows[0];
            assert_eq!(did.0, "did");
            assert_eq!(did.1, "010C");
            assert_eq!(did.2, "renault");
            assert_eq!(did.3, REAL_VIN);
            assert_eq!(did.4, verified_at);
            assert_eq!(did.5, expected_sha);
            assert_eq!(did.7, "0BB8");
            assert!(did.6.contains("\"mode\":\"real\""), "{}", did.6);
            assert!(did.6.contains("\"session_sha256\":\""), "{}", did.6);
            let dtc = &rows[1];
            assert_eq!(dtc.0, "dtc");
            assert_eq!(dtc.1, "P0100");
            assert_eq!(dtc.2, "renault");
            assert_eq!(dtc.7, "24");
            assert!(dtc.6.contains("\"full_code\":\"P010000\""), "{}", dtc.6);
        }
        // Reopen from disk and verify rows persisted.
        {
            let conn = rusqlite::Connection::open_with_flags(
                &overlay_path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM verified_records", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 2);
        }
        assert_eq!(fs::read(&session_path).unwrap(), session_before);
        assert_eq!(fs::read(&db_path).unwrap(), db_before);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn promote_rejects_simulator_missing_mode_bad_iface_and_placeholder_vins() {
        let dir = tmp_dir("promote-reject");
        let db_path = temp_verify_db("promote-reject");
        let cases: Vec<(&str, String, String, &str)> = vec![
            (
                "sim-mode",
                real_header("sim", "can0", REAL_VIN),
                format!("2026-12-27_{REAL_VIN}.jsonl"),
                "simulator",
            ),
            (
                "missing-mode",
                format!(
                    "{{\"event\":\"session\",\"iface\":\"can0\",\"vin\":\"{REAL_VIN}\"}}"
                ),
                format!("2026-12-27_{REAL_VIN}.jsonl"),
                "missing session mode",
            ),
            (
                "sim-iface",
                real_header("real", "openlaunch-sim", REAL_VIN),
                format!("2026-12-27_{REAL_VIN}.jsonl"),
                "simulator interface",
            ),
            (
                "sim-vin",
                real_header("real", "can0", "ZFA356000A0000001"),
                "2026-12-27_ZFA356000A0000001.jsonl".to_string(),
                "simulator",
            ),
            (
                "placeholder-vin",
                real_header("real", "can0", "VIN00000000000000"),
                "2026-12-27_unknown.jsonl".to_string(),
                "placeholder",
            ),
            (
                "repeated-vin",
                real_header("real", "can0", "AAAAAAAAAAAAAAAAA"),
                "2026-12-27_unknown.jsonl".to_string(),
                "placeholder",
            ),
        ];
        let mut previous_overlay = None;
        for (tag, header, filename, expected_reason) in cases {
            let session_path = dir.join(filename);
            write_session_lines(&session_path, Some(&header), REAL_FRAMES, None);
            let overlay_path = dir.join(format!("{tag}.sqlite"));
            assert!(!overlay_path.exists());
            let report = promote_session_file(&session_path, Some(&db_path), &overlay_path)
                .unwrap_or_else(|err| panic!("{tag} should return rejected report: {err}"));
            assert!(!report.promoted, "{tag}: {report:?}");
            assert!(!report.vehicle_verified, "{tag}");
            assert_eq!(report.records_promoted, 0, "{tag}");
            let reason = report.reason.as_deref().unwrap_or("");
            assert!(
                reason.contains(expected_reason),
                "{tag}: reason {reason:?} missing {expected_reason:?}"
            );
            let json = report.to_json();
            assert_eq!(json.get("promoted"), Some(&Json::Bool(false)), "{tag}");
            assert_eq!(json.get("rejected"), Some(&Json::Bool(true)), "{tag}");
            assert_eq!(
                json.get("rejected_reason").and_then(Json::as_str),
                Some(reason),
                "{tag}"
            );
            assert!(!overlay_path.exists(), "{tag}: overlay must not be created");
            previous_overlay = Some(overlay_path);
        }
        if let Some(path) = previous_overlay {
            assert!(!path.exists());
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn promote_accepts_per_frame_mode_and_frame_vin_evidence() {
        let dir = tmp_dir("promote-frame");
        let db_path = temp_verify_db("promote-frame");
        let overlay_path = dir.join("frame_overlay.sqlite");
        let session_path = dir.join("real_session.jsonl");
        let frames = [
            ("tx", "0x7E0", "03 22 F1 90"),
            ("rx", "0x7E8", "10 14 62 F1 90 56 46 31"),
            ("rx", "0x7E8", "21 41 42 43 31 32 33 44 45"),
            ("rx", "0x7E8", "22 34 35 36 37 38 39"),
            ("tx", "0x7E0", "03 22 01 0C"),
            ("rx", "0x7E8", "05 62 01 0C 0B B8"),
            ("tx", "0x7E0", "03 19 02 FF"),
            ("rx", "0x7E8", "07 59 02 FB 01 00 00 24"),
        ];
        write_session_lines(&session_path, None, &frames, Some("real"));
        let report = promote_session_file(&session_path, Some(&db_path), &overlay_path)
            .expect("promote per-frame real session");
        assert!(report.promoted, "{report:?}");
        assert_eq!(report.vin.as_deref(), Some(REAL_VIN));
        assert_eq!(report.iface, None);
        assert_eq!(report.records_promoted, 3);
        assert_eq!(report.did_records, 2);
        assert_eq!(report.dtc_records, 1);
        assert!(overlay_path.is_file());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn logging_transport_new_real_writes_real_session_header() {
        let dir = tmp_dir("real-header");
        let brand = by_id("renault").unwrap();
        let logged =
            LoggingTransport::new_real(MockTransport::new(brand), &dir, None, "can0").unwrap();
        let paths = logged.paths();
        let jsonl = fs::read_to_string(&paths.jsonl).unwrap();
        let first = crate::json::parse(jsonl.lines().next().unwrap()).unwrap();
        assert_eq!(first.get("event").and_then(Json::as_str), Some("session"));
        assert_eq!(first.get("mode").and_then(Json::as_str), Some("real"));
        assert_eq!(first.get("iface").and_then(Json::as_str), Some("can0"));
        assert!(first.get("os").and_then(Json::as_str).is_some());
        assert_eq!(first.get("vehicle_verified"), Some(&Json::Bool(false)));
        let (_, total, malformed, events) = read_session_frames(&paths.jsonl, None).unwrap();
        assert_eq!(total, 0);
        assert_eq!(malformed, 0);
        assert_eq!(events, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_contains_metadata_sha_and_structured_frames() {
        let dir = tmp_dir("manifest-structured");
        let brand = by_id("renault").unwrap();
        let mut logged = LoggingTransport::new_real_with_metadata(
            MockTransport::new(brand),
            &dir,
            None,
            "can0",
            "elm327",
            "v1.5",
            "CAN 500 kbps UDS/ISO-TP",
            500_000,
        )
        .unwrap();
        {
            let mut client = UdsClient::new(&mut logged, SafetyMode::RealReadOnly);
            assert_eq!(client.read_vin(0x7E0).unwrap(), brand.vin);
        }
        logged.log_frame(
            "rx",
            &Frame::standard(0x7E8, vec![0x03, 0x7F, 0x22, 0x31]),
        );
        logged.finalize_manifest().unwrap();
        let paths = logged.paths();
        assert!(paths.manifest.is_file());
        assert!(paths
            .manifest
            .to_string_lossy()
            .ends_with(".manifest.json"));
        let manifest_text = fs::read_to_string(&paths.manifest).unwrap();
        let manifest = crate::json::parse(&manifest_text).unwrap();
        assert_eq!(manifest.get("adapter").and_then(Json::as_str), Some("elm327"));
        assert_eq!(
            manifest.get("adapter_firmware").and_then(Json::as_str),
            Some("v1.5")
        );
        assert_eq!(
            manifest.get("protocol").and_then(Json::as_str),
            Some("CAN 500 kbps UDS/ISO-TP")
        );
        assert_eq!(
            manifest.get("pending_upload"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            manifest.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            manifest.get("sha256").and_then(Json::as_str),
            Some(sha256_file_hex(&paths.jsonl).unwrap().as_str())
        );
        assert_eq!(
            manifest.get("openlaunch_version").and_then(Json::as_str),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(
            manifest.get("frames_jsonl").and_then(Json::as_str),
            paths.jsonl.file_name().and_then(|n| n.to_str())
        );
        let jsonl = fs::read_to_string(&paths.jsonl).unwrap();
        let mut last_ts_us = 0.0_f64;
        let mut saw_did_request = false;
        let mut saw_nrc = false;
        for line in jsonl.lines() {
            let value = crate::json::parse(line).unwrap();
            if value.get("event").and_then(Json::as_str) == Some("session") {
                continue;
            }
            let ts_us = value.get("ts_us").and_then(Json::as_f64).expect("ts_us");
            assert!(ts_us >= last_ts_us);
            last_ts_us = ts_us;
            assert_eq!(value.get("bus").and_then(Json::as_str), Some("can0"));
            assert_eq!(value.get("bitrate").and_then(Json::as_f64), Some(500_000.0));
            assert!(value.get("can_id").and_then(Json::as_str).is_some());
            assert_eq!(value.get("is_ext"), Some(&Json::Bool(false)));
            assert!(value.get("data_hex").and_then(Json::as_str).is_some());
            if value.get("data_hex").and_then(Json::as_str) == Some("0322F190") {
                saw_did_request = true;
                assert_eq!(value.get("service").and_then(Json::as_str), Some("0x22"));
                assert_eq!(
                    value.get("service_name").and_then(Json::as_str),
                    Some("ReadDataByIdentifier")
                );
            }
            if value.get("data_hex").and_then(Json::as_str) == Some("037F2231") {
                saw_nrc = true;
                assert_eq!(value.get("service_name").and_then(Json::as_str), Some("NegativeResponse"));
                assert_eq!(value.get("nrc").and_then(Json::as_str), Some("0x31"));
                assert_eq!(value.get("nrc_name").and_then(Json::as_str), Some("requestOutOfRange"));
                assert_eq!(
                    value.get("nrc_text").and_then(Json::as_str),
                    Some("0x31 requestOutOfRange")
                );
            }
        }
        assert!(saw_did_request, "structured DID request missing: {jsonl}");
        assert!(saw_nrc, "structured NRC missing: {jsonl}");
        // capture-summary accepts the sidecar manifest path directly.
        let analysis = capture_summary_path(&paths.manifest).expect("summary from manifest");
        assert!(analysis.dids.iter().any(|d| d.did == 0xF190));
        assert_eq!(analysis.nrcs.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn capture_summary_parses_file_and_prefers_jsonl_in_directory() {
        let dir = tmp_dir("capture-summary");
        let session_dir = dir.join("sessions");
        fs::create_dir_all(&session_dir).unwrap();
        let frames = [
            ("tx", "0x7E0", "03 22 F1 90"),
            ("rx", "0x7E8", "04 62 F1 90 01"),
            ("tx", "0x7E0", "03 22 20 01"),
            ("rx", "0x7E8", "07 62 20 01 11 22 33 44"),
            ("tx", "0x7E0", "07 2E 20 01 11 FF 33 44"),
            ("rx", "0x7E8", "03 6E 20 01"),
            ("tx", "0x7E0", "03 19 02 FF"),
            ("rx", "0x7E8", "07 59 02 FF 01 02 0A 2F"),
            ("tx", "0x7E0", "04 14 FF FF FF"),
            ("rx", "0x7E8", "01 54"),
            ("tx", "0x7E0", "05 2F 20 02 03 64"),
            ("rx", "0x7E8", "05 6F 20 02 03 64"),
            ("tx", "0x7E0", "05 31 01 02 03 AA"),
            ("rx", "0x7E8", "07 71 01 02 03 00 12 34"),
            ("tx", "0x7E0", "03 22 99 99"),
            ("rx", "0x7E8", "03 7F 22 31"),
        ];
        let jsonl = session_dir.join("2026-12-28_TESTVIN000000001.jsonl");
        write_session_lines(
            &jsonl,
            Some(&real_header(
                "real",
                "can0",
                "ZFA35600006123456",
            )),
            &frames,
            None,
        );
        // Add a duplicate candump sibling; directory summary prefers .jsonl.
        let candump = session_dir.join("2026-12-28_TESTVIN000000001.candump");
        fs::write(&candump, "(1.0) can0 7E0#0322F190
").unwrap();

        for target in [&jsonl, &session_dir] {
            let analysis = capture_summary_path(target).expect("capture summary");
            assert!(analysis.pairs.iter().any(|p| p.request_id == 0x7E0 && p.response_id == 0x7E8));
            assert!(analysis.dids.iter().any(|d| d.did == 0xF190));
            assert_eq!(analysis.dtcs.len(), 1);
            assert_eq!(analysis.dtcs[0].code, "P0102");
            assert_eq!(analysis.clear_masks.len(), 1);
            assert_eq!(analysis.writes.len(), 1);
            assert_eq!(analysis.writes[0].diff.len(), 1);
            assert_eq!(analysis.writes[0].diff[0].offset, 1);
            assert_eq!(analysis.io_controls.len(), 1);
            assert_eq!(analysis.routines.len(), 1);
            assert_eq!(analysis.routines[0].rid, 0x0203);
            assert_eq!(analysis.nrcs.len(), 1);
            assert_eq!(analysis.nrcs[0].nrc, 0x31);
            assert_eq!(analysis.frames, frames.len());
        }
        let _ = fs::remove_dir_all(&dir);
    }

}
