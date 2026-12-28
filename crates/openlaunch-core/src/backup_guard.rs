//! Mandatory Read-Before-Write backup and rollback guard for UDS `0x2E`
//! (`WriteDataByIdentifier`) operations.
//!
//! The guard wraps [`crate::uds::UdsClient`] over any [`crate::transport::Transport`]
//! and enforces four steps before a value can change on an ECU:
//!
//! 1. The current DID value is read with `0x22` (`ReadDataByIdentifier`).
//!    Any timeout/NRC/transport error aborts before a backup is created or a
//!    single `0x2E` frame reaches the bus.
//! 2. An atomic JSON backup file is written (temp file + fsync + rename) into
//!    `backup_dir`. It records the old/new values as hex, ECU/brand metadata,
//!    a SHA-256 checksum over the canonical record body, `vehicle_verified:
//!    false`, and `source: "read-before-write"`.
//! 3. The new value is written with `0x2E`.
//! 4. The DID is read back with `0x22` and compared with the requested value.
//!
//! [`rollback_from_file`] validates the backup checksum and fields, re-reads
//! the DID, writes the old value back, and verifies it with another readback.
//! [`crate::transport::SafetyMode::RealReadOnly`] is checked before any bus
//! traffic or disk activity, so real-vehicle read-only mode never writes a
//! backup or a `0x2E` frame.

use crate::json::Json;
use crate::transport::{Error, Result, Transport};
use crate::uds::UdsClient;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Current backup JSON schema version.
pub const BACKUP_VERSION: u32 = 1;
/// Fixed provenance marker stored in every read-before-write backup.
pub const SOURCE_READ_BEFORE_WRITE: &str = "read-before-write";

const RECORD_FIELDS: &[&str] = &[
    "version",
    "created_utc",
    "brand",
    "ecu_name",
    "ecu_index",
    "request_id",
    "vin",
    "did",
    "old_hex",
    "new_hex",
    "sha256",
    "vehicle_verified",
    "source",
];

/// Caller-supplied ECU/vehicle metadata for a backup record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupMeta {
    pub brand: String,
    pub ecu_name: String,
    pub ecu_index: u32,
    pub vin: String,
}

impl BackupMeta {
    pub fn new(
        brand: impl Into<String>,
        ecu_name: impl Into<String>,
        ecu_index: u32,
        vin: impl Into<String>,
    ) -> Self {
        BackupMeta {
            brand: brand.into(),
            ecu_name: ecu_name.into(),
            ecu_index,
            vin: vin.into(),
        }
    }
}

impl Default for BackupMeta {
    fn default() -> Self {
        BackupMeta {
            brand: "unknown".to_string(),
            ecu_name: "unknown".to_string(),
            ecu_index: 0,
            vin: String::new(),
        }
    }
}

/// A persisted read-before-write backup record.
///
/// The `sha256` field is the SHA-256 of the canonical JSON object containing
/// every field except `sha256` itself. Any edit to the stored values or
/// metadata invalidates the checksum and makes [`rollback_from_file`] refuse
/// the file before it puts a frame on the bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupRecord {
    pub version: u32,
    /// Unix timestamp in seconds (UTC).
    pub created_utc: u64,
    pub brand: String,
    pub ecu_name: String,
    pub ecu_index: u32,
    pub request_id: u32,
    pub vin: String,
    pub did: u16,
    pub old_hex: String,
    pub new_hex: String,
    /// Lowercase hex SHA-256 checksum over the canonical record body.
    pub sha256: String,
    /// Always `false`: software backups are never vehicle-verified claims.
    pub vehicle_verified: bool,
    pub source: String,
    /// Location of the JSON file on disk (not serialized into the JSON body).
    pub backup_path: Option<PathBuf>,
}

impl BackupRecord {
    /// Unix creation timestamp in seconds (alias for `created_utc`).
    pub fn timestamp(&self) -> u64 {
        self.created_utc
    }

    /// Hex SHA-256 checksum (alias for `sha256`).
    pub fn checksum_hex(&self) -> &str {
        &self.sha256
    }

    /// Decode the previous DID bytes from `old_hex`.
    pub fn old_bytes(&self) -> Result<Vec<u8>> {
        decode_hex(&self.old_hex, "old_hex")
    }

    /// Decode the intended new DID bytes from `new_hex`.
    pub fn new_bytes(&self) -> Result<Vec<u8>> {
        decode_hex(&self.new_hex, "new_hex")
    }

    fn body_fields(&self) -> Vec<(String, Json)> {
        vec![
            ("version".into(), Json::Number(self.version as f64)),
            (
                "created_utc".into(),
                Json::Number(self.created_utc as f64),
            ),
            ("brand".into(), Json::String(self.brand.clone())),
            ("ecu_name".into(), Json::String(self.ecu_name.clone())),
            ("ecu_index".into(), Json::Number(self.ecu_index as f64)),
            (
                "request_id".into(),
                Json::Number(self.request_id as f64),
            ),
            ("vin".into(), Json::String(self.vin.clone())),
            ("did".into(), Json::Number(self.did as f64)),
            ("old_hex".into(), Json::String(self.old_hex.clone())),
            ("new_hex".into(), Json::String(self.new_hex.clone())),
            (
                "vehicle_verified".into(),
                Json::Bool(self.vehicle_verified),
            ),
            ("source".into(), Json::String(self.source.clone())),
        ]
    }

    /// Compute the SHA-256 checksum over the canonical body of this record.
    pub fn compute_checksum(&self) -> String {
        let body = crate::json::stringify(&Json::Object(self.body_fields()));
        sha256_hex(body.as_bytes())
    }

    /// Serialize this record to deterministic compact JSON.
    pub fn to_json(&self) -> String {
        let mut fields = self.body_fields();
        fields.push(("sha256".into(), Json::String(self.sha256.clone())));
        crate::json::stringify(&Json::Object(fields))
    }

