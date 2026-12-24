//! Mandatory JSON backup of current DTCs before a real-vehicle clear.
//!
//! Used by `RealClearDtc` (`--allow-clear-dtc`) and `RealWrite` before
//! clearing UDS `0x14`, OBD Mode `04`, KWP2000 `0x14` or KWP1281 delete
//! block `0x05`. The backup is written atomically (temp file + fsync +
//! rename) and carries a SHA-256 checksum over its canonical body, an
//! explicit `source: "read-before-clear"` marker and `vehicle_verified:
//! false`. If reading the current faults or writing the file fails, callers
//! must not send the clear request.

use crate::json::Json;
use crate::transport::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Current DTC-clear backup JSON schema version.
pub const CLEAR_BACKUP_VERSION: u32 = 1;
/// Fixed provenance marker stored in every pre-clear backup.
pub const SOURCE_READ_BEFORE_CLEAR: &str = "read-before-clear";

const ENTRY_FIELDS: &[&str] = &["code", "status", "extra"];
const RECORD_FIELDS: &[&str] = &[
    "version",
    "created_utc",
    "brand",
    "ecu",
    "ecu_index",
    "protocol",
    "vin",
    "count",
    "dtcs",
    "sha256",
    "vehicle_verified",
    "source",
];

/// One stored DTC captured before clearing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcClearEntry {
    pub code: String,
    /// Protocol-specific status, e.g. `"0x2F"`, `"stored"`, `"pending"`.
    pub status: String,
    /// Optional extra detail (failure type / KWP1281 status text).
    pub extra: String,
}

impl DtcClearEntry {
    pub fn new(
        code: impl Into<String>,
        status: impl Into<String>,
        extra: impl Into<String>,
    ) -> Self {
        DtcClearEntry {
            code: code.into(),
            status: status.into(),
            extra: extra.into(),
        }
    }

    fn to_json(&self) -> Json {
        Json::Object(vec![
            ("code".into(), Json::String(self.code.clone())),
            ("status".into(), Json::String(self.status.clone())),
            ("extra".into(), Json::String(self.extra.clone())),
        ])
    }
}

/// A persisted pre-clear DTC backup record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DtcClearBackup {
    pub version: u32,
    /// Unix timestamp in milliseconds (UTC).
    pub created_utc: u64,
    pub brand: String,
    pub ecu: String,
    pub ecu_index: Option<u32>,
    /// `"uds"`, `"obd"`, `"kwp2000"` or `"kwp1281"`.
    pub protocol: String,
    pub vin: String,
    pub dtcs: Vec<DtcClearEntry>,
    /// Lowercase hex SHA-256 of the canonical body (all fields except sha256).
    pub sha256: String,
    /// Always `false`: software backups are never vehicle-verified claims.
    pub vehicle_verified: bool,
    pub source: String,
    /// Location of the JSON file on disk (not serialized).
    pub backup_path: Option<PathBuf>,
}

impl DtcClearBackup {
    pub fn new(
        brand: impl Into<String>,
        ecu: impl Into<String>,
        ecu_index: Option<u32>,
        protocol: impl Into<String>,
        vin: impl Into<String>,
        dtcs: Vec<DtcClearEntry>,
    ) -> Self {
        let mut record = DtcClearBackup {
            version: CLEAR_BACKUP_VERSION,
            created_utc: unix_timestamp_millis(),
            brand: brand.into(),
            ecu: ecu.into(),
            ecu_index,
            protocol: protocol.into(),
            vin: vin.into(),
            dtcs,
            sha256: String::new(),
            vehicle_verified: false,
            source: SOURCE_READ_BEFORE_CLEAR.to_string(),
            backup_path: None,
        };
        record.sha256 = record.compute_checksum();
        record
    }

    pub fn timestamp(&self) -> u64 {
        self.created_utc
    }

    pub fn checksum_hex(&self) -> &str {
        &self.sha256
    }

    fn dtcs_json(&self) -> Json {
        Json::Array(self.dtcs.iter().map(DtcClearEntry::to_json).collect())
    }

