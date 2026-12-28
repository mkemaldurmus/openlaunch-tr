//! Offline-resilient debug telemetry upload queue (`telemetry-sync`).
//!
//! Scans `sessions/` manifests with `pending_upload: true`, builds a JSON
//! bundle (optionally redacting the raw VIN to `WMI+VDS+Year` plus its
//! SHA-256 hash), uploads it atomically to the self-hosted
//! `tools/telemetry_server.py`, verifies the server's SHA-256 acknowledgement
//! and only then flips `pending_upload` to `false` in the local manifest.
//! Any network/HTTP failure leaves the session queued locally.

use crate::json::Json;
use crate::transport::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Hard per-bundle upload size cap (20 MB), mirrored by the server.
pub const MAX_BUNDLE_BYTES: usize = 20 * 1024 * 1024;

/// Summary of one scanned manifest bundle.
#[derive(Clone, Debug)]
pub struct SyncEntry {
    pub manifest: String,
    pub session_id: String,
    pub status: String,
    pub bundle_sha256: Option<String>,
    pub bundle_bytes: usize,
    pub files: Vec<String>,
    pub vin_redacted: bool,
    pub vin_anonymized: Option<String>,
    pub vin_sha256: Option<String>,
    pub error: Option<String>,
}

impl SyncEntry {
    pub fn to_json(&self) -> Json {
        let files = self
            .files
            .iter()
            .cloned()
            .map(Json::String)
            .collect::<Vec<_>>();
        Json::Object(vec![
            ("manifest".into(), Json::String(self.manifest.clone())),
            ("session_id".into(), Json::String(self.session_id.clone())),
            ("status".into(), Json::String(self.status.clone())),
            (
                "bundle_sha256".into(),
                self.bundle_sha256
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "bundle_bytes".into(),
                Json::Number(self.bundle_bytes as f64),
            ),
            ("files".into(), Json::Array(files)),
            ("vin_redacted".into(), Json::Bool(self.vin_redacted)),
            (
                "vin_anonymized".into(),
                self.vin_anonymized
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "vin_sha256".into(),
                self.vin_sha256
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
            (
                "error".into(),
                self.error
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

/// Result of one `telemetry-sync` scan.
#[derive(Clone, Debug, Default)]
pub struct SyncReport {
    pub sessions_dir: String,
    pub endpoint: String,
    pub dry_run: bool,
    pub include_raw_vin: bool,
    pub scanned_manifests: usize,
    pub pending_manifests: usize,
    pub uploaded: usize,
    pub dry_run_count: usize,
    pub failed: usize,
    pub entries: Vec<SyncEntry>,
}

impl SyncReport {
    pub fn ok(&self) -> bool {
        self.failed == 0
    }

    pub fn to_json(&self) -> Json {
        let entries: Vec<Json> = self.entries.iter().map(SyncEntry::to_json).collect();
        Json::Object(vec![
            ("command".into(), Json::String("telemetry-sync".into())),
            (
                "sessions_dir".into(),
                Json::String(self.sessions_dir.clone()),
            ),
            ("endpoint".into(), Json::String(self.endpoint.clone())),
            ("dry_run".into(), Json::Bool(self.dry_run)),
            (
                "include_raw_vin".into(),
                Json::Bool(self.include_raw_vin),
            ),
            ("ok".into(), Json::Bool(self.ok())),
            (
                "scanned_manifests".into(),
                Json::Number(self.scanned_manifests as f64),
            ),
            (
                "pending_manifests".into(),
                Json::Number(self.pending_manifests as f64),
            ),
            ("uploaded".into(), Json::Number(self.uploaded as f64)),
            (
                "dry_run_count".into(),
                Json::Number(self.dry_run_count as f64),
            ),
            ("failed".into(), Json::Number(self.failed as f64)),
            ("vehicle_verified".into(), Json::Bool(false)),
            ("entries".into(), Json::Array(entries)),
        ])
    }
}

/// Prepared (possibly VIN-redacted) upload bundle.
struct PreparedBundle {
    session_id: String,
    body: String,
    files: Vec<(String, String)>,
    vin_redacted: bool,
    vin_anonymized: Option<String>,
    vin_sha256: Option<String>,
}

/// SHA-256 lowercase hex of bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn utc_iso_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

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

/// Recursively collect session manifests under `dir`.
pub fn find_manifests(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    collect_manifests_recursive(dir, 0, &mut out)?;
    out.sort();
    Ok(out)
}

fn collect_manifests_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) -> Result<()> {
    if depth > 4 {
        return Ok(());
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(Error::Io(format!(
                "read sessions dir {}: {err}",
                dir.display()
            )))
        }
    };
    for entry in entries {
        let entry = entry.map_err(|e| {
            Error::Io(format!("read sessions dir entry {}: {e}", dir.display()))
        })?;
        let path = entry.path();
        if entry
            .file_type()
            .map(|kind| kind.is_dir())
            .unwrap_or(false)
        {
            collect_manifests_recursive(&path, depth + 1, out)?;
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name.ends_with(".tmp") || name.contains(".tmp.") {
            continue;
        }
        if name == "manifest.json" || name.ends_with(".manifest.json") {
            out.push(path);
        }
    }
    Ok(())
}

/// Read a manifest and return whether it has `pending_upload: true`.
pub fn manifest_pending_upload(value: &Json) -> bool {
    matches!(
        value.get("pending_upload"),
        Some(Json::Bool(true))
    )
}

fn manifest_dir_and_stem(manifest_path: &Path) -> (PathBuf, String) {
    let dir = manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let name = manifest_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("manifest.json");
    let stem = if name == "manifest.json" {
        dir.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("session")
            .to_string()
    } else {
        name.strip_suffix(".manifest.json")
            .or_else(|| name.strip_suffix(".json"))
            .unwrap_or(name)
            .to_string()
    };
    (dir, stem)
}

fn resolve_bundle_file(dir: &Path, manifest: &Json, keys: &[&str], fallback: &str) -> Option<PathBuf> {
    for key in keys {
        if let Some(name) = manifest.get(key).and_then(Json::as_str) {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let candidate = dir.join(fallback);
    candidate.is_file().then_some(candidate)
}

fn derive_vin_raw(manifest: &Json, stem: &str, frames_text: &str) -> Option<String> {
    if let Some(raw) = manifest.get("vin").and_then(Json::as_str) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("unknown") {
            return Some(trimmed.to_ascii_uppercase());
        }
    }
    if let Some((_, vin)) = stem.split_once('_') {
        if !vin.is_empty()
            && !vin.eq_ignore_ascii_case("unknown")
            && crate::vin::validate_vin(vin).is_ok()
        {
            return Some(vin.to_ascii_uppercase());
        }
    }
    // Last resort: scan the frames log for a valid 17-character VIN,
    // including ASCII VIN bytes hidden inside `0x62 F190` hex payloads.
    for line in frames_text.lines().take(512) {
        if let Ok(value) = crate::json::parse(line) {
            if let Some(vin) = value.get("vin").and_then(Json::as_str) {
                if crate::vin::validate_vin(vin).is_ok() {
                    return Some(vin.to_ascii_uppercase());
                }
            }
            for key in ["data_hex", "data"] {
                if let Some(raw) = value.get(key).and_then(Json::as_str) {
                    if let Some(bytes) = parse_hex_text(raw) {
                        if let Some(vin) = crate::vin::find_vin_in_bytes(&bytes) {
                            return Some(vin.to_ascii_uppercase());
                        }
                    }
                }
            }
        }
    }
    None
}

fn parse_hex_text(raw: &str) -> Option<Vec<u8>> {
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

fn vin_components(raw_vin: &str) -> (String, String) {
    let upper = raw_vin.trim().to_ascii_uppercase();
    let prefix = if upper.len() >= 10 {
        upper[..10].to_string()
    } else {
        upper.clone()
    };
    let hash = sha256_hex(upper.as_bytes());
    (prefix, hash)
}

fn replace_ascii_case_insensitive(input: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return input.to_string();
    }
    let lower_input = input.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while cursor <= input.len() {
        let Some(rel) = lower_input[cursor..].find(&lower_needle) else {
            break;
        };
        let pos = cursor + rel;
        out.push_str(&input[cursor..pos]);
        out.push_str(replacement);
        cursor = pos + needle.len();
    }
    out.push_str(&input[cursor..]);
    out
}

fn hex_compact_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

fn hex_spaced_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn redact_text(
    input: &str,
    raw_vin: &str,
    replacement_vin: &str,
    raw_vin_bytes: &[u8],
    replacement_bytes: &[u8],
) -> String {
    let mut out = input.to_string();
    let raw_spaced = hex_spaced_bytes(raw_vin_bytes);
    let rep_spaced = hex_spaced_bytes(replacement_bytes);
    out = replace_ascii_case_insensitive(&out, &raw_spaced, &rep_spaced);
    let raw_compact = hex_compact_bytes(raw_vin_bytes);
    let rep_compact = hex_compact_bytes(replacement_bytes);
    out = replace_ascii_case_insensitive(&out, &raw_compact, &rep_compact);
    out = replace_ascii_case_insensitive(&out, raw_vin, replacement_vin);
    out
}

fn redact_json_strings(
    value: &Json,
    raw_vin: &str,
    replacement_vin: &str,
    raw_vin_bytes: &[u8],
    replacement_bytes: &[u8],
) -> Json {
    match value {
        Json::String(s) => Json::String(redact_text(
            s,
            raw_vin,
            replacement_vin,
            raw_vin_bytes,
            replacement_bytes,
        )),
        Json::Array(items) => Json::Array(
            items
                .iter()
                .map(|item| {
                    redact_json_strings(
                        item,
                        raw_vin,
                        replacement_vin,
                        raw_vin_bytes,
                        replacement_bytes,
                    )
                })
                .collect(),
        ),
        Json::Object(entries) => Json::Object(
            entries
                .iter()
                .map(|(key, val)| {
                    (
                        redact_text(
                            key,
                            raw_vin,
                            replacement_vin,
                            raw_vin_bytes,
                            replacement_bytes,
                        ),
                        redact_json_strings(
                            val,
                            raw_vin,
                            replacement_vin,
                            raw_vin_bytes,
                            replacement_bytes,
                        ),
                    )
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn set_json_key(entries: &mut Vec<(String, Json)>, key: &str, value: Json) {
    if let Some(existing) = entries.iter_mut().find(|(k, _)| k == key) {
        existing.1 = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

fn sanitize_brand(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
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

fn derive_brand(manifest: &Json, raw_vin: Option<&str>) -> String {
    if let Some(brand) = manifest.get("brand").and_then(Json::as_str) {
        if !brand.trim().is_empty() {
            return sanitize_brand(brand);
        }
    }
    if let Some(vin) = raw_vin {
        if vin.len() >= 3 {
            if let Some(profile) = crate::vin::brand_for_wmi(&vin[..3]) {
                return sanitize_brand(profile.id);
            }
        }
    }
    "unknown".to_string()
}

fn derive_date(manifest: &Json, stem: &str) -> String {
    if let Some(date) = manifest.get("date").and_then(Json::as_str) {
        let trimmed = date.trim();
        if is_date_like(trimmed) {
            return trimmed.to_string();
        }
    }
    if let Some((date, _)) = stem.split_once('_') {
        if is_date_like(date) {
            return date.to_string();
        }
    }
    utc_iso_now()[..10].to_string()
}

fn is_date_like(raw: &str) -> bool {
    raw.len() == 10
        && raw.as_bytes()[4] == b'-'
        && raw.as_bytes()[7] == b'-'
        && raw
            .chars()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn prepare_bundle(manifest_path: &Path, include_raw_vin: bool) -> Result<PreparedBundle> {
    let manifest_text = fs::read_to_string(manifest_path).map_err(|e| {
        Error::Io(format!(
            "read manifest {}: {e}",
            manifest_path.display()
        ))
    })?;
    let manifest = crate::json::parse(&manifest_text).map_err(|e| {
        Error::Protocol(format!(
            "invalid manifest {}: {e}",
            manifest_path.display()
        ))
    })?;
    let (dir, stem) = manifest_dir_and_stem(manifest_path);
    let frames_path = resolve_bundle_file(
        &dir,
        &manifest,
        &["frames_jsonl", "session_file", "frames_file", "jsonl"],
        &format!("{stem}.jsonl"),
    )
    .or_else(|| {
        let p = dir.join("frames.jsonl");
        p.is_file().then_some(p)
    })
    .ok_or_else(|| {
        Error::Io(format!(
            "session frames log not found for manifest {}",
            manifest_path.display()
        ))
    })?;
    let candump_path = resolve_bundle_file(
        &dir,
        &manifest,
        &["raw_candump", "candump", "candump_file"],
        &format!("{stem}.candump"),
    )
    .or_else(|| {
        let p = dir.join("raw.candump");
        p.is_file().then_some(p)
    });
    let frames_raw = fs::read_to_string(&frames_path).map_err(|e| {
        Error::Io(format!(
            "read frames {}: {e}",
            frames_path.display()
        ))
    })?;
    let candump_raw = match &candump_path {
        Some(path) => Some(fs::read_to_string(path).map_err(|e| {
            Error::Io(format!(
                "read candump {}: {e}",
                path.display()
            ))
        })?),
        None => None,
    };
    let raw_vin = derive_vin_raw(&manifest, &stem, &frames_raw);
    let brand = derive_brand(&manifest, raw_vin.as_deref());
    let date = derive_date(&manifest, &stem);
    let mut files: Vec<(String, String)> = Vec::new();
    let mut vin_redacted = false;
    let mut vin_anonymized = None;
    let mut vin_sha256 = None;
    if !include_raw_vin {
        if let Some(raw_vin) = raw_vin.as_deref() {
            let (prefix, hash) = vin_components(raw_vin);
            let replacement_tail = hash[..7].to_ascii_uppercase();
            let replacement_vin = format!("{prefix}{replacement_tail}");
            let raw_bytes = raw_vin.as_bytes();
            let replacement_bytes = replacement_vin.as_bytes();
            vin_redacted = true;
            vin_anonymized = Some(prefix.clone());
            vin_sha256 = Some(hash.clone());
            let frames_clean = redact_text(
                &frames_raw,
                raw_vin,
                &replacement_vin,
                raw_bytes,
                replacement_bytes,
            );
            let frames_name = frames_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("frames.jsonl");
            let clean_frames_name = redact_text(
                frames_name,
                raw_vin,
                &replacement_vin,
                raw_bytes,
                replacement_bytes,
            );
            let frames_sha = sha256_hex(frames_clean.as_bytes());
            files.push((clean_frames_name.clone(), frames_clean.clone()));
            let mut candump_sha: Option<String> = None;
            let mut clean_candump_name: Option<String> = None;
            if let Some(candump_raw) = candump_raw.as_ref() {
                let clean = redact_text(
                    candump_raw,
                    raw_vin,
                    &replacement_vin,
                    raw_bytes,
                    replacement_bytes,
                );
                let name = candump_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("raw.candump");
                let clean_name = redact_text(
                    name,
                    raw_vin,
                    &replacement_vin,
                    raw_bytes,
                    replacement_bytes,
                );
                candump_sha = Some(sha256_hex(clean.as_bytes()));
                clean_candump_name = Some(clean_name.clone());
                files.push((clean_name, clean));
            }
            let mut sanitized_manifest = redact_json_strings(
                &manifest,
                raw_vin,
                &replacement_vin,
                raw_bytes,
                replacement_bytes,
            );
            let Json::Object(entries) = &mut sanitized_manifest else {
                return Err(Error::Protocol("manifest is not a JSON object".into()));
            };
            set_json_key(entries, "vin", Json::String(prefix.clone()));
            set_json_key(entries, "vin_anonymized", Json::String(prefix.clone()));
            set_json_key(entries, "vin_sha256", Json::String(hash.clone()));
            set_json_key(entries, "vin_redacted", Json::Bool(true));
            set_json_key(entries, "frames_jsonl", Json::String(clean_frames_name.clone()));
            set_json_key(entries, "session_file", Json::String(clean_frames_name));
            set_json_key(entries, "sha256", Json::String(frames_sha.clone()));
            set_json_key(entries, "frames_sha256", Json::String(frames_sha));
            if let (Some(name), Some(sha)) = (clean_candump_name, candump_sha) {
                set_json_key(entries, "candump", Json::String(name.clone()));
                set_json_key(entries, "raw_candump", Json::String(name));
                set_json_key(entries, "candump_sha256", Json::String(sha));
            }
            let manifest_clean = format!("{}\n", crate::json::stringify(&sanitized_manifest));
            files.push(("manifest.json".to_string(), manifest_clean));
        } else {
            files.push((
                frames_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("frames.jsonl")
                    .to_string(),
                frames_raw,
            ));
            if let Some(candump_raw) = candump_raw {
                files.push((
                    candump_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("raw.candump")
                        .to_string(),
                    candump_raw,
                ));
            }
            files.push(("manifest.json".to_string(), manifest_text));
        }
    } else {
        files.push((
            frames_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("frames.jsonl")
                .to_string(),
            frames_raw,
        ));
        if let Some(candump_raw) = candump_raw {
            files.push((
                candump_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("raw.candump")
                    .to_string(),
                candump_raw,
            ));
        }
        files.push(("manifest.json".to_string(), manifest_text));
    }
    let session_id = if let Some(anon) = &vin_anonymized {
        if let Some((date, _)) = stem.split_once('_') {
            format!("{date}_{anon}")
        } else {
            format!("{stem}_{anon}")
        }
    } else {
        stem.clone()
    };
    let file_entries: Vec<Json> = files
        .iter()
        .map(|(name, content)| {
            Json::Object(vec![
                ("name".into(), Json::String(name.clone())),
                (
                    "sha256".into(),
                    Json::String(sha256_hex(content.as_bytes())),
                ),
                (
                    "size".into(),
                    Json::Number(content.len() as f64),
                ),
                ("encoding".into(), Json::String("utf-8".into())),
                ("content".into(), Json::String(content.clone())),
            ])
        })
        .collect();
    let bundle_vin = if include_raw_vin {
        raw_vin.clone().map(Json::String).unwrap_or(Json::Null)
    } else if let Some(anon) = &vin_anonymized {
        Json::String(anon.clone())
    } else {
        Json::Null
    };
    let bundle = Json::Object(vec![
        ("schema_version".into(), Json::Number(1.0)),
        ("source".into(), Json::String("openlaunch-telemetry-sync".into())),
        (
            "openlaunch_version".into(),
            Json::String(env!("CARGO_PKG_VERSION").to_string()),
        ),
        ("created_at".into(), Json::String(utc_iso_now())),
        ("session_id".into(), Json::String(session_id.clone())),
        ("brand".into(), Json::String(brand)),
        ("date".into(), Json::String(date)),
        ("vin".into(), bundle_vin),
        ("vin_redacted".into(), Json::Bool(vin_redacted)),
        (
            "vin_sha256".into(),
            vin_sha256
                .clone()
                .map(Json::String)
                .unwrap_or(Json::Null),
        ),
        (
            "raw_vin_included".into(),
            Json::Bool(include_raw_vin && raw_vin.is_some()),
        ),
        ("files".into(), Json::Array(file_entries)),
    ]);
    let body = crate::json::stringify(&bundle);
    Ok(PreparedBundle {
        session_id,
        body,
        files,
        vin_redacted,
        vin_anonymized,
        vin_sha256,
    })
}

fn json_object_entries_mut(value: &mut Json) -> Result<&mut Vec<(String, Json)>> {
    match value {
        Json::Object(entries) => Ok(entries),
        _ => Err(Error::Protocol("manifest is not a JSON object".into())),
    }
}

fn atomic_write_json(path: &Path, value: &Json) -> Result<()> {
    let mut body = crate::json::stringify(value);
    body.push('\n');
    let tmp_path = PathBuf::from(format!(
        "{}.tmp.{}",
        path.display(),
        std::process::id()
    ));
    {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp_path).map_err(|e| {
            Error::Io(format!("write manifest {}: {e}", tmp_path.display()))
        })?;
        file.write_all(body.as_bytes())
            .map_err(|e| Error::Io(format!("write manifest {}: {e}", tmp_path.display())))?;
        file.flush()
            .map_err(|e| Error::Io(format!("flush manifest {}: {e}", tmp_path.display())))?;
    }
    if fs::rename(&tmp_path, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path).map_err(|e| {
            Error::Io(format!("rename manifest {}: {e}", path.display()))
        })?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn mark_manifest_uploaded(
    manifest_path: &Path,
    bundle_sha256: &str,
    session_id: &str,
) -> Result<()> {
    let text = fs::read_to_string(manifest_path).map_err(|e| {
        Error::Io(format!("read manifest {}: {e}", manifest_path.display()))
    })?;
    let mut value = crate::json::parse(&text).map_err(|e| {
        Error::Protocol(format!("invalid manifest {}: {e}", manifest_path.display()))
    })?;
    {
        let entries = json_object_entries_mut(&mut value)?;
        set_json_key(entries, "pending_upload", Json::Bool(false));
        set_json_key(
            entries,
            "uploaded_utc",
            Json::String(utc_iso_now()),
        );
        set_json_key(
            entries,
            "uploaded_bundle_sha256",
            Json::String(bundle_sha256.to_string()),
        );
        set_json_key(entries, "uploaded_session_id", Json::String(session_id.to_string()));
    }
    atomic_write_json(manifest_path, &value)
}

/// HTTP(S) response from a telemetry endpoint.
pub struct HttpReply {
    pub status: u16,
    pub body: String,
}

/// POST a JSON body with Bearer authentication. Pure `std` for `http://`
/// endpoints; `https://` uses the system `curl` binary as a TLS transport
/// (the production server sits behind nginx/Caddy HTTPS).
pub fn post_json(endpoint: &str, token: &str, body: &str) -> Result<HttpReply> {
    let trimmed = endpoint.trim();
    if trimmed.starts_with("http://") {
        return post_json_http(trimmed, token, body);
    }
    if trimmed.starts_with("https://") {
        return post_json_curl(trimmed, token, body);
    }
    Err(Error::Protocol(format!(
        "unsupported telemetry endpoint '{endpoint}' (expected http:// or https://)"
    )))
}

fn parse_http_url(url: &str) -> Result<(String, String, String)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| Error::Protocol(format!("bad http endpoint '{url}'")))?;
    let (authority, path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(Error::Protocol(format!("bad http endpoint '{url}'")));
    }
    let host_header = authority.to_string();
    let connect_addr = if authority.contains(':') && !authority.ends_with(']') {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    Ok((connect_addr, host_header, path.to_string()))
}

fn post_json_http(endpoint: &str, token: &str, body: &str) -> Result<HttpReply> {
    let (connect_addr, host_header, path) = parse_http_url(endpoint)?;
    let mut stream = TcpStream::connect(&connect_addr)
        .map_err(|e| Error::Io(format!("connect telemetry endpoint {connect_addr}: {e}")))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_header}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| Error::Io(format!("telemetry request write: {e}")))?;
    stream
        .flush()
        .map_err(|e| Error::Io(format!("telemetry request flush: {e}")))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| Error::Io(format!("telemetry response read: {e}")))?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").ok_or_else(|| {
        Error::Protocol("malformed HTTP response from telemetry server".into())
    })?;
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| {
            Error::Protocol(format!("malformed HTTP status line: {status_line:?}"))
        })?;
    let mut chunked = false;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }
    let final_body = if chunked {
        decode_chunked(body)?
    } else {
        body.to_string()
    };
    Ok(HttpReply {
        status,
        body: final_body,
    })
}

fn decode_chunked(body: &str) -> Result<String> {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size_line, after)) = rest.split_once("\r\n") {
        let size_text = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| {
            Error::Protocol(format!("malformed chunk size {size_text:?}"))
        })?;
        if size == 0 {
            break;
        }
        if after.len() < size {
            return Err(Error::Protocol("truncated chunked response".into()));
        }
        out.push_str(&after[..size]);
        rest = after[size..].strip_prefix("\r\n").unwrap_or(&after[size..]);
    }
    Ok(out)
}

fn post_json_curl(endpoint: &str, token: &str, body: &str) -> Result<HttpReply> {
    let mut child = Command::new("curl")
        .arg("--silent")
        .arg("--show-error")
        .arg("--max-time")
        .arg("60")
        .arg("-X")
        .arg("POST")
        .arg("-H")
        .arg(format!("Authorization: Bearer {token}"))
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-H")
        .arg("Accept: application/json")
        .arg("--data-binary")
        .arg("@-")
        .arg("-w")
        .arg("\n%{http_code}")
        .arg(endpoint)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            Error::Io(format!(
                "https telemetry endpoint requires curl (not available): {e}"
            ))
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(body.as_bytes())
            .map_err(|e| Error::Io(format!("curl stdin write: {e}")))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| Error::Io(format!("curl wait: {e}")))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Io(format!(
            "HTTPS telemetry upload failed: {}",
            err.trim()
        )));
    }
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let (body_part, code_raw) = stdout.rsplit_once('\n').ok_or_else(|| {
        Error::Protocol("malformed curl response".into())
    })?;
    let status = code_raw
        .trim()
        .parse::<u16>()
        .map_err(|_| Error::Protocol(format!("bad curl HTTP status {code_raw:?}")))?;
    Ok(HttpReply {
        status,
        body: body_part.to_string(),
    })
}

fn verify_server_ack(
    reply_body: &str,
    bundle_sha256: &str,
    expected_files: &[(String, String)],
) -> Result<String> {
    let value = crate::json::parse(reply_body).map_err(|e| {
        Error::Protocol(format!("invalid telemetry server ack JSON: {e}"))
    })?;
    if value.get("ok") != Some(&Json::Bool(true)) {
        return Err(Error::Protocol(
            "telemetry server ack did not report ok:true".into(),
        ));
    }
    let ack_sha = value
        .get("bundle_sha256")
        .and_then(Json::as_str)
        .ok_or_else(|| Error::Protocol("telemetry server ack missing bundle_sha256".into()))?;
    if !ack_sha.eq_ignore_ascii_case(bundle_sha256) {
        return Err(Error::Protocol(format!(
            "telemetry server SHA-256 mismatch (sent {bundle_sha256}, got {ack_sha})"
        )));
    }
    if let Some(files) = value.get("files").and_then(Json::as_array) {
        let ack_map: BTreeMap<String, String> = files
            .iter()
            .filter_map(|entry| {
                let name = entry.get("name")?.as_str()?.to_string();
                let sha = entry.get("sha256")?.as_str()?.to_string();
                Some((name, sha))
            })
            .collect();
        for (name, sha) in expected_files {
            match ack_map.get(name) {
                Some(got) if got.eq_ignore_ascii_case(sha) => {}
                Some(got) => {
                    return Err(Error::Protocol(format!(
                        "telemetry server file SHA-256 mismatch for {name}: sent {sha}, got {got}"
                    )))
                }
                None => {
                    return Err(Error::Protocol(format!(
                        "telemetry server ack missing file {name}"
                    )))
                }
            }
        }
    }
    let session_id = value
        .get("session_id")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    Ok(session_id)
}

/// Scan `sessions_dir` for `pending_upload: true` manifests and sync them.
/// Fully offline-resilient: failed uploads stay pending for the next run.
pub fn sync_sessions(
    sessions_dir: &Path,
    endpoint: &str,
    token: &str,
    dry_run: bool,
    include_raw_vin: bool,
) -> Result<SyncReport> {
    let manifests = find_manifests(sessions_dir)?;
    let mut report = SyncReport {
        sessions_dir: sessions_dir.to_string_lossy().into_owned(),
        endpoint: endpoint.to_string(),
        dry_run,
        include_raw_vin,
        scanned_manifests: manifests.len(),
        ..SyncReport::default()
    };
    for manifest_path in manifests {
        let manifest_text = match fs::read_to_string(&manifest_path) {
            Ok(text) => text,
            Err(err) => {
                report.failed += 1;
                report.entries.push(SyncEntry {
                    manifest: manifest_path.to_string_lossy().into_owned(),
                    session_id: String::new(),
                    status: "failed".into(),
                    bundle_sha256: None,
                    bundle_bytes: 0,
                    files: Vec::new(),
                    vin_redacted: false,
                    vin_anonymized: None,
                    vin_sha256: None,
                    error: Some(format!("read manifest: {err}")),
                });
                continue;
            }
        };
        let manifest_value = match crate::json::parse(&manifest_text) {
            Ok(value) => value,
            Err(err) => {
                report.failed += 1;
                report.entries.push(SyncEntry {
                    manifest: manifest_path.to_string_lossy().into_owned(),
                    session_id: String::new(),
                    status: "failed".into(),
                    bundle_sha256: None,
                    bundle_bytes: 0,
                    files: Vec::new(),
                    vin_redacted: false,
                    vin_anonymized: None,
                    vin_sha256: None,
                    error: Some(format!("invalid manifest JSON: {err}")),
                });
                continue;
            }
        };
        if !manifest_pending_upload(&manifest_value) {
            continue;
        }
        report.pending_manifests += 1;
        let (_, stem) = manifest_dir_and_stem(&manifest_path);
        match prepare_bundle(&manifest_path, include_raw_vin) {
            Ok(prepared) => {
                let bytes = prepared.body.len();
                let sha = sha256_hex(prepared.body.as_bytes());
                let file_names: Vec<String> =
                    prepared.files.iter().map(|(n, _)| n.clone()).collect();
                let expected_files: Vec<(String, String)> = prepared
                    .files
                    .iter()
                    .map(|(n, content)| (n.clone(), sha256_hex(content.as_bytes())))
                    .collect();
                if bytes > MAX_BUNDLE_BYTES {
                    report.failed += 1;
                    report.entries.push(SyncEntry {
                        manifest: manifest_path.to_string_lossy().into_owned(),
                        session_id: prepared.session_id,
                        status: "failed".into(),
                        bundle_sha256: Some(sha),
                        bundle_bytes: bytes,
                        files: file_names,
                        vin_redacted: prepared.vin_redacted,
                        vin_anonymized: prepared.vin_anonymized,
                        vin_sha256: prepared.vin_sha256,
                        error: Some(format!(
                            "bundle size {bytes} exceeds server cap {MAX_BUNDLE_BYTES} bytes"
                        )),
                    });
                    continue;
                }
                if dry_run {
                    report.dry_run_count += 1;
                    report.entries.push(SyncEntry {
                        manifest: manifest_path.to_string_lossy().into_owned(),
                        session_id: prepared.session_id,
                        status: "dry_run".into(),
                        bundle_sha256: Some(sha),
                        bundle_bytes: bytes,
                        files: file_names,
                        vin_redacted: prepared.vin_redacted,
                        vin_anonymized: prepared.vin_anonymized,
                        vin_sha256: prepared.vin_sha256,
                        error: None,
                    });
                    continue;
                }
                match post_json(endpoint, token, &prepared.body) {
                    Ok(reply) if (200..300).contains(&reply.status) => {
                        match verify_server_ack(&reply.body, &sha, &expected_files) {
                            Ok(ack_session) => {
                                let uploaded_session = if ack_session.is_empty() {
                                    prepared.session_id.clone()
                                } else {
                                    ack_session
                                };
                                if let Err(err) = mark_manifest_uploaded(
                                    &manifest_path,
                                    &sha,
                                    &uploaded_session,
                                ) {
                                    report.failed += 1;
                                    report.entries.push(SyncEntry {
                                        manifest: manifest_path
                                            .to_string_lossy()
                                            .into_owned(),
                                        session_id: prepared.session_id,
                                        status: "failed".into(),
                                        bundle_sha256: Some(sha),
                                        bundle_bytes: bytes,
                                        files: file_names,
                                        vin_redacted: prepared.vin_redacted,
                                        vin_anonymized: prepared.vin_anonymized,
                                        vin_sha256: prepared.vin_sha256,
                                        error: Some(format!(
                                            "server accepted bundle but local pending_upload flip failed: {err}"
                                        )),
                                    });
                                } else {
                                    report.uploaded += 1;
                                    report.entries.push(SyncEntry {
                                        manifest: manifest_path
                                            .to_string_lossy()
                                            .into_owned(),
                                        session_id: prepared.session_id,
                                        status: "uploaded".into(),
                                        bundle_sha256: Some(sha),
                                        bundle_bytes: bytes,
                                        files: file_names,
                                        vin_redacted: prepared.vin_redacted,
                                        vin_anonymized: prepared.vin_anonymized,
                                        vin_sha256: prepared.vin_sha256,
                                        error: None,
                                    });
                                }
                            }
                            Err(err) => {
                                report.failed += 1;
                                report.entries.push(SyncEntry {
                                    manifest: manifest_path.to_string_lossy().into_owned(),
                                    session_id: prepared.session_id,
                                    status: "failed".into(),
                                    bundle_sha256: Some(sha),
                                    bundle_bytes: bytes,
                                    files: file_names,
                                    vin_redacted: prepared.vin_redacted,
                                    vin_anonymized: prepared.vin_anonymized,
                                    vin_sha256: prepared.vin_sha256,
                                    error: Some(err.to_string()),
                                });
                            }
                        }
                    }
                    Ok(reply) => {
                        report.failed += 1;
                        report.entries.push(SyncEntry {
                            manifest: manifest_path.to_string_lossy().into_owned(),
                            session_id: prepared.session_id,
                            status: "failed".into(),
                            bundle_sha256: Some(sha),
                            bundle_bytes: bytes,
                            files: file_names,
                            vin_redacted: prepared.vin_redacted,
                            vin_anonymized: prepared.vin_anonymized,
                            vin_sha256: prepared.vin_sha256,
                            error: Some(format!(
                                "telemetry server HTTP {}: {}",
                                reply.status,
                                reply.body.trim()
                            )),
                        });
                    }
                    Err(err) => {
                        report.failed += 1;
                        report.entries.push(SyncEntry {
                            manifest: manifest_path.to_string_lossy().into_owned(),
                            session_id: prepared.session_id,
                            status: "failed".into(),
                            bundle_sha256: Some(sha),
                            bundle_bytes: bytes,
                            files: file_names,
                            vin_redacted: prepared.vin_redacted,
                            vin_anonymized: prepared.vin_anonymized,
                            vin_sha256: prepared.vin_sha256,
                            error: Some(err.to_string()),
                        });
                    }
                }
            }
            Err(err) => {
                report.failed += 1;
                report.entries.push(SyncEntry {
                    manifest: manifest_path.to_string_lossy().into_owned(),
                    session_id: stem,
                    status: "failed".into(),
                    bundle_sha256: None,
                    bundle_bytes: 0,
                    files: Vec::new(),
                    vin_redacted: false,
                    vin_anonymized: None,
                    vin_sha256: None,
                    error: Some(err.to_string()),
                });
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    static TEST_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    fn tmp_dir(tag: &str) -> PathBuf {
        let seq = TEST_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-telemetry-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bytes_hex_spaced(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn write_sample_session(dir: &Path, vin: &str, pending: bool) -> PathBuf {
        let date = "2026-12-28";
        let stem = format!("{date}_{vin}");
        let vin_bytes = vin.as_bytes();
        let total = 3 + vin_bytes.len();
        let ff = format!(
            "10 {:02X} 62 F1 90 {:02X} {:02X} {:02X}",
            total, vin_bytes[0], vin_bytes[1], vin_bytes[2]
        );
        let cf1 = format!(
            "21 {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X}",
            vin_bytes[3],
            vin_bytes[4],
            vin_bytes[5],
            vin_bytes[6],
            vin_bytes[7],
            vin_bytes[8],
            vin_bytes[9]
        );
        let cf2 = format!(
            "22 {:02X} {:02X} {:02X} {:02X} {:02X} {:02X} {:02X}",
            vin_bytes[10],
            vin_bytes[11],
            vin_bytes[12],
            vin_bytes[13],
            vin_bytes[14],
            vin_bytes[15],
            vin_bytes[16]
        );
        let frames = format!(
            "{{\"ts_ms\":1,\"ts\":\"1.000001\",\"event\":\"session\",\"mode\":\"real\",\"iface\":\"can0\",\"vin\":\"{vin}\",\"vehicle_verified\":false}}\n\
{{\"ts_ms\":10,\"ts_us\":10,\"dir\":\"tx\",\"id\":\"0x7E0\",\"can_id\":\"0x7E0\",\"extended\":false,\"is_ext\":false,\"data\":\"03 22 F1 90\",\"data_hex\":\"0322F190\",\"service\":\"0x22\",\"service_name\":\"ReadDataByIdentifier\",\"vehicle_verified\":false}}\n\
{{\"ts_ms\":11,\"ts_us\":11,\"dir\":\"rx\",\"id\":\"0x7E8\",\"can_id\":\"0x7E8\",\"extended\":false,\"is_ext\":false,\"data\":\"{ff}\",\"data_hex\":\"{}\",\"service\":\"0x62\",\"service_name\":\"ReadDataByIdentifier\",\"vehicle_verified\":false}}\n\
{{\"ts_ms\":12,\"ts_us\":12,\"dir\":\"rx\",\"id\":\"0x7E8\",\"can_id\":\"0x7E8\",\"extended\":false,\"is_ext\":false,\"data\":\"{cf1}\",\"data_hex\":\"{}\",\"vehicle_verified\":false}}\n\
{{\"ts_ms\":13,\"ts_us\":13,\"dir\":\"rx\",\"id\":\"0x7E8\",\"can_id\":\"0x7E8\",\"extended\":false,\"is_ext\":false,\"data\":\"{cf2}\",\"data_hex\":\"{}\",\"vehicle_verified\":false}}\n",
            ff.replace(' ', ""),
            cf1.replace(' ', ""),
            cf2.replace(' ', ""),
        );
        let candump = format!(
            "(1.000010) can0 7E0#0322F190\n(1.000011) can0 7E8#{}#{}\n",
            ff.replace(' ', ""),
            cf1.replace(' ', "")
        );
        let frames_name = format!("{stem}.jsonl");
        let candump_name = format!("{stem}.candump");
        let frames_path = dir.join(&frames_name);
        let candump_path = dir.join(&candump_name);
        fs::write(&frames_path, &frames).unwrap();
        fs::write(&candump_path, &candump).unwrap();
        let manifest = Json::Object(vec![
            ("schema_version".into(), Json::Number(1.0)),
            ("session_id".into(), Json::String(stem.clone())),
            ("stem".into(), Json::String(stem.clone())),
            ("date".into(), Json::String(date.into())),
            ("adapter".into(), Json::String("elm327".into())),
            ("protocol".into(), Json::String("CAN 500 kbps UDS/ISO-TP".into())),
            ("os".into(), Json::String("linux".into())),
            ("openlaunch_version".into(), Json::String("0.1.0".into())),
            ("vin".into(), Json::String(vin.to_string())),
            ("frames_jsonl".into(), Json::String(frames_name)),
            ("session_file".into(), Json::String(stem.clone() + ".jsonl")),
            ("candump".into(), Json::String(candump_name)),
            ("raw_candump".into(), Json::String(stem.clone() + ".candump")),
            (
                "sha256".into(),
                Json::String(sha256_hex(frames.as_bytes())),
            ),
            (
                "frames_sha256".into(),
                Json::String(sha256_hex(frames.as_bytes())),
            ),
            (
                "candump_sha256".into(),
                Json::String(sha256_hex(candump.as_bytes())),
            ),
            ("pending_upload".into(), Json::Bool(pending)),
            ("vehicle_verified".into(), Json::Bool(false)),
        ]);
        let manifest_path = dir.join(format!("{stem}.manifest.json"));
        fs::write(
            &manifest_path,
            format!("{}\n", crate::json::stringify(&manifest)),
        )
        .unwrap();
        manifest_path
    }

    #[derive(Clone, Debug)]
    struct MockRequest {
        auth: String,
        body: String,
    }

    fn spawn_mock_server(
        token: &str,
        connections: usize,
        ack_mismatch: bool,
    ) -> (String, Arc<Mutex<Vec<MockRequest>>>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let token = token.to_string();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let requests_thread = Arc::clone(&requests);
        let handle = std::thread::spawn(move || {
            for _ in 0..connections {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut raw: Vec<u8> = Vec::new();
                let mut buf = [0u8; 4096];
                let mut header_end: Option<usize> = None;
                let mut content_length = 0usize;
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw
                            .windows(4)
                            .position(|window| window == b"\r\n\r\n")
                        {
                            header_end = Some(pos + 4);
                            let head = String::from_utf8_lossy(&raw[..pos]).to_string();
                            content_length = head
                                .lines()
                                .find_map(|line| {
                                    let (name, value) = line.split_once(':')?;
                                    if name.trim().eq_ignore_ascii_case("content-length") {
                                        value.trim().parse::<usize>().ok()
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                        }
                    }
                    if let Some(start) = header_end {
                        if raw.len() >= start + content_length {
                            break;
                        }
                    }
                }
                let header_end = header_end.unwrap_or(0);
                let head = String::from_utf8_lossy(&raw[..header_end.saturating_sub(4)])
                    .to_string();
                let content_length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.trim().eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let body_bytes = &raw[header_end..(header_end + content_length).min(raw.len())];
                let body = String::from_utf8_lossy(body_bytes).to_string();
                let auth = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.trim().eq_ignore_ascii_case("authorization") {
                            Some(value.trim().to_string())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default();
                requests_thread.lock().unwrap().push(MockRequest {
                    auth: auth.clone(),
                    body: body.clone(),
                });
                let parsed = crate::json::parse(&body).unwrap_or(Json::Null);
                let mut response_files: Vec<Json> = Vec::new();
                if let Some(files) = parsed.get("files").and_then(Json::as_array) {
                    for file in files {
                        let name = file.get("name").and_then(Json::as_str).unwrap_or("");
                        let sha = file.get("sha256").and_then(Json::as_str).unwrap_or("");
                        response_files.push(Json::Object(vec![
                            ("name".into(), Json::String(name.to_string())),
                            ("sha256".into(), Json::String(sha.to_string())),
                        ]));
                    }
                }
                let bundle_sha = if ack_mismatch {
                    "0".repeat(64)
                } else {
                    sha256_hex(body.as_bytes())
                };
                let session_id = parsed
                    .get("session_id")
                    .and_then(Json::as_str)
                    .unwrap_or("session")
                    .to_string();
                let ok = auth == format!("Bearer {token}");
                let ack = Json::Object(vec![
                    ("ok".into(), Json::Bool(ok)),
                    ("bundle_sha256".into(), Json::String(bundle_sha)),
                    ("session_id".into(), Json::String(session_id)),
                    ("files".into(), Json::Array(response_files)),
                ]);
                let ack_body = crate::json::stringify(&ack);
                let status = if ok { "200 OK" } else { "401 Unauthorized" };
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ack_body}",
                    ack_body.len()
                );
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}/api/v1/sessions"), requests, handle)
    }

    #[test]
    fn sync_redacts_vin_by_default_and_flips_pending_after_ack() {
        let dir = tmp_dir("redact");
        let sessions = dir.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let vin = "ZFA35600006123456";
        let manifest = write_sample_session(&sessions, vin, true);
        // A non-pending manifest must be skipped without network activity.
        let _ = write_sample_session(&sessions, "VF112345678901234", false);
        let (endpoint, requests, handle) = spawn_mock_server("secret-token", 1, false);
        let report = sync_sessions(
            &sessions,
            &endpoint,
            "secret-token",
            false,
            false,
        )
        .expect("sync");
        handle.join().unwrap();
        assert!(report.ok());
        assert_eq!(report.pending_manifests, 1);
        assert_eq!(report.uploaded, 1);
        assert_eq!(report.failed, 0);
        let entry = &report.entries[0];
        assert!(entry.vin_redacted);
        assert_eq!(entry.vin_anonymized.as_deref(), Some(&vin[..10]));
        assert_eq!(
            entry.vin_sha256.as_deref(),
            Some(sha256_hex(vin.as_bytes()).as_str())
        );
        let reqs = requests.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].auth, "Bearer secret-token");
        let uploaded = &reqs[0].body;
        assert!(!uploaded.contains(vin), "raw VIN leaked in upload: {uploaded}");
        assert!(!uploaded.contains(&bytes_hex_spaced(vin.as_bytes())));
        assert!(!uploaded.contains(&hex_compact_bytes(vin.as_bytes())));
        assert!(uploaded.contains(&vin[..10]));
        assert!(uploaded.contains(&sha256_hex(vin.as_bytes())));
        assert!(uploaded.contains("\"vin_redacted\":true"));
        drop(reqs);

        // Local manifest is flipped to pending_upload:false with ack hash.
        let manifest_text = fs::read_to_string(&manifest).unwrap();
        let manifest_value = crate::json::parse(&manifest_text).unwrap();
        assert_eq!(
            manifest_value.get("pending_upload"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            manifest_value.get("uploaded_bundle_sha256").and_then(Json::as_str),
            entry.bundle_sha256.as_deref()
        );
        // Local raw frames remain untouched (only the upload is anonymized).
        let frames_local =
            fs::read_to_string(sessions.join(format!("2026-12-28_{vin}.jsonl"))).unwrap();
        assert!(frames_local.contains(vin));
        // Second sync has nothing pending and opens no connection.
        let report2 = sync_sessions(
            &sessions,
            &endpoint,
            "secret-token",
            false,
            false,
        )
        .expect("second sync");
        assert_eq!(report2.uploaded, 0);
        assert_eq!(report2.pending_manifests, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_include_raw_vin_uploads_raw_vin_only_when_explicit() {
        let dir = tmp_dir("rawvin");
        let sessions = dir.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let vin = "VF112345678901234";
        let _manifest = write_sample_session(&sessions, vin, true);
        let (endpoint, requests, handle) = spawn_mock_server("tok", 1, false);
        let report =
            sync_sessions(&sessions, &endpoint, "tok", false, true).expect("sync raw");
        handle.join().unwrap();
        assert_eq!(report.uploaded, 1);
        assert!(!report.entries[0].vin_redacted);
        let reqs = requests.lock().unwrap();
        assert!(reqs[0].body.contains(vin));
        assert!(reqs[0].body.contains("\"raw_vin_included\":true"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_fails_closed_on_ack_mismatch_and_offline_keeps_queue() {
        assert_eq!(MAX_BUNDLE_BYTES, 20 * 1024 * 1024);
        let dir = tmp_dir("failclosed");
        let sessions = dir.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let vin = "ZFA35600006123456";
        let manifest = write_sample_session(&sessions, vin, true);
        let (endpoint, _requests, handle) = spawn_mock_server("tok", 1, true);
        let report = sync_sessions(&sessions, &endpoint, "tok", false, false)
            .expect("sync mismatch");
        handle.join().unwrap();
        assert_eq!(report.uploaded, 0);
        assert_eq!(report.failed, 1);
        assert!(report.entries[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("SHA-256 mismatch"));
        let manifest_value =
            crate::json::parse(&fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(
            manifest_value.get("pending_upload"),
            Some(&Json::Bool(true))
        );

        // Offline/unreachable endpoint also keeps the session queued.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_addr = listener.local_addr().unwrap();
        drop(listener);
        let offline_endpoint = format!("http://{dead_addr}/api/v1/sessions");
        let offline = sync_sessions(&sessions, &offline_endpoint, "tok", false, false)
            .expect("offline sync report");
        assert_eq!(offline.uploaded, 0);
        assert_eq!(offline.failed, 1);
        assert!(offline.entries[0].error.is_some());
        let manifest_value =
            crate::json::parse(&fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(
            manifest_value.get("pending_upload"),
            Some(&Json::Bool(true))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_dry_run_reports_without_upload_or_manifest_flip() {
        let dir = tmp_dir("dryrun");
        let sessions = dir.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let vin = "ZFA35600006123456";
        let manifest = write_sample_session(&sessions, vin, true);
        let report = sync_sessions(
            &sessions,
            "http://127.0.0.1:1/api/v1/sessions",
            "",
            true,
            false,
        )
        .expect("dry run");
        assert!(report.ok());
        assert_eq!(report.dry_run_count, 1);
        assert_eq!(report.uploaded, 0);
        assert!(report.entries[0].vin_redacted);
        assert_eq!(report.entries[0].status, "dry_run");
        let manifest_value =
            crate::json::parse(&fs::read_to_string(&manifest).unwrap()).unwrap();
        assert_eq!(
            manifest_value.get("pending_upload"),
            Some(&Json::Bool(true))
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