    /// Parse and validate a backup record from JSON text.
    pub fn from_json(input: &str) -> Result<Self> {
        let value = crate::json::parse(input)?;
        let obj = value
            .as_object()
            .ok_or_else(|| Error::Protocol("backup JSON root must be an object".into()))?;
        let mut seen = HashSet::new();
        for (key, _) in obj {
            if !seen.insert(key.as_str()) {
                return Err(Error::Protocol(format!(
                    "duplicate backup JSON field '{key}'"
                )));
            }
            if !RECORD_FIELDS.contains(&key.as_str()) {
                return Err(Error::Protocol(format!(
                    "unknown backup JSON field '{key}'"
                )));
            }
        }
        let did_wide = u32_field(obj, "did")?;
        let did = u16::try_from(did_wide).map_err(|_| {
            Error::Protocol(format!(
                "backup JSON field 'did' out of range: 0x{did_wide:X}"
            ))
        })?;
        let record = BackupRecord {
            version: u32_field(obj, "version")?,
            created_utc: u64_field(obj, "created_utc")?,
            brand: string_field(obj, "brand")?.to_string(),
            ecu_name: string_field(obj, "ecu_name")?.to_string(),
            ecu_index: u32_field(obj, "ecu_index")?,
            request_id: u32_field(obj, "request_id")?,
            vin: string_field(obj, "vin")?.to_string(),
            did,
            old_hex: string_field(obj, "old_hex")?.to_string(),
            new_hex: string_field(obj, "new_hex")?.to_string(),
            sha256: string_field(obj, "sha256")?.to_string(),
            vehicle_verified: bool_field(obj, "vehicle_verified")?,
            source: string_field(obj, "source")?.to_string(),
            backup_path: None,
        };
        record.validate()?;
        Ok(record)
    }

    /// Read, parse and validate a backup record from a JSON file.
    pub fn from_file(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read backup {}: {e}", path.display())))?;
        match Self::from_json(&text) {
            Ok(record) => Ok(record),
            Err(Error::Protocol(message)) => Err(Error::Protocol(format!(
                "backup {}: {message}",
                path.display()
            ))),
            Err(other) => Err(other),
        }
    }

    /// Validate schema version, provenance, fields, hex payloads and checksum.
    pub fn validate(&self) -> Result<()> {
        if self.version != BACKUP_VERSION {
            return Err(Error::Protocol(format!(
                "unsupported backup version {} (expected {BACKUP_VERSION})",
                self.version
            )));
        }
        if self.vehicle_verified {
            return Err(Error::Protocol(
                "backup record has vehicle_verified=true; read-before-write backups must stay vehicle_verified=false".into(),
            ));
        }
        if self.source != SOURCE_READ_BEFORE_WRITE {
            return Err(Error::Protocol(format!(
                "unexpected backup source '{}' (expected '{SOURCE_READ_BEFORE_WRITE}')",
                self.source
            )));
        }
        if self.request_id == 0 || self.request_id > 0x1FFF_FFFF {
            return Err(Error::Protocol(format!(
                "invalid backup request_id 0x{:X}",
                self.request_id
            )));
        }
        self.old_bytes()?;
        self.new_bytes()?;
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Protocol(
                "backup sha256 field must be 64 hex characters".into(),
            ));
        }
        let computed = self.compute_checksum();
        if self.sha256 != computed {
            return Err(Error::Protocol(format!(
                "backup checksum mismatch (stored {}, computed {computed})",
                self.sha256
            )));
        }
        Ok(())
    }
}

fn ensure_write_allowed<T: Transport>(client: &UdsClient<T>) -> Result<()> {
    let mode = client.mode();
    if !mode.allows(0x2E) {
        return Err(Error::Blocked(format!(
            "service 0x2E is blocked in {mode:?} mode; RealWrite requires an explicit backup-guarded 0x2E write and blocks unbacked write/control services (0x11/0x28/0x2F/0x31/0x85); backup guard refused before any bus frame or backup file"
        )));
    }
    Ok(())
}

fn normalize_vin(vin: &str) -> String {
    vin.trim().to_ascii_uppercase()
}

/// Verify that a backup record belongs to the live vehicle before rollback.
///
/// An empty or `unknown` stored VIN carries no identity claim and is allowed.
/// Otherwise the live VIN must be present, non-empty and equal to the stored
/// VIN ignoring case and surrounding whitespace; failures return
/// [`Error::Blocked`] before any `0x2E` rollback frame is sent.
pub fn verify_rollback_vin(record: &BackupRecord, live_vin: Option<&str>) -> Result<()> {
    let stored = normalize_vin(&record.vin);
    if stored.is_empty() || stored == "UNKNOWN" {
        return Ok(());
    }
    let Some(live) = live_vin.map(normalize_vin) else {
        return Err(Error::Blocked(format!(
            "rollback VIN verification failed: cannot verify stored VIN {stored} because live VIN is missing or unreadable"
        )));
    };
    if live.is_empty() {
        return Err(Error::Blocked(format!(
            "rollback VIN verification failed: cannot verify stored VIN {stored} because live VIN is missing or unreadable"
        )));
    }
    if live != stored {
        return Err(Error::Blocked(format!(
            "rollback VIN mismatch: backup stored {stored} but live vehicle VIN is {live}; refusing rollback"
        )));
    }
    Ok(())
}

/// Phase 1+2 of the read-before-write guard: read the current DID value with
/// `0x22` and atomically persist the SHA-256 JSON backup in `backup_dir`.
///
/// Returns the validated backup record while leaving any subsequent write /
/// token-submission steps to the caller. Used by multi-step flows (e.g. SFD2
/// token submission followed by `0x2E`) that need the backup on disk before
/// ANY write-class frame reaches the bus. Refuses in modes that do not allow
/// `0x2E` (RealReadOnly/RealClearDtc) before any read, backup or frame.
pub fn write_backup_record_for_did<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    did: u16,
    new_data: &[u8],
    backup_dir: &Path,
    meta: BackupMeta,
) -> Result<BackupRecord> {
    ensure_write_allowed(client)?;
    if client.mode() == crate::transport::SafetyMode::RealWrite {
        client.enforce_write_preflight()?;
    }

    // 1) Mandatory read-before-write. On failure no backup or write happens.
    let old_data = client.read_did(request_id, did)?;

    let mut record = BackupRecord {
        version: BACKUP_VERSION,
        created_utc: unix_timestamp_secs(),
        brand: meta.brand,
        ecu_name: meta.ecu_name,
        ecu_index: meta.ecu_index,
        request_id,
        vin: meta.vin,
        did,
        old_hex: encode_hex(&old_data),
        new_hex: encode_hex(new_data),
        sha256: String::new(),
        vehicle_verified: false,
        source: SOURCE_READ_BEFORE_WRITE.to_string(),
        backup_path: None,
    };
    record.sha256 = record.compute_checksum();

    // 2) Atomic backup persistence. If this fails we abort before any 0x2E.
    let stem = backup_stem(&record);
    let path = write_backup_atomic(backup_dir, &stem, &record.to_json())?;
    record.backup_path = Some(path);
    Ok(record)
}