    fn body_fields(&self) -> Vec<(String, Json)> {
        vec![
            ("version".into(), Json::Number(self.version as f64)),
            (
                "created_utc".into(),
                Json::Number(self.created_utc as f64),
            ),
            ("brand".into(), Json::String(self.brand.clone())),
            ("ecu".into(), Json::String(self.ecu.clone())),
            (
                "ecu_index".into(),
                match self.ecu_index {
                    Some(v) => Json::Number(v as f64),
                    None => Json::Null,
                },
            ),
            ("protocol".into(), Json::String(self.protocol.clone())),
            ("vin".into(), Json::String(self.vin.clone())),
            ("count".into(), Json::Number(self.dtcs.len() as f64)),
            ("dtcs".into(), self.dtcs_json()),
            (
                "vehicle_verified".into(),
                Json::Bool(self.vehicle_verified),
            ),
            ("source".into(), Json::String(self.source.clone())),
        ]
    }

    /// SHA-256 over the canonical JSON body excluding `sha256`.
    pub fn compute_checksum(&self) -> String {
        let body = crate::json::stringify(&Json::Object(self.body_fields()));
        let digest = Sha256::digest(body.as_bytes());
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn to_json(&self) -> String {
        let mut fields = self.body_fields();
        fields.push(("sha256".into(), Json::String(self.sha256.clone())));
        crate::json::stringify(&Json::Object(fields))
    }

    pub fn from_json(input: &str) -> Result<Self> {
        let value = crate::json::parse(input)?;
        let obj = value
            .as_object()
            .ok_or_else(|| Error::Protocol("pre-clear backup JSON root must be an object".into()))?;
        let mut seen = HashSet::new();
        for (key, _) in obj {
            if !seen.insert(key.as_str()) {
                return Err(Error::Protocol(format!(
                    "duplicate pre-clear backup field '{key}'"
                )));
            }
            if !RECORD_FIELDS.contains(&key.as_str()) {
                return Err(Error::Protocol(format!(
                    "unknown pre-clear backup field '{key}'"
                )));
            }
        }
        let dtcs_value = field(obj, "dtcs")?;
        let dtcs_arr = dtcs_value
            .as_array()
            .ok_or_else(|| Error::Protocol("pre-clear backup 'dtcs' must be an array".into()))?;
        let mut dtcs = Vec::with_capacity(dtcs_arr.len());
        for item in dtcs_arr {
            let entries = item
                .as_object()
                .ok_or_else(|| Error::Protocol("pre-clear backup DTC entry must be an object".into()))?;
            let mut entry_seen = HashSet::new();
            for (key, _) in entries {
                if !entry_seen.insert(key.as_str()) || !ENTRY_FIELDS.contains(&key.as_str()) {
                    return Err(Error::Protocol(format!(
                        "invalid pre-clear backup DTC entry field '{key}'"
                    )));
                }
            }
            dtcs.push(DtcClearEntry::new(
                str_field(entries, "code")?,
                str_field(entries, "status")?,
                str_field(entries, "extra")?,
            ));
        }
        let ecu_index = match field(obj, "ecu_index")? {
            Json::Null => None,
            Json::Number(v) if *v >= 0.0 && v.fract() == 0.0 => Some(*v as u32),
            _ => return Err(Error::Protocol("pre-clear backup 'ecu_index' must be null or unsigned integer".into())),
        };
        let count = u64_field(obj, "count")?;
        if count != dtcs.len() as u64 {
            return Err(Error::Protocol(format!(
                "pre-clear backup count {count} does not match {} dtcs",
                dtcs.len()
            )));
        }
        let record = DtcClearBackup {
            version: u32_field(obj, "version")?,
            created_utc: u64_field(obj, "created_utc")?,
            brand: str_field(obj, "brand")?.to_string(),
            ecu: str_field(obj, "ecu")?.to_string(),
            ecu_index,
            protocol: str_field(obj, "protocol")?.to_string(),
            vin: str_field(obj, "vin")?.to_string(),
            dtcs,
            sha256: str_field(obj, "sha256")?.to_string(),
            vehicle_verified: bool_field(obj, "vehicle_verified")?,
            source: str_field(obj, "source")?.to_string(),
            backup_path: None,
        };
        record.validate()?;
        Ok(record)
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read pre-clear backup {}: {e}", path.display())))?;
        match Self::from_json(&text) {
            Ok(mut record) => {
                record.backup_path = Some(path.to_path_buf());
                Ok(record)
            }
            Err(Error::Protocol(message)) => Err(Error::Protocol(format!(
                "pre-clear backup {}: {message}",
                path.display()
            ))),
            Err(other) => Err(other),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != CLEAR_BACKUP_VERSION {
            return Err(Error::Protocol(format!(
                "unsupported pre-clear backup version {} (expected {CLEAR_BACKUP_VERSION})",
                self.version
            )));
        }
        if self.vehicle_verified {
            return Err(Error::Protocol(
                "pre-clear backup has vehicle_verified=true; must stay false".into(),
            ));
        }
        if self.source != SOURCE_READ_BEFORE_CLEAR {
            return Err(Error::Protocol(format!(
                "unexpected pre-clear backup source '{}' (expected '{SOURCE_READ_BEFORE_CLEAR}')",
                self.source
            )));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Protocol(
                "pre-clear backup sha256 must be 64 hex characters".into(),
            ));
        }
        let computed = self.compute_checksum();
        if self.sha256 != computed {
            return Err(Error::Protocol(format!(
                "pre-clear backup checksum mismatch (stored {}, computed {computed})",
                self.sha256
            )));
        }
        Ok(())
    }

    /// Persist atomically into `dir` and attach the written path.
    pub fn write_to_dir(&mut self, dir: &Path) -> Result<PathBuf> {
        fs::create_dir_all(dir)
            .map_err(|e| Error::Io(format!("create pre-clear backup dir {}: {e}", dir.display())))?;
        self.sha256 = self.compute_checksum();
        let source = if self.vin.trim().is_empty() {
            self.brand.as_str()
        } else {
            self.vin.as_str()
        };
        let ecu_idx = self
            .ecu_index
            .map(|v| v.to_string())
            .unwrap_or_else(|| "x".to_string());
        let stem = format!(
            "{}_ecu{}_dtc_clear_{}",
            sanitize_component(source),
            ecu_idx,
            self.created_utc
        );
        let path = unique_path(dir, &stem, 0);
        let tmp = dir.join(format!(".{}.{}.tmp", sanitize_component(&stem), std::process::id()));
        let bytes = self.to_json();
        let result = (|| -> Result<()> {
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&tmp)
                .map_err(|e| Error::Io(format!("open temp backup {}: {e}", tmp.display())))?;
            file.write_all(bytes.as_bytes())
                .map_err(|e| Error::Io(format!("write temp backup {}: {e}", tmp.display())))?;
            file.sync_all()
                .map_err(|e| Error::Io(format!("sync temp backup {}: {e}", tmp.display())))?;
            drop(file);
            fs::rename(&tmp, &path)
                .map_err(|e| Error::Io(format!("rename temp backup {} -> {}: {e}", tmp.display(), path.display())))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
            return result.map(|_| path);
        }
        self.backup_path = Some(path.clone());
        Ok(path)
    }
}

/// Convenience helper: build, checksum and atomically write a pre-clear
/// backup, returning `(path, record)`.
pub fn write_clear_backup(
    dir: &Path,
    brand: &str,
    ecu: &str,
    ecu_index: Option<u32>,
    protocol: &str,
    vin: &str,
    dtcs: Vec<DtcClearEntry>,
) -> Result<(PathBuf, DtcClearBackup)> {
    let mut record = DtcClearBackup::new(brand, ecu, ecu_index, protocol, vin, dtcs);
    let path = record.write_to_dir(dir)?;
    Ok((path, record))
}

fn unique_path(dir: &Path, stem: &str, suffix: u32) -> PathBuf {
    let name = if suffix == 0 {
        format!("{stem}.json")
    } else {
        format!("{stem}_{suffix}.json")
    };
    let candidate = dir.join(name);
    if candidate.exists() {
        unique_path(dir, stem, suffix + 1)
    } else {
        candidate
    }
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

fn unix_timestamp_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn field<'a>(obj: &'a [(String, Json)], key: &str) -> Result<&'a Json> {
    obj.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
        .ok_or_else(|| Error::Protocol(format!("pre-clear backup missing field '{key}'")))
}

fn str_field<'a>(obj: &'a [(String, Json)], key: &str) -> Result<&'a str> {
    field(obj, key)?
        .as_str()
        .ok_or_else(|| Error::Protocol(format!("pre-clear backup '{key}' must be a string")))
}

fn bool_field(obj: &[(String, Json)], key: &str) -> Result<bool> {
    match field(obj, key)? {
        Json::Bool(value) => Ok(*value),
        _ => Err(Error::Protocol(format!(
            "pre-clear backup '{key}' must be a boolean"
        ))),
    }
}

fn u32_field(obj: &[(String, Json)], key: &str) -> Result<u32> {
    let value = u64_field(obj, key)?;
    u32::try_from(value)
        .map_err(|_| Error::Protocol(format!("pre-clear backup '{key}' out of range")))
}

fn u64_field(obj: &[(String, Json)], key: &str) -> Result<u64> {
    match field(obj, key)? {
        Json::Number(v) if *v >= 0.0 && v.fract() == 0.0 && *v <= u64::MAX as f64 => Ok(*v as u64),
        _ => Err(Error::Protocol(format!(
            "pre-clear backup '{key}' must be an unsigned integer"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-clear-backup-{tag}-{}-{}",
            std::process::id(),
            unix_timestamp_millis()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_valid_checksummed_json_without_claiming_vehicle_verification() {
        let dir = tmp_dir("write");
        let entries = vec![
            DtcClearEntry::new("P0301", "0x2F", "failure_type=0x01"),
            DtcClearEntry::new("P0171", "0x2F", ""),
        ];
        let (path, record) = write_clear_backup(
            &dir,
            "renault",
            "Engine",
            Some(0),
            "uds",
            "VF112345678901234",
            entries,
        )
        .unwrap();
        assert!(path.exists());
        assert_eq!(record.dtcs.len(), 2);
        assert!(!record.vehicle_verified);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"vehicle_verified\":false"), "{text}");
        assert!(text.contains("\"source\":\"read-before-clear\""), "{text}");
        assert!(text.contains("\"code\":\"P0301\""), "{text}");
        assert!(text.contains("\"count\":2"), "{text}");
        let parsed = DtcClearBackup::from_file(&path).unwrap();
        assert_eq!(parsed.dtcs, record.dtcs);
        assert_eq!(parsed.checksum_hex(), record.checksum_hex());
        assert_eq!(parsed.backup_path.as_deref(), Some(path.as_path()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_tampered_checksum_and_unknown_fields() {
        let dir = tmp_dir("tamper");
        let (path, record) = write_clear_backup(
            &dir,
            "fiat",
            "ABS",
            Some(1),
            "obd",
            "",
            vec![DtcClearEntry::new("C0035", "stored", "")],
        )
        .unwrap();
        let original = fs::read_to_string(&path).unwrap();
        let tampered = original.replace("C0035", "C0036");
        assert_ne!(tampered, original);
        let err = DtcClearBackup::from_json(&tampered).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("checksum mismatch")), "{err:?}");
        let unknown = original.replacen('{', "{\"extra_field\":1,", 1);
        let err = DtcClearBackup::from_json(&unknown).unwrap_err();
        assert!(matches!(err, Error::Protocol(ref m) if m.contains("unknown pre-clear backup field")), "{err:?}");
        assert_eq!(DtcClearBackup::from_json(&original).unwrap().checksum_hex(), record.checksum_hex());
        let _ = fs::remove_dir_all(&dir);
    }
}