/// Mandatory read-before-write transaction for a UDS DID.
///
/// Steps: (1) `0x22` read of the current value, (2) atomic JSON backup in
/// `backup_dir`, (3) `0x2E` write of `new_data`, (4) `0x22` readback
/// verification via [`verify_after_write`]. Any failure in steps 1 or 2
/// guarantees zero `0x2E` frames on the wire. A failure in step 3 or 4 leaves
/// the backup on disk. In `RealReadOnly` mode the guard returns
/// [`Error::Blocked`] before reading, creating a backup, or sending a frame.
pub fn backup_write_did<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    did: u16,
    new_data: &[u8],
    backup_dir: &Path,
    meta: BackupMeta,
) -> Result<BackupRecord> {
    let record = write_backup_record_for_did(client, request_id, did, new_data, backup_dir, meta)?;
    let path = record.backup_path.clone().unwrap_or_default();

    // 3) Write. On failure the error propagates and the backup remains.
    client.write_did(request_id, did, new_data)?;

    // 4) Readback verification. Preserve the backup on mismatch/failure.
    if let Err(e) = verify_after_write(client, request_id, did, new_data) {
        return Err(Error::Protocol(format!(
            "post-write verification failed for DID 0x{did:04X}: {e}; backup preserved at {}",
            path.display()
        )));
    }

    Ok(record)
}

/// Read a DID back with `0x22` and verify it equals `expected`.
pub fn verify_after_write<T: Transport>(
    client: &mut UdsClient<T>,
    request_id: u32,
    did: u16,
    expected: &[u8],
) -> Result<()> {
    let actual = client.read_did(request_id, did)?;
    if actual != expected {
        return Err(Error::Protocol(format!(
            "write verification mismatch for DID 0x{did:04X}: expected {}, got {}",
            encode_hex(expected),
            encode_hex(&actual)
        )));
    }
    Ok(())
}

/// Restore the previous DID value from a validated backup JSON file.
///
/// Refuses the file before any wire frame if it is missing, malformed, has
/// unexpected fields, or fails SHA-256/field validation. In `RealReadOnly`
/// mode it returns [`Error::Blocked`] with zero frames sent. Otherwise it
/// pre-reads the DID with `0x22`, writes `old_hex` with `0x2E`, and verifies
/// the old value with a final `0x22` readback.
pub fn rollback_from_file<T: Transport>(
    client: &mut UdsClient<T>,
    path: &Path,
) -> Result<BackupRecord> {
    ensure_write_allowed(client)?;
    if client.mode() == crate::transport::SafetyMode::RealWrite {
        client.enforce_write_preflight()?;
    }
    let mut record = BackupRecord::from_file(path)?;
    record.backup_path = Some(path.to_path_buf());
    let old_data = record.old_bytes()?;

    // Safety pre-read: do not attempt a write if the target DID is unreachable.
    client.read_did(record.request_id, record.did)?;

    client.write_did(record.request_id, record.did, &old_data)?;

    if let Err(e) = verify_after_write(client, record.request_id, record.did, &old_data) {
        return Err(Error::Protocol(format!(
            "rollback verification failed for backup {}: {e}",
            path.display()
        )));
    }
    Ok(record)
}

/// List `.json` backup files in `dir`, sorted by path. A missing directory
/// yields an empty list; other I/O failures are returned as errors.
pub fn list_backups(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(Error::Io(format!(
                "read backup dir {}: {e}",
                dir.display()
            )))
        }
    };
    let mut backups = Vec::new();
    for entry in entries {
        let entry = entry
            .map_err(|e| Error::Io(format!("read backup dir {}: {e}", dir.display())))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
            if ext.eq_ignore_ascii_case("json") {
                backups.push(path);
            }
        }
    }
    backups.sort();
    Ok(backups)
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn backup_stem(record: &BackupRecord) -> String {
    let source = if record.vin.trim().is_empty() {
        record.brand.as_str()
    } else {
        record.vin.as_str()
    };
    format!(
        "{}_ecu{}_did{:04x}_{}",
        sanitize_component(source),
        record.ecu_index,
        record.did,
        record.created_utc
    )
}

fn sanitize_component(value: &str) -> String {
    let cleaned: String = value
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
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

fn write_backup_atomic(dir: &Path, stem: &str, json: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir)
        .map_err(|e| Error::Io(format!("create backup dir {}: {e}", dir.display())))?;
    let mut final_path = dir.join(format!("{stem}.json"));
    let mut suffix = 1u32;
    while final_path.exists() {
        final_path = dir.join(format!("{stem}_{suffix}.json"));
        suffix += 1;
    }

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = dir.join(format!(
        ".{stem}.json.tmp-{}-{counter}-{nanos}",
        std::process::id()
    ));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|e| {
            Error::Io(format!(
                "create temp backup {}: {e}",
                tmp_path.display()
            ))
        })?;
    if let Err(e) = write_synced(&mut file, json.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(Error::Io(format!(
            "write backup {}: {e}",
            final_path.display()
        )));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp_path, &final_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(Error::Io(format!(
            "finalize backup {}: {e}",
            final_path.display()
        )));
    }
    Ok(final_path)
}

fn write_synced(file: &mut fs::File, bytes: &[u8]) -> std::io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    encode_hex(&digest)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

fn decode_hex(input: &str, label: &str) -> Result<Vec<u8>> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(Error::Protocol(format!(
            "invalid {label} hex: odd length {}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for (idx, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let hi = hex_nibble(pair[0])
            .ok_or_else(|| Error::Protocol(format!("invalid {label} hex at byte {idx}")))?;
        let lo = hex_nibble(pair[1])
            .ok_or_else(|| Error::Protocol(format!("invalid {label} hex at byte {idx}")))?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn field<'a>(obj: &'a [(String, Json)], key: &str) -> Result<&'a Json> {
    obj.iter()
        .find(|(k, _)| k == key)
        .map(|(_, value)| value)
        .ok_or_else(|| Error::Protocol(format!("backup JSON missing field '{key}'")))
}

fn string_field<'a>(obj: &'a [(String, Json)], key: &str) -> Result<&'a str> {
    field(obj, key)?.as_str().ok_or_else(|| {
        Error::Protocol(format!("backup JSON field '{key}' must be a string"))
    })
}

fn bool_field(obj: &[(String, Json)], key: &str) -> Result<bool> {
    match field(obj, key)? {
        Json::Bool(value) => Ok(*value),
        _ => Err(Error::Protocol(format!(
            "backup JSON field '{key}' must be a boolean"
        ))),
    }
}

fn u64_field(obj: &[(String, Json)], key: &str) -> Result<u64> {
    match field(obj, key)? {
        Json::Number(n)
            if n.is_finite()
                && *n >= 0.0
                && n.fract() == 0.0
                && *n < 9_007_199_254_740_992.0 =>
        {
            Ok(*n as u64)
        }
        _ => Err(Error::Protocol(format!(
            "backup JSON field '{key}' must be a non-negative integer"
        ))),
    }
}

fn u32_field(obj: &[(String, Json)], key: &str) -> Result<u32> {
    let value = u64_field(obj, key)?;
    u32::try_from(value)
        .map_err(|_| Error::Protocol(format!("backup JSON field '{key}' is out of range")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Frame, SafetyMode, Transport};
    use std::collections::{HashMap, VecDeque};

    const REQ: u32 = 0x7E0;
    const DID: u16 = 0x1234;
    const OLD: [u8; 4] = [0x11, 0x22, 0x33, 0x44];
    const NEW: [u8; 4] = [0xAA, 0xBB, 0xCC, 0xDD];

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    enum Fault {
        #[default]
        None,
        ReadTimeout,
        ReadNrc(u8),
        WriteNrc(u8),
        CorruptReadback,
    }

    struct PendingRequest {
        request_id: u32,
        expected_len: usize,
        payload: Vec<u8>,
    }

    struct ScriptedTransport {
        dids: HashMap<(u32, u16), Vec<u8>>,
        queue: VecDeque<Frame>,
        sent_frames: Vec<Frame>,
        sent_services: Vec<u8>,
        successful_writes: Vec<(u32, u16, Vec<u8>)>,
        pending: Option<PendingRequest>,
        fault: Fault,
        has_written: bool,
    }

    impl ScriptedTransport {
        fn with_did(request_id: u32, did: u16, value: &[u8], fault: Fault) -> Self {
            let mut dids = HashMap::new();
            dids.insert((request_id, did), value.to_vec());
            ScriptedTransport {
                dids,
                queue: VecDeque::new(),
                sent_frames: Vec::new(),
                sent_services: Vec::new(),
                successful_writes: Vec::new(),
                pending: None,
                fault,
                has_written: false,
            }
        }

        fn current(&self, request_id: u32, did: u16) -> Option<Vec<u8>> {
            self.dids.get(&(request_id, did)).cloned()
        }

        fn write_frame_count(&self) -> usize {
            self.sent_frames
                .iter()
                .filter(|frame| {
                    let pci = frame.data.first().map(|byte| byte >> 4);
                    matches!(pci, Some(0) | Some(1)) && frame.data.get(1) == Some(&0x2E)
                })
                .count()
        }

        fn clear_log(&mut self) {
            self.sent_frames.clear();
            self.sent_services.clear();
            self.successful_writes.clear();
            self.queue.clear();
            self.has_written = false;
        }

        fn enqueue_response(&mut self, request_id: u32, payload: &[u8]) {
            if let Ok(frames) = crate::isotp::encode_frames(payload) {
                for data in frames {
                    self.queue.push_back(Frame::for_id(request_id + 8, data));
                }
            }
        }

        fn handle_request(&mut self, request_id: u32, payload: &[u8]) {
            let Some(&service) = payload.first() else {
                return;
            };
            self.sent_services.push(service);
            let fault = self.fault;
            match service {
                0x22 if payload.len() >= 3 => {
                    let did = u16::from_be_bytes([payload[1], payload[2]]);
                    match fault {
                        Fault::ReadTimeout => {}
                        Fault::ReadNrc(code) => {
                            self.enqueue_response(request_id, &[0x7F, 0x22, code]);
                        }
                        _ => {
                            let mut value = self
                                .dids
                                .get(&(request_id, did))
                                .cloned()
                                .unwrap_or_default();
                            if fault == Fault::CorruptReadback && self.has_written {
                                if let Some(first) = value.first_mut() {
                                    *first ^= 0xFF;
                                } else {
                                    value.push(0xFF);
                                }
                            }
                            let [hi, lo] = did.to_be_bytes();
                            let mut response = vec![0x62, hi, lo];
                            response.extend_from_slice(&value);
                            self.enqueue_response(request_id, &response);
                        }
                    }
                }
                0x2E if payload.len() >= 3 => {
                    let did = u16::from_be_bytes([payload[1], payload[2]]);
                    let value = payload[3..].to_vec();
                    if let Fault::WriteNrc(code) = fault {
                        self.enqueue_response(request_id, &[0x7F, 0x2E, code]);
                    } else {
                        let [hi, lo] = did.to_be_bytes();
                        self.dids.insert((request_id, did), value.clone());
                        self.successful_writes.push((request_id, did, value));
                        self.has_written = true;
                        self.enqueue_response(request_id, &[0x6E, hi, lo]);
                    }
                }
                _ => {
                    self.enqueue_response(request_id, &[0x7F, service, 0x11]);
                }
            }
        }
    }

    impl Transport for ScriptedTransport {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent_frames.push(frame.clone());
            if frame.data.is_empty() {
                return Err(Error::Protocol("empty frame".into()));
            }
            match frame.data[0] >> 4 {
                0 => {
                    let len = (frame.data[0] & 0x0F) as usize;
                    if len == 0 || len > frame.data.len() - 1 {
                        return Err(Error::Protocol("truncated single frame".into()));
                    }
                    let payload = frame.data[1..1 + len].to_vec();
                    self.handle_request(frame.id, &payload);
                }
                1 => {
                    if frame.data.len() < 2 {
                        return Err(Error::Protocol("truncated first frame".into()));
                    }
                    let len = (((frame.data[0] & 0x0F) as usize) << 8)
                        | frame.data[1] as usize;
                    if !(7..=4095).contains(&len) {
                        return Err(Error::Protocol("invalid first frame length".into()));
                    }
                    let payload = frame.data[2..].to_vec();
                    self.pending = Some(PendingRequest {
                        request_id: frame.id,
                        expected_len: len,
                        payload,
                    });
                    self.queue
                        .push_back(Frame::for_id(frame.id + 8, vec![0x30, 0x00, 0x00]));
                }
                2 => {
                    let complete = {
                        let pending = self.pending.as_mut().ok_or_else(|| {
                            Error::Protocol("unexpected consecutive frame".into())
                        })?;
                        pending.payload.extend_from_slice(&frame.data[1..]);
                        if pending.payload.len() >= pending.expected_len {
                            pending.payload.truncate(pending.expected_len);
                            Some((pending.request_id, pending.payload.clone()))
                        } else {
                            None
                        }
                    };
                    if let Some((request_id, payload)) = complete {
                        self.pending = None;
                        self.handle_request(request_id, &payload);
                    }
                }
                _ => return Err(Error::Protocol("unsupported frame type".into())),
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.queue.pop_front())
        }
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "openlaunch-backup-guard-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn meta() -> BackupMeta {
        BackupMeta {
            brand: "fiat".to_string(),
            ecu_name: "ECM".to_string(),
            ecu_index: 0,
            vin: "TESTVIN0000000001".to_string(),
        }
    }

    fn assert_no_temp_files(dir: &Path) {
        if !dir.exists() {
            return;
        }
        for entry in fs::read_dir(dir).unwrap() {
            let name = entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .into_owned();
            assert!(!name.contains(".tmp-"), "leftover temp file: {name}");
        }
    }

    #[test]
    fn happy_path_reads_backs_up_writes_and_verifies() {
        let tmp = TempDir::new("happy");
        let backup_dir = tmp.path().join("nested").join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        let record = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap()
        };

        assert_eq!(transport.sent_frames.len(), 3);
        assert_eq!(transport.sent_services, vec![0x22, 0x2E, 0x22]);
        assert_eq!(transport.write_frame_count(), 1);
        assert_eq!(
            transport.sent_frames[0].data,
            vec![0x03, 0x22, 0x12, 0x34]
        );
        assert_eq!(
            transport.sent_frames[1].data,
            vec![0x07, 0x2E, 0x12, 0x34, 0xAA, 0xBB, 0xCC, 0xDD]
        );
        assert_eq!(
            transport.sent_frames[2].data,
            vec![0x03, 0x22, 0x12, 0x34]
        );
        assert_eq!(transport.successful_writes.len(), 1);
        assert_eq!(transport.successful_writes[0], (REQ, DID, NEW.to_vec()));
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(NEW.as_slice()));

        assert_eq!(record.version, BACKUP_VERSION);
        assert!(record.created_utc > 0);
        assert_eq!(record.brand, "fiat");
        assert_eq!(record.ecu_name, "ECM");
        assert_eq!(record.ecu_index, 0);
        assert_eq!(record.request_id, REQ);
        assert_eq!(record.vin, "TESTVIN0000000001");
        assert_eq!(record.did, DID);
        assert_eq!(record.old_hex, "11223344");
        assert_eq!(record.new_hex, "aabbccdd");
        assert!(!record.vehicle_verified);
        assert_eq!(record.source, SOURCE_READ_BEFORE_WRITE);
        assert_eq!(record.sha256.len(), 64);
        assert_eq!(record.sha256, record.compute_checksum());
        assert_eq!(record.old_bytes().unwrap(), OLD.to_vec());
        assert_eq!(record.new_bytes().unwrap(), NEW.to_vec());
        assert_eq!(record.timestamp(), record.created_utc);
        assert_eq!(record.checksum_hex(), record.sha256.as_str());

        let path = record.backup_path.clone().expect("backup path");
        assert_eq!(path.parent(), Some(backup_dir.as_path()));
        let expected_name = format!(
            "TESTVIN0000000001_ecu0_did1234_{}.json",
            record.created_utc
        );
        assert_eq!(
            path.file_name().unwrap().to_string_lossy().into_owned(),
            expected_name
        );
        assert!(path.exists());
        assert_eq!(fs::read_dir(&backup_dir).unwrap().count(), 1);
        assert_no_temp_files(&backup_dir);
        assert_eq!(list_backups(&backup_dir).unwrap(), vec![path.clone()]);

        let parsed = crate::json::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(parsed.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(
            parsed.get("source").and_then(Json::as_str),
            Some(SOURCE_READ_BEFORE_WRITE)
        );
        assert_eq!(
            parsed.get("sha256").and_then(Json::as_str),
            Some(record.sha256.as_str())
        );
        let reread = BackupRecord::from_file(&path).unwrap();
        assert_eq!(reread.version, record.version);
        assert_eq!(reread.created_utc, record.created_utc);
        assert_eq!(reread.brand, record.brand);
        assert_eq!(reread.ecu_name, record.ecu_name);
        assert_eq!(reread.ecu_index, record.ecu_index);
        assert_eq!(reread.request_id, record.request_id);
        assert_eq!(reread.vin, record.vin);
        assert_eq!(reread.did, record.did);
        assert_eq!(reread.old_hex, record.old_hex);
        assert_eq!(reread.new_hex, record.new_hex);
        assert_eq!(reread.sha256, record.sha256);
        assert!(!reread.vehicle_verified);
        assert_eq!(reread.source, record.source);
        assert_eq!(reread.backup_path, None);
    }

    #[test]
    fn pre_read_timeout_aborts_without_write_or_backup() {
        let tmp = TempDir::new("read-timeout");
        let backup_dir = tmp.path().join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::ReadTimeout);
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap_err()
        };
        assert_eq!(err, Error::Timeout);
        assert_eq!(transport.sent_frames.len(), 1);
        assert_eq!(transport.sent_services, vec![0x22]);
        assert_eq!(transport.write_frame_count(), 0);
        assert!(transport.successful_writes.is_empty());
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));
        assert!(!backup_dir.exists());
        assert!(list_backups(&backup_dir).unwrap().is_empty());
        assert_no_temp_files(&backup_dir);
    }

    #[test]
    fn pre_read_nrc_aborts_without_write_or_backup() {
        let tmp = TempDir::new("read-nrc");
        let backup_dir = tmp.path().join("backups");
        fs::create_dir_all(&backup_dir).unwrap();
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::ReadNrc(0x31));
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap_err()
        };
        assert_eq!(
            err,
            Error::Nrc {
                service: 0x22,
                code: 0x31
            }
        );
        assert_eq!(transport.sent_frames.len(), 1);
        assert_eq!(transport.sent_services, vec![0x22]);
        assert_eq!(transport.write_frame_count(), 0);
        assert!(transport.successful_writes.is_empty());
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));
        assert_eq!(fs::read_dir(&backup_dir).unwrap().count(), 0);
    }

    #[test]
    fn backup_dir_failure_aborts_before_any_write_frame() {
        let tmp = TempDir::new("backup-fail");
        let blocked = tmp.path().join("not-a-directory");
        fs::write(&blocked, b"file, not dir").unwrap();
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);

        let err = backup_write_did(&mut client, REQ, DID, &NEW, &blocked, meta()).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(err.to_string().contains("backup"), "{err}");

        let nested = blocked.join("nested-backups");
        let err2 = backup_write_did(&mut client, REQ, DID, &NEW, &nested, meta()).unwrap_err();
        assert!(matches!(err2, Error::Io(_)), "{err2:?}");
        drop(client);

        assert_eq!(transport.sent_frames.len(), 2);
        assert_eq!(transport.sent_services, vec![0x22, 0x22]);
        assert_eq!(transport.write_frame_count(), 0);
        assert!(transport.successful_writes.is_empty());
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));
        assert_eq!(fs::read(&blocked).unwrap(), b"file, not dir");
    }

    #[test]
    fn write_failure_preserves_backup_and_original_state() {
        let tmp = TempDir::new("write-fail");
        let backup_dir = tmp.path().join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::WriteNrc(0x22));
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap_err()
        };
        assert_eq!(
            err,
            Error::Nrc {
                service: 0x2E,
                code: 0x22
            }
        );
        assert_eq!(transport.sent_frames.len(), 2);
        assert_eq!(transport.sent_services, vec![0x22, 0x2E]);
        assert_eq!(transport.write_frame_count(), 1);
        assert!(transport.successful_writes.is_empty());
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));

        let backups = list_backups(&backup_dir).unwrap();
        assert_eq!(backups.len(), 1);
        let record = BackupRecord::from_file(&backups[0]).unwrap();
        assert_eq!(record.old_hex, "11223344");
        assert_eq!(record.new_hex, "aabbccdd");
        assert!(!record.vehicle_verified);
        assert_eq!(record.sha256, record.compute_checksum());
        assert_no_temp_files(&backup_dir);
    }

    #[test]
    fn readback_mismatch_returns_protocol_error_with_backup_path() {
        let tmp = TempDir::new("readback-mismatch");
        let backup_dir = tmp.path().join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::CorruptReadback);
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap_err()
        };
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        let backups = list_backups(&backup_dir).unwrap();
        assert_eq!(backups.len(), 1);
        let message = err.to_string();
        assert!(message.contains("mismatch"), "{message}");
        assert!(
            message.contains(&backups[0].display().to_string()),
            "{message}"
        );
        assert_eq!(transport.sent_frames.len(), 3);
        assert_eq!(transport.sent_services, vec![0x22, 0x2E, 0x22]);
        assert_eq!(transport.write_frame_count(), 1);
        let record = BackupRecord::from_file(&backups[0]).unwrap();
        assert_eq!(record.old_hex, "11223344");
        assert_eq!(record.new_hex, "aabbccdd");
        assert_eq!(record.sha256, record.compute_checksum());
        assert_no_temp_files(&backup_dir);
    }

    #[test]
    fn rollback_from_file_restores_old_value_and_verifies() {
        let tmp = TempDir::new("rollback");
        let backup_dir = tmp.path().join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        let (record, path) = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            let record =
                backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap();
            let path = record.backup_path.clone().unwrap();
            (record, path)
        };
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(NEW.as_slice()));

        transport.clear_log();
        let restored = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            rollback_from_file(&mut client, &path).unwrap()
        };

        assert_eq!(transport.sent_frames.len(), 3);
        assert_eq!(transport.sent_services, vec![0x22, 0x2E, 0x22]);
        assert_eq!(transport.write_frame_count(), 1);
        assert_eq!(
            transport.sent_frames[0].data,
            vec![0x03, 0x22, 0x12, 0x34]
        );
        assert_eq!(
            transport.sent_frames[1].data,
            vec![0x07, 0x2E, 0x12, 0x34, 0x11, 0x22, 0x33, 0x44]
        );
        assert_eq!(
            transport.sent_frames[2].data,
            vec![0x03, 0x22, 0x12, 0x34]
        );
        assert_eq!(transport.successful_writes.len(), 1);
        assert_eq!(transport.successful_writes[0], (REQ, DID, OLD.to_vec()));
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));

        assert_eq!(restored.did, DID);
        assert_eq!(restored.request_id, REQ);
        assert_eq!(restored.old_hex, record.old_hex);
        assert_eq!(restored.new_hex, record.new_hex);
        assert_eq!(restored.sha256, record.sha256);
        assert_eq!(restored.backup_path.as_deref(), Some(path.as_path()));
    }

    #[test]
    fn tampered_backup_checksum_is_rejected_without_any_wire_frame() {
        let tmp = TempDir::new("tampered");
        let backup_dir = tmp.path().join("backups");
        let path = {
            let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta())
                .unwrap()
                .backup_path
                .unwrap()
        };
        let original = fs::read_to_string(&path).unwrap();
        let tampered = original.replace(
            "\"old_hex\":\"11223344\"",
            "\"old_hex\":\"11223345\"",
        );
        assert_ne!(tampered, original);
        fs::write(&path, tampered).unwrap();

        let mut transport = ScriptedTransport::with_did(REQ, DID, &NEW, Fault::None);
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            rollback_from_file(&mut client, &path).unwrap_err()
        };
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("checksum"), "{err}");
        assert!(transport.sent_frames.is_empty());
        assert!(transport.sent_services.is_empty());
        assert_eq!(transport.write_frame_count(), 0);
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(NEW.as_slice()));
    }

    #[test]
    fn real_read_only_blocks_backup_and_rollback_before_bus_or_disk() {
        let tmp = TempDir::new("real-read-only");
        let backup_dir = tmp.path().join("backups");
        let valid_path = {
            let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta())
                .unwrap()
                .backup_path
                .unwrap()
        };
        assert_eq!(list_backups(&backup_dir).unwrap().len(), 1);

        let blocked_dir = tmp.path().join("blocked-backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let backup_err =
            backup_write_did(&mut client, REQ, DID, &NEW, &blocked_dir, meta()).unwrap_err();
        assert!(matches!(backup_err, Error::Blocked(_)), "{backup_err:?}");
        let rollback_err = rollback_from_file(&mut client, &valid_path).unwrap_err();
        assert!(matches!(rollback_err, Error::Blocked(_)), "{rollback_err:?}");
        drop(client);

        assert!(transport.sent_frames.is_empty());
        assert!(transport.sent_services.is_empty());
        assert_eq!(transport.write_frame_count(), 0);
        assert!(transport.successful_writes.is_empty());
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));
        assert!(!blocked_dir.exists());
        assert_eq!(list_backups(&backup_dir).unwrap().len(), 1);
    }

    #[test]
    fn rollback_handles_missing_malformed_and_invalid_json_cleanly() {
        let tmp = TempDir::new("malformed");
        let missing = tmp.path().join("does-not-exist.json");
        let malformed = tmp.path().join("malformed.json");
        fs::write(&malformed, "{not valid json").unwrap();
        let incomplete = tmp.path().join("incomplete.json");
        fs::write(&incomplete, "{}").unwrap();

        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        {
            let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);

            let missing_err = rollback_from_file(&mut client, &missing).unwrap_err();
            assert!(matches!(missing_err, Error::Io(_)), "{missing_err:?}");

            let malformed_err = rollback_from_file(&mut client, &malformed).unwrap_err();
            assert!(matches!(malformed_err, Error::Protocol(_)), "{malformed_err:?}");

            let incomplete_err = rollback_from_file(&mut client, &incomplete).unwrap_err();
            assert!(
                matches!(incomplete_err, Error::Protocol(_)),
                "{incomplete_err:?}"
            );
        }
        assert!(transport.sent_frames.is_empty());
        assert_eq!(transport.write_frame_count(), 0);
        assert_eq!(transport.current(REQ, DID).as_deref(), Some(OLD.as_slice()));
    }

    #[test]
    fn list_backups_missing_dir_empty_and_filters_json() {
        let tmp = TempDir::new("list");
        let missing = tmp.path().join("missing");
        assert!(list_backups(&missing).unwrap().is_empty());

        let dir = tmp.path().join("backups");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("b.json"), "{}").unwrap();
        fs::write(dir.join("a.json"), "{}").unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();
        fs::write(dir.join(".hidden.json.tmp-1"), "x").unwrap();
        let listed = list_backups(&dir).unwrap();
        assert_eq!(listed, vec![dir.join("a.json"), dir.join("b.json")]);
    }
    fn record_with_vin(vin: &str) -> BackupRecord {
        BackupRecord {
            version: BACKUP_VERSION,
            created_utc: 1,
            brand: "renault".to_string(),
            ecu_name: "ECM".to_string(),
            ecu_index: 0,
            request_id: REQ,
            vin: vin.to_string(),
            did: DID,
            old_hex: encode_hex(&OLD),
            new_hex: encode_hex(&NEW),
            sha256: String::new(),
            vehicle_verified: false,
            source: SOURCE_READ_BEFORE_WRITE.to_string(),
            backup_path: None,
        }
    }

    #[test]
    fn rollback_vin_verification_matches_case_and_whitespace_insensitively() {
        let record = record_with_vin(" vf112345678901234 ");
        assert!(verify_rollback_vin(&record, Some("VF112345678901234")).is_ok());
        assert!(verify_rollback_vin(&record, Some("  VF112345678901234 ")).is_ok());
    }

    #[test]
    fn rollback_vin_verification_blocks_mismatch_and_missing_live_vin() {
        let record = record_with_vin("VF112345678901234");
        let mismatch = verify_rollback_vin(&record, Some("VF199999999999999")).unwrap_err();
        assert!(matches!(mismatch, Error::Blocked(_)), "{mismatch:?}");
        let message = mismatch.to_string();
        assert!(message.contains("VF112345678901234"), "{message}");
        assert!(message.contains("VF199999999999999"), "{message}");

        for live in [None, Some(""), Some("   ")] {
            let err = verify_rollback_vin(&record, live).unwrap_err();
            assert!(matches!(err, Error::Blocked(_)), "{live:?}: {err:?}");
            let message = err.to_string();
            assert!(message.contains("cannot verify"), "{message}");
            assert!(message.contains("VF112345678901234"), "{message}");
        }
    }

    #[test]
    fn rollback_vin_verification_allows_empty_or_unknown_stored_vin() {
        for stored in ["", "   ", "unknown", " UNKNOWN "] {
            let record = record_with_vin(stored);
            assert!(verify_rollback_vin(&record, None).is_ok(), "{stored:?}");
            assert!(verify_rollback_vin(&record, Some("")).is_ok(), "{stored:?}");
            assert!(
                verify_rollback_vin(&record, Some("VF112345678901234")).is_ok(),
                "{stored:?}"
            );
        }
    }

    /// Wraps `MockTransport` and answers OBD-II Mode 01 PID 0x42/0x0C with
    /// configurable voltage/RPM so RealWrite preflight can be exercised
    /// without a physical vehicle.
    struct KoeoMock {
        inner: crate::sim::MockTransport,
        voltage_mv: u16,
        rpm: u16,
        queue: VecDeque<Frame>,
        sent: Vec<Frame>,
    }

    impl KoeoMock {
        fn new(brand: &'static crate::brands::BrandProfile, voltage_mv: u16, rpm: u16) -> Self {
            KoeoMock {
                inner: crate::sim::MockTransport::new(brand),
                voltage_mv,
                rpm,
                queue: VecDeque::new(),
                sent: Vec::new(),
            }
        }

    }

    impl Transport for KoeoMock {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent.push(frame.clone());
            if frame.id == 0x7E0 && frame.data.len() >= 3 && frame.data[0] == 0x02 {
                if let Ok(payload) = crate::isotp::decode_single_frame(&frame.data) {
                    if payload.len() == 2 && payload[0] == 0x01 {
                        let pid = payload[1];
                        let resp = match pid {
                            0x42 => Some(vec![
                                0x41,
                                0x42,
                                (self.voltage_mv >> 8) as u8,
                                self.voltage_mv as u8,
                            ]),
                            0x0C => {
                                let raw = self.rpm.saturating_mul(4);
                                Some(vec![0x41, 0x0C, (raw >> 8) as u8, raw as u8])
                            }
                            _ => None,
                        };
                        if let Some(resp) = resp {
                            let sf = crate::isotp::encode_single_frame(&resp)?;
                            self.queue
                                .push_back(Frame::standard(0x7E8, sf));
                            return Ok(());
                        }
                    }
                }
            }
            self.inner.send(frame)
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            if let Some(frame) = self.queue.pop_front() {
                return Ok(Some(frame));
            }
            self.inner.recv()
        }
    }

    fn frame_has_write_sid(frame: &Frame) -> bool {
        if let Ok(payload) = crate::isotp::decode_single_frame(&frame.data) {
            return payload.first() == Some(&0x2E);
        }
        // Multi-frame request: first frame carries the first 6 payload bytes.
        if frame.data.first().is_some_and(|b| b >> 4 == 1) {
            return frame.data.get(2) == Some(&0x2E);
        }
        false
    }

    #[test]
    fn real_write_requires_preflight_and_allows_guarded_write_with_koeo() {
        let tmp = TempDir::new("realwrite-ok");
        let backup_dir = tmp.path().join("backups");
        let brand = crate::brands::by_id("renault").unwrap();
        let mut transport = KoeoMock::new(brand, 12_600, 0);
        let req = brand.ecus[0].request_id;
        let did = crate::sim::WRITABLE_CODING_DID;
        let new = [0x01u8, 0x02, 0x03, 0x04];
        let record = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            client.diagnostic_session_control(req, crate::sim::SESSION_EXTENDED).unwrap();
            client.security_access(req, 0x01, crate::sim::sim_key_for_seed).unwrap();
            let record = backup_write_did(&mut client, req, did, &new, &backup_dir, meta()).unwrap();
            let preflight = client.write_preflight_report().expect("cached preflight");
            assert!((preflight.voltage_v - 12.6).abs() < 1e-9);
            assert_eq!(preflight.rpm, 0.0);
            assert!(preflight.voltage_ok && preflight.rpm_ok && !preflight.vehicle_verified);
            record
        };
        assert_eq!(record.did, did);
        assert_eq!(record.old_hex, "00000000");
        assert_eq!(record.new_hex, "01020304");
        assert!(record.backup_path.as_ref().is_some_and(|p| p.exists()));
        assert!(!record.vehicle_verified);
        assert!(transport.sent.iter().any(frame_has_write_sid));
    }

    #[test]
    fn real_write_blocks_low_voltage_and_running_engine_before_backup_or_write() {
        let brand = crate::brands::by_id("renault").unwrap();
        for (label, mv, rpm, needle) in [
            ("low-voltage", 11_500u16, 0u16, "battery voltage"),
            ("engine-running", 12_600, 800, "engine speed"),
        ] {
            let tmp = TempDir::new(label);
            let backup_dir = tmp.path().join("backups");
            let mut transport = KoeoMock::new(brand, mv, rpm);
            let req = brand.ecus[0].request_id;
            let err = {
                let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
                backup_write_did(
                    &mut client,
                    req,
                    crate::sim::WRITABLE_CODING_DID,
                    &[1, 2, 3, 4],
                    &backup_dir,
                    meta(),
                )
                .unwrap_err()
            };
            assert!(
                matches!(err, Error::Blocked(ref m) if m.contains(needle)),
                "{label}: {err:?}"
            );
            assert!(!backup_dir.exists() || fs::read_dir(&backup_dir).unwrap().next().is_none());
            assert!(
                transport.sent.iter().all(|f| !frame_has_write_sid(f)),
                "{label}: a 0x2E frame reached the transport"
            );
        }
    }

    #[test]
    fn real_write_rollback_preflight_blocks_before_touching_file_or_bus() {
        let brand = crate::brands::by_id("renault").unwrap();
        let tmp = TempDir::new("rollback-preflight");
        let missing = tmp.path().join("missing.json");
        let mut transport = KoeoMock::new(brand, 11_500, 0);
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealWrite);
            rollback_from_file(&mut client, &missing).unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(ref m) if m.contains("battery voltage")), "{err:?}");
        assert!(transport.sent.iter().all(|f| !frame_has_write_sid(f)));
    }

    #[test]
    fn real_clear_dtc_blocks_did_write_without_frames_or_backup() {
        let tmp = TempDir::new("realclear-write");
        let backup_dir = tmp.path().join("backups");
        let mut transport = ScriptedTransport::with_did(REQ, DID, &OLD, Fault::None);
        let err = {
            let mut client = UdsClient::new(&mut transport, SafetyMode::RealClearDtc);
            backup_write_did(&mut client, REQ, DID, &NEW, &backup_dir, meta()).unwrap_err()
        };
        assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        assert!(transport.sent_frames.is_empty());
        assert_eq!(transport.write_frame_count(), 0);
        assert!(!backup_dir.exists() || fs::read_dir(&backup_dir).unwrap().next().is_none());
    }

}
